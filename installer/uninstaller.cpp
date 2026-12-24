#include "setup_ui.h"

#include <atomic>
#include <mutex>
#include <thread>

using namespace xyrec_setup;

namespace {

constexpr UINT WM_APP_DONE = WM_APP + 2;
constexpr UINT_PTR kAnimTimerId = 1;

enum HitId {
  kHitNone = 0,
  kHitMin = 1,
  kHitClose = 2,
  kHitChkDeleteSettings = 3,
  kHitCancel = 4,
  kHitPrimary = 5,
};

enum Page {
  kPageConfirm = 0,
  kPageRemoving = 1,
  kPageDone = 2,
};

struct UninstallerState {
  HWND hwnd = nullptr;
  UINT dpi = 96;
  Page page = kPageConfirm;

  std::wstring self_exe;
  std::wstring install_dir;
  std::wstring installed_version;
  bool chk_delete_settings = false;
  bool removed_ok = false;

  std::vector<HitRect> hits;
  int captured_hit = kHitNone;
  bool mouse_tracked = false;

  float visual_progress = 0.0f;
  std::atomic<float> target_progress{0.0f};
  std::mutex status_mtx;
  std::wstring status_text = L"Подготовка удаления...";
  std::thread worker;
};

UninstallerState* g_state = nullptr;

std::wstring ReadRegSz(HKEY root, const wchar_t* subkey, const wchar_t* value_name) {
  HKEY hk = nullptr;
  if (RegOpenKeyExW(root, subkey, 0, KEY_READ, &hk) != ERROR_SUCCESS) return L"";
  wchar_t buf[MAX_PATH * 2]{};
  DWORD size = sizeof(buf);
  DWORD type = 0;
  std::wstring out;
  if (RegQueryValueExW(hk, value_name, nullptr, &type, reinterpret_cast<BYTE*>(buf), &size) ==
          ERROR_SUCCESS &&
      (type == REG_SZ || type == REG_EXPAND_SZ)) {
    out = buf;
  }
  RegCloseKey(hk);
  return out;
}

void SetStatus(const wchar_t* text, float progress) {
  if (!g_state) return;
  {
    std::lock_guard<std::mutex> lk(g_state->status_mtx);
    g_state->status_text = text;
  }
  g_state->target_progress.store(progress, std::memory_order_release);
}

float S(float logical) {
  return logical * (static_cast<float>(g_state ? g_state->dpi : 96) / 96.0f);
}

void DeleteRegKeyTree(HKEY root, const wchar_t* subkey) {
  RegDeleteTreeW(root, subkey);
}

void DeleteRegVal(HKEY root, const wchar_t* subkey, const wchar_t* name) {
  HKEY hk = nullptr;
  if (RegOpenKeyExW(root, subkey, 0, KEY_SET_VALUE, &hk) == ERROR_SUCCESS) {
    RegDeleteValueW(hk, name);
    RegCloseKey(hk);
  }
}

void RunUninstallWorker() {
  CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (!g_state) return;

  SetStatus(L"Завершение запущенных процессов XyREC...", 0.18f);
  KillRunningProcess(L"xyrec.exe");

  SetStatus(L"Удаление ярлыков...", 0.35f);
  std::wstring desktop = GetKnownFolder(FOLDERID_Desktop);
  if (!desktop.empty()) {
    DeleteFileW((desktop + L"\\XyREC.lnk").c_str());
  }
  std::wstring programs = GetKnownFolder(FOLDERID_Programs);
  if (!programs.empty()) {
    std::wstring sm_dir = programs + L"\\XyREC";
    DeleteTreeExcept(sm_dir, L"");
    RemoveDirectoryW(sm_dir.c_str());
  }

  SetStatus(L"Очистка реестра Windows...", 0.55f);
  DeleteRegVal(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Run", L"XyREC");
  DeleteRegKeyTree(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\XyREC");

  if (g_state->chk_delete_settings) {
    SetStatus(L"Удаление пользовательских настроек...", 0.70f);
    std::wstring local_app = GetKnownFolder(FOLDERID_LocalAppData);
    if (!local_app.empty()) {
      std::wstring cfg_dir = local_app + L"\\XyREC";
      DeleteTreeExcept(cfg_dir, L"");
      RemoveDirectoryW(cfg_dir.c_str());
    }
  }

  SetStatus(L"Удаление файлов приложения...", 0.88f);
  std::wstring self_lower = g_state->self_exe;
  std::transform(self_lower.begin(), self_lower.end(), self_lower.begin(), ::towlower);
  if (!g_state->install_dir.empty()) {
    DeleteTreeExcept(g_state->install_dir, self_lower);
  }

  g_state->removed_ok = true;
  SetStatus(L"Готово", 1.0f);
  Sleep(200);
  PostMessageW(g_state->hwnd, WM_APP_DONE, 1, 0);
  CoUninitialize();
}

void ScheduleSelfDelete() {
  if (!g_state || g_state->self_exe.empty() || g_state->install_dir.empty()) return;
  auto unsafe_for_cmd = [](const std::wstring& s) -> bool {
    return s.find_first_of(L"\"%^&|<>") != std::wstring::npos;
  };
  if (unsafe_for_cmd(g_state->self_exe) || unsafe_for_cmd(g_state->install_dir)) return;
  wchar_t sys_dir[MAX_PATH]{};
  if (GetSystemDirectoryW(sys_dir, MAX_PATH) == 0) return;
  std::wstring cmd_exe = std::wstring(sys_dir) + L"\\cmd.exe";
  std::wstring cmd = L"\"" + cmd_exe + L"\" /d /s /c \"ping -n 2 127.0.0.1 >nul & del /f /q \"" +
                     g_state->self_exe + L"\" & rmdir \"" + g_state->install_dir + L"\"\"";
  STARTUPINFOW si{};
  si.cb = sizeof(si);
  PROCESS_INFORMATION pi{};
  std::vector<wchar_t> cmd_buf(cmd.begin(), cmd.end());
  cmd_buf.push_back(L'\0');
  if (CreateProcessW(cmd_exe.c_str(), cmd_buf.data(), nullptr, nullptr, FALSE,
                     CREATE_NO_WINDOW, nullptr, nullptr, &si, &pi)) {
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
  }
}

void BuildHits(RECT rc) {
  if (!g_state) return;
  float w = static_cast<float>(rc.right - rc.left);
  float h = static_cast<float>(rc.bottom - rc.top);

  std::vector<HitRect> prev = g_state->hits;
  auto preserve = [&](HitRect hr) {
    for (const auto& p : prev) {
      if (p.id == hr.id) {
        hr.hovered = p.hovered;
        hr.pressed = p.pressed;
        hr.hover_t = p.hover_t;
        hr.switch_t = p.switch_t;
        hr.switch_init = p.switch_init;
        break;
      }
    }
    if (!hr.switch_init && hr.id == kHitChkDeleteSettings) {
      hr.switch_t = g_state->chk_delete_settings ? 1.0f : 0.0f;
      hr.switch_init = true;
    }
    return hr;
  };

  g_state->hits.clear();
  float pad = S(24);
  float btn_sz = S(28);
  g_state->hits.push_back(preserve({kHitClose, Gdiplus::RectF(w - S(16) - btn_sz, S(12), btn_sz, btn_sz)}));
  g_state->hits.push_back(preserve({kHitMin, Gdiplus::RectF(w - S(16) - btn_sz * 2 - S(6), S(12), btn_sz, btn_sz)}));

  float btn_h = S(38);
  float btn_y = h - S(15) - btn_h;

  if (g_state->page == kPageConfirm) {
    g_state->hits.push_back(preserve(
        {kHitChkDeleteSettings, Gdiplus::RectF(pad, S(186), w - pad * 2, S(38))}));
    float pri_w = S(124);
    float sec_w = S(96);
    g_state->hits.push_back(preserve({kHitPrimary, Gdiplus::RectF(w - pad - pri_w, btn_y, pri_w, btn_h)}));
    g_state->hits.push_back(preserve({kHitCancel, Gdiplus::RectF(w - pad - pri_w - S(3) - sec_w, btn_y, sec_w, btn_h)}));
  } else if (g_state->page == kPageDone) {
    float pri_w = S(124);
    g_state->hits.push_back(preserve({kHitPrimary, Gdiplus::RectF(w - pad - pri_w, btn_y, pri_w, btn_h)}));
  }
}

const HitRect* FindHit(int id) {
  if (!g_state) return nullptr;
  for (const auto& h : g_state->hits) {
    if (h.id == id) return &h;
  }
  return nullptr;
}

void BuildAsymRoundRect(Gdiplus::GraphicsPath& path, const Gdiplus::RectF& r, float rl, float rr) {
  float max_d = std::max(0.5f, std::min(r.Width, r.Height));
  float dl = std::min(max_d, std::max(0.5f, rl * 2.0f));
  float dr = std::min(max_d, std::max(0.5f, rr * 2.0f));
  path.Reset();
  path.AddArc(r.X, r.Y, dl, dl, 180, 90);
  path.AddArc(r.X + r.Width - dr, r.Y, dr, dr, 270, 90);
  path.AddArc(r.X + r.Width - dr, r.Y + r.Height - dr, dr, dr, 0, 90);
  path.AddArc(r.X, r.Y + r.Height - dl, dl, dl, 90, 90);
  path.CloseFigure();
}

void DrawConnectedButton(
    Gdiplus::Graphics& g,
    const Gdiplus::FontFamily& fam,
    const HitRect& hr,
    const wchar_t* text,
    bool danger,
    float rl,
    float rr,
    float font_px) {
  Gdiplus::GraphicsPath gp;
  BuildAsymRoundRect(gp, hr.rect, rl, rr);
  if (danger) {
    int r_col = hr.pressed ? 210 : static_cast<int>(255 - 20 * hr.hover_t);
    int g_col = hr.pressed ? 34 : static_cast<int>(45 + 12 * hr.hover_t);
    int b_col = hr.pressed ? 34 : static_cast<int>(45 + 12 * hr.hover_t);
    Gdiplus::SolidBrush bg(Gdiplus::Color(255, r_col, g_col, b_col));
    g.FillPath(&bg, &gp);
    Gdiplus::SolidBrush fg(Gdiplus::Color(255, 255, 255, 255));
    Gdiplus::Font f(&fam, font_px, Gdiplus::FontStyleBold, Gdiplus::UnitPixel);
    Gdiplus::StringFormat fmt;
    fmt.SetAlignment(Gdiplus::StringAlignmentCenter);
    fmt.SetLineAlignment(Gdiplus::StringAlignmentCenter);
    g.DrawString(text, -1, &f, hr.rect, &fmt, &fg);
  } else {
    int lum = hr.pressed ? 46 : static_cast<int>(18 + 18 * hr.hover_t);
    int b_lum = 42 + static_cast<int>(20 * hr.hover_t);
    Gdiplus::SolidBrush bg(Gdiplus::Color(255, lum, lum, lum));
    Gdiplus::Pen bd(Gdiplus::Color(255, b_lum, b_lum, b_lum), 1.0f);
    g.FillPath(&bg, &gp);
    g.DrawPath(&bd, &gp);
    Gdiplus::SolidBrush fg(Gdiplus::Color(255, 242, 242, 242));
    Gdiplus::Font f(&fam, font_px, Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
    Gdiplus::StringFormat fmt;
    fmt.SetAlignment(Gdiplus::StringAlignmentCenter);
    fmt.SetLineAlignment(Gdiplus::StringAlignmentCenter);
    g.DrawString(text, -1, &f, hr.rect, &fmt, &fg);
  }
}

void PaintWindow(HWND hwnd) {
  PAINTSTRUCT ps{};
  HDC hdc = BeginPaint(hwnd, &ps);
  RECT rc{};
  GetClientRect(hwnd, &rc);
  int cw = std::max<int>(1, rc.right - rc.left);
  int ch = std::max<int>(1, rc.bottom - rc.top);

  BuildHits(rc);

  Gdiplus::Bitmap back_buf(cw, ch, PixelFormat32bppPARGB);
  Gdiplus::Graphics g(&back_buf);
  g.SetSmoothingMode(Gdiplus::SmoothingModeAntiAlias);
  g.SetTextRenderingHint(Gdiplus::TextRenderingHintClearTypeGridFit);

  Gdiplus::SolidBrush bg_br(Gdiplus::Color(255, 0, 0, 0));
  g.FillRectangle(&bg_br, 0, 0, cw, ch);
  Gdiplus::Pen frame_pen(Gdiplus::Color(255, 28, 28, 28), 1.0f);
  g.DrawRectangle(&frame_pen, 0.5f, 0.5f, cw - 1.0f, ch - 1.0f);

  float pad = S(24);
  auto fam = CreateUiFontFamily();
  std::wstring badge = g_state->installed_version.empty()
                           ? std::wstring(L"Удаление")
                           : (g_state->installed_version + L" / Удаление");
  DrawWordmark(g, *fam, pad, S(16), S(19), badge.c_str());

  Gdiplus::Pen div_pen(Gdiplus::Color(255, 22, 22, 22), 1.0f);
  g.DrawLine(&div_pen, 1.0f, S(52), static_cast<float>(cw) - 1.0f, S(52));

  if (const auto* min_btn = FindHit(kHitMin)) {
    if (const auto* cls_btn = FindHit(kHitClose)) {
      DrawWindowControls(g, *min_btn, *cls_btn);
    }
  }

  Gdiplus::StringFormat fmt_left;
  fmt_left.SetAlignment(Gdiplus::StringAlignmentNear);
  fmt_left.SetLineAlignment(Gdiplus::StringAlignmentNear);
  fmt_left.SetTrimming(Gdiplus::StringTrimmingEllipsisPath);
  fmt_left.SetFormatFlags(Gdiplus::StringFormatFlagsNoWrap);

  Gdiplus::Font title_font(fam.get(), S(17), Gdiplus::FontStyleBold, Gdiplus::UnitPixel);
  Gdiplus::Font sub_font(fam.get(), S(12), Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
  Gdiplus::SolidBrush white_br(Gdiplus::Color(255, 242, 242, 242));
  Gdiplus::SolidBrush muted_br(Gdiplus::Color(255, 134, 134, 134));

  if (g_state->page == kPageConfirm) {
    g.DrawString(L"Удалить XyREC?", -1, &title_font,
                 Gdiplus::PointF(pad, S(68)), &fmt_left, &white_br);

    Gdiplus::RectF dir_box(pad, S(100), cw - pad * 2, S(38));
    FillRoundRect(g, dir_box, S(10), Gdiplus::Color(255, 14, 14, 14));
    DrawRoundRect(g, dir_box, S(10), Gdiplus::Color(255, 32, 32, 32), 1.0f);
    Gdiplus::StringFormat fmt_mid;
    fmt_mid.SetAlignment(Gdiplus::StringAlignmentNear);
    fmt_mid.SetLineAlignment(Gdiplus::StringAlignmentCenter);
    fmt_mid.SetTrimming(Gdiplus::StringTrimmingEllipsisPath);
    fmt_mid.SetFormatFlags(Gdiplus::StringFormatFlagsNoWrap);
    g.DrawString(g_state->install_dir.c_str(), -1, &sub_font,
                 Gdiplus::RectF(dir_box.X + S(12), dir_box.Y, dir_box.Width - S(24), dir_box.Height),
                 &fmt_mid, &white_br);

    g.DrawString(L"Записи в папке «Видео\\XyREC» не будут затронуты.", -1, &sub_font,
                 Gdiplus::PointF(pad, S(148)), &fmt_left, &muted_br);

    g.DrawLine(&div_pen, pad, S(176), static_cast<float>(cw) - pad, S(176));

    if (const auto* chk = FindHit(kHitChkDeleteSettings)) {
      DrawSwitchRow(g, *fam, *chk, L"Удалить настройки (%LOCALAPPDATA%\\XyREC)",
                    g_state->chk_delete_settings, S(12.5f), S(34), S(19));
    }

    float foot_y = static_cast<float>(ch) - S(66);
    g.DrawLine(&div_pen, 1.0f, foot_y, static_cast<float>(cw) - 1.0f, foot_y);

    if (const auto* cancel_btn = FindHit(kHitCancel)) {
      DrawConnectedButton(g, *fam, *cancel_btn, L"Отмена", false, cancel_btn->rect.Height * 0.5f, S(4), S(13));
    }
    if (const auto* rm_btn = FindHit(kHitPrimary)) {
      DrawConnectedButton(g, *fam, *rm_btn, L"Удалить", true, S(4), rm_btn->rect.Height * 0.5f, S(13));
    }
  } else if (g_state->page == kPageRemoving) {
    g.DrawString(L"Удаление XyREC", -1, &title_font,
                 Gdiplus::PointF(pad, S(104)), &fmt_left, &white_br);
    std::wstring st;
    {
      std::lock_guard<std::mutex> lk(g_state->status_mtx);
      st = g_state->status_text;
    }
    g.DrawString(st.c_str(), -1, &sub_font,
                 Gdiplus::RectF(pad, S(136), cw - pad * 2 - S(52), S(20)), &fmt_left, &muted_br);

    Gdiplus::StringFormat fmt_right;
    fmt_right.SetAlignment(Gdiplus::StringAlignmentFar);
    fmt_right.SetLineAlignment(Gdiplus::StringAlignmentNear);
    int pct = static_cast<int>(std::round(g_state->visual_progress * 100.0f));
    wchar_t pct_str[16]{};
    swprintf_s(pct_str, L"%d%%", pct);
    g.DrawString(pct_str, -1, &sub_font,
                 Gdiplus::RectF(cw - pad - S(48), S(136), S(48), S(20)), &fmt_right, &white_br);

    Gdiplus::RectF track(pad, S(164), cw - pad * 2, S(6));
    DrawProgressTrack(g, track, g_state->visual_progress);
  } else if (g_state->page == kPageDone) {
    Gdiplus::SolidBrush badge_br(Gdiplus::Color(255, 255, 255, 255));
    g.FillEllipse(&badge_br, pad, S(86), S(38), S(38));
    Gdiplus::Pen check_pen(Gdiplus::Color(255, 0, 0, 0), S(2.6f));
    check_pen.SetStartCap(Gdiplus::LineCapRound);
    check_pen.SetEndCap(Gdiplus::LineCapRound);
    check_pen.SetLineJoin(Gdiplus::LineJoinRound);
    Gdiplus::PointF pts[3] = {
        Gdiplus::PointF(pad + S(11), S(105)),
        Gdiplus::PointF(pad + S(17), S(112)),
        Gdiplus::PointF(pad + S(27), S(99)),
    };
    g.DrawLines(&check_pen, pts, 3);

    g.DrawString(L"XyREC удалён", -1, &title_font,
                 Gdiplus::PointF(pad + S(52), S(94)), &fmt_left, &white_br);
    g.DrawString(L"Файлы приложения, реестр и ярлыки очищены.", -1, &sub_font,
                 Gdiplus::PointF(pad, S(142)), &fmt_left, &muted_br);
    float foot_y = static_cast<float>(ch) - S(66);
    g.DrawLine(&div_pen, 1.0f, foot_y, static_cast<float>(cw) - 1.0f, foot_y);
    if (const auto* done_btn = FindHit(kHitPrimary)) {
      DrawPillButton(g, *fam, *done_btn, L"Закрыть", true, S(13));
    }
  }

  Gdiplus::Graphics screen(hdc);
  screen.DrawImage(&back_buf, 0, 0);
  EndPaint(hwnd, &ps);
}

void HandleClick(HWND hwnd, int hit_id) {
  if (!g_state) return;
  switch (hit_id) {
    case kHitMin:
      ShowWindow(hwnd, SW_MINIMIZE);
      break;
    case kHitClose:
    case kHitCancel:
      if (g_state->page != kPageRemoving) PostMessageW(hwnd, WM_CLOSE, 0, 0);
      break;
    case kHitChkDeleteSettings:
      g_state->chk_delete_settings = !g_state->chk_delete_settings;
      InvalidateRect(hwnd, nullptr, FALSE);
      break;
    case kHitPrimary:
      if (g_state->page == kPageConfirm) {
        g_state->page = kPageRemoving;
        g_state->visual_progress = 0.05f;
        g_state->target_progress.store(0.15f, std::memory_order_release);
        g_state->worker = std::thread(RunUninstallWorker);
        InvalidateRect(hwnd, nullptr, FALSE);
      } else if (g_state->page == kPageDone) {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
      }
      break;
  }
}

LRESULT CALLBACK UninstWndProc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
  switch (msg) {
    case WM_NCCALCSIZE:
      if (wparam == TRUE) return 0;
      break;

    case WM_NCHITTEST: {
      POINT pt{GET_X_LPARAM(lparam), GET_Y_LPARAM(lparam)};
      ScreenToClient(hwnd, &pt);
      if (pt.y < static_cast<LONG>(S(52))) {
        for (const auto& h : g_state->hits) {
          if ((h.id == kHitMin || h.id == kHitClose) &&
              h.rect.Contains(static_cast<float>(pt.x), static_cast<float>(pt.y))) {
            return HTCLIENT;
          }
        }
        return HTCAPTION;
      }
      return HTCLIENT;
    }

    case WM_SETCURSOR:
      if (LOWORD(lparam) == HTCLIENT && g_state) {
        for (const auto& h : g_state->hits) {
          if (h.hovered) {
            SetCursor(LoadCursorW(nullptr, IDC_HAND));
            return TRUE;
          }
        }
        SetCursor(LoadCursorW(nullptr, IDC_ARROW));
        return TRUE;
      }
      break;

    case WM_MOUSEMOVE: {
      if (!g_state) break;
      if (!g_state->mouse_tracked) {
        TRACKMOUSEEVENT tme{sizeof(tme), TME_LEAVE, hwnd, 0};
        TrackMouseEvent(&tme);
        g_state->mouse_tracked = true;
      }
      float x = static_cast<float>(GET_X_LPARAM(lparam));
      float y = static_cast<float>(GET_Y_LPARAM(lparam));
      bool changed = false;
      for (auto& h : g_state->hits) {
        bool now = h.rect.Contains(x, y);
        if (h.hovered != now) {
          h.hovered = now;
          changed = true;
        }
      }
      if (changed) InvalidateRect(hwnd, nullptr, FALSE);
      break;
    }

    case WM_MOUSELEAVE:
      if (g_state) {
        g_state->mouse_tracked = false;
        for (auto& h : g_state->hits) {
          h.hovered = false;
          h.pressed = false;
        }
        InvalidateRect(hwnd, nullptr, FALSE);
      }
      break;

    case WM_LBUTTONDOWN: {
      if (!g_state) break;
      float x = static_cast<float>(GET_X_LPARAM(lparam));
      float y = static_cast<float>(GET_Y_LPARAM(lparam));
      g_state->captured_hit = kHitNone;
      for (auto& h : g_state->hits) {
        if (h.rect.Contains(x, y)) {
          h.pressed = true;
          g_state->captured_hit = h.id;
          SetCapture(hwnd);
          InvalidateRect(hwnd, nullptr, FALSE);
          break;
        }
      }
      break;
    }

    case WM_CAPTURECHANGED:
      if (g_state) {
        g_state->captured_hit = kHitNone;
        for (auto& h : g_state->hits) h.pressed = false;
        InvalidateRect(hwnd, nullptr, FALSE);
      }
      return 0;

    case WM_LBUTTONUP: {
      if (!g_state) break;
      float x = static_cast<float>(GET_X_LPARAM(lparam));
      float y = static_cast<float>(GET_Y_LPARAM(lparam));
      int fire_id = kHitNone;
      for (auto& h : g_state->hits) {
        if (h.pressed && h.id == g_state->captured_hit && h.rect.Contains(x, y)) {
          fire_id = h.id;
        }
        h.pressed = false;
      }
      g_state->captured_hit = kHitNone;
      if (GetCapture() == hwnd) ReleaseCapture();
      InvalidateRect(hwnd, nullptr, FALSE);
      if (fire_id != kHitNone) HandleClick(hwnd, fire_id);
      break;
    }

    case WM_TIMER:
      if (wparam == kAnimTimerId && g_state) {
        bool need_redraw = false;
        for (auto& h : g_state->hits) {
          float tgt = h.hovered ? 1.0f : 0.0f;
          float diff = tgt - h.hover_t;
          if (std::fabs(diff) > 0.01f) {
            h.hover_t += diff * 0.28f;
            need_redraw = true;
          } else if (h.hover_t != tgt) {
            h.hover_t = tgt;
            need_redraw = true;
          }

          if (h.id == kHitChkDeleteSettings) {
            float stgt = g_state->chk_delete_settings ? 1.0f : 0.0f;
            float sdiff = stgt - h.switch_t;
            if (std::fabs(sdiff) > 0.01f) {
              h.switch_t += sdiff * 0.30f;
              need_redraw = true;
            } else if (h.switch_t != stgt) {
              h.switch_t = stgt;
              need_redraw = true;
            }
          }
        }
        if (g_state->page == kPageRemoving) {
          float tgt = g_state->target_progress.load(std::memory_order_acquire);
          float diff = tgt - g_state->visual_progress;
          if (std::fabs(diff) > 0.002f) {
            g_state->visual_progress += diff * 0.22f;
            need_redraw = true;
          }
        }
        if (need_redraw) InvalidateRect(hwnd, nullptr, FALSE);
      }
      break;

    case WM_APP_DONE:
      if (g_state) {
        if (g_state->worker.joinable()) g_state->worker.join();
        g_state->page = kPageDone;
        InvalidateRect(hwnd, nullptr, FALSE);
      }
      return 0;

    case WM_PAINT:
      PaintWindow(hwnd);
      return 0;

    case WM_ERASEBKGND:
      return 1;

    case WM_CLOSE:
      if (g_state && g_state->page == kPageRemoving) return 0;
      DestroyWindow(hwnd);
      return 0;

    case WM_DESTROY:
      KillTimer(hwnd, kAnimTimerId);
      if (g_state && g_state->worker.joinable()) g_state->worker.join();
      if (g_state && g_state->removed_ok) ScheduleSelfDelete();
      PostQuitMessage(0);
      return 0;
  }
  return DefWindowProcW(hwnd, msg, wparam, lparam);
}

}

int WINAPI wWinMain(HINSTANCE hInstance, HINSTANCE, PWSTR, int) {
  SetProcessDPIAware();
  CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);

  Gdiplus::GdiplusStartupInput gdi_in;
  ULONG_PTR gdi_token = 0;
  Gdiplus::GdiplusStartup(&gdi_token, &gdi_in, nullptr);

  UninstallerState state{};
  g_state = &state;
  state.self_exe = GetExePath();
  std::wstring self_dir = GetDirName(state.self_exe);
  std::wstring reg_dir = ReadRegSz(
      HKEY_CURRENT_USER,
      L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\XyREC",
      L"InstallLocation");
  auto trim_sep = [](std::wstring p) -> std::wstring {
    while (p.size() > 3 && (p.back() == L'\\' || p.back() == L'/')) p.pop_back();
    return p;
  };
  std::wstring self_dir_norm = trim_sep(self_dir);
  std::wstring reg_dir_norm = trim_sep(reg_dir);
  auto is_valid_install_dir = [](const std::wstring& p) -> bool {
    if (p.size() <= 3) return false;
    std::wstring exe_check = p + L"\\xyrec.exe";
    return GetFileAttributesW(exe_check.c_str()) != INVALID_FILE_ATTRIBUTES;
  };
  if (!reg_dir_norm.empty() && is_valid_install_dir(reg_dir_norm)) {
    state.install_dir = reg_dir_norm;
  } else if (is_valid_install_dir(self_dir_norm)) {
    state.install_dir = self_dir_norm;
  } else {
    MessageBoxW(nullptr, L"Запустите uninstall.exe из папки установки XyREC.", L"XyREC", MB_ICONWARNING);
    Gdiplus::GdiplusShutdown(gdi_token);
    CoUninitialize();
    return 1;
  }
  state.installed_version = ReadRegSz(
      HKEY_CURRENT_USER,
      L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\XyREC",
      L"DisplayVersion");

  const wchar_t* kCls = L"XYREC_UNINST_WND";
  WNDCLASSEXW wc{};
  wc.cbSize = sizeof(wc);
  wc.lpfnWndProc = UninstWndProc;
  wc.hInstance = hInstance;
  wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
  wc.hIcon = static_cast<HICON>(LoadImageW(
      hInstance, MAKEINTRESOURCEW(1), IMAGE_ICON,
      GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON), LR_DEFAULTCOLOR));
  wc.hIconSm = static_cast<HICON>(LoadImageW(
      hInstance, MAKEINTRESOURCEW(1), IMAGE_ICON,
      GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR));
  wc.hbrBackground = CreateSolidBrush(RGB(0, 0, 0));
  wc.lpszClassName = kCls;
  RegisterClassExW(&wc);

  POINT zero{0, 0};
  HMONITOR mon = MonitorFromPoint(zero, MONITOR_DEFAULTTOPRIMARY);
  MONITORINFO mi{sizeof(mi)};
  GetMonitorInfoW(mon, &mi);
  UINT init_dpi = 96;
  using FnGetDpiForMonitor = HRESULT(WINAPI*)(HMONITOR, int, UINT*, UINT*);
  if (HMODULE sh = LoadLibraryW(L"Shcore.dll")) {
    auto fn = reinterpret_cast<FnGetDpiForMonitor>(GetProcAddress(sh, "GetDpiForMonitor"));
    UINT dx = 96, dy = 96;
    if (fn && SUCCEEDED(fn(mon, 0, &dx, &dy))) init_dpi = dx;
  }
  state.dpi = init_dpi;

  int win_w = ScaleDpi(460, init_dpi);
  int win_h = ScaleDpi(324, init_dpi);
  int win_x = mi.rcWork.left + ((mi.rcWork.right - mi.rcWork.left) - win_w) / 2;
  int win_y = mi.rcWork.top + ((mi.rcWork.bottom - mi.rcWork.top) - win_h) / 2;

  HWND hwnd = CreateWindowExW(
      WS_EX_APPWINDOW, kCls, L"XyREC — Удаление",
      WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU | WS_CLIPCHILDREN,
      win_x, win_y, win_w, win_h, nullptr, nullptr, hInstance, nullptr);
  if (!hwnd) return 1;

  state.hwnd = hwnd;
  state.dpi = GetDpiForHwnd(hwnd);
  ApplyFramelessDarkTheme(hwnd);
  SetTimer(hwnd, kAnimTimerId, 16, nullptr);
  ShowWindow(hwnd, SW_SHOWNORMAL);
  UpdateWindow(hwnd);

  MSG msg{};
  while (GetMessageW(&msg, nullptr, 0, 0)) {
    TranslateMessage(&msg);
    DispatchMessageW(&msg);
  }

  Gdiplus::GdiplusShutdown(gdi_token);
  CoUninitialize();
  return 0;
}
