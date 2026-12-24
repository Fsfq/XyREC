#pragma once

#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0A00
#endif
#ifndef UNICODE
#define UNICODE
#endif
#ifndef _UNICODE
#define _UNICODE
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif

#include <windows.h>
#include <windowsx.h>
#include <dwmapi.h>
#include <objidl.h>
#include <gdiplus.h>
#include <shellapi.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <tlhelp32.h>

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <memory>
#include <string>
#include <vector>

#ifndef DWMWA_USE_IMMERSIVE_DARK_MODE
#define DWMWA_USE_IMMERSIVE_DARK_MODE 20
#endif
#ifndef DWMWA_WINDOW_CORNER_PREFERENCE
#define DWMWA_WINDOW_CORNER_PREFERENCE 33
#endif
#ifndef DWMWCP_ROUND
#define DWMWCP_ROUND 2
#endif

namespace xyrec_setup {

inline int ScaleDpi(int logical, UINT dpi) {
  return MulDiv(logical, static_cast<int>(dpi), 96);
}

inline UINT GetDpiForHwnd(HWND hwnd) {
  using FnGetDpiForWindow = UINT(WINAPI*)(HWND);
  static FnGetDpiForWindow fn = []() -> FnGetDpiForWindow {
    HMODULE u32 = GetModuleHandleW(L"user32.dll");
    return u32 ? reinterpret_cast<FnGetDpiForWindow>(
                     GetProcAddress(u32, "GetDpiForWindow"))
               : nullptr;
  }();
  if (fn && hwnd) {
    UINT d = fn(hwnd);
    if (d > 0) return d;
  }
  return 96;
}

inline void ApplyFramelessDarkTheme(HWND hwnd) {
  BOOL dark = TRUE;
  DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark, sizeof(dark));
  DWORD corner = DWMWCP_ROUND;
  DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner, sizeof(corner));
  MARGINS m{0, 0, 0, 1};
  DwmExtendFrameIntoClientArea(hwnd, &m);
  SetWindowPos(
      hwnd, nullptr, 0, 0, 0, 0,
      SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
}

inline std::wstring GetExePath() {
  std::wstring buf(MAX_PATH, L'\0');
  for (;;) {
    DWORD len = GetModuleFileNameW(nullptr, &buf[0], static_cast<DWORD>(buf.size()));
    if (len == 0) return L"";
    if (len < buf.size() - 1) {
      buf.resize(len);
      return buf;
    }
    buf.resize(buf.size() * 2);
  }
}

inline std::wstring GetDirName(const std::wstring& path) {
  size_t pos = path.find_last_of(L"\\/");
  return (pos == std::wstring::npos) ? L"" : path.substr(0, pos);
}

inline std::wstring Utf8ToWide(const std::string& s) {
  if (s.empty()) return L"";
  int len = MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), nullptr, 0);
  if (len <= 0) return L"";
  std::wstring out(len, L'\0');
  MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), &out[0], len);
  return out;
}

inline bool CreateDirsRecursive(const std::wstring& dir) {
  if (dir.empty()) return false;
  DWORD attr = GetFileAttributesW(dir.c_str());
  if (attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_DIRECTORY)) {
    return true;
  }
  size_t pos = dir.find_last_of(L"\\/");
  if (pos != std::wstring::npos && pos > 2) {
    CreateDirsRecursive(dir.substr(0, pos));
  }
  return CreateDirectoryW(dir.c_str(), nullptr) ||
         GetLastError() == ERROR_ALREADY_EXISTS;
}

inline bool DeleteTreeExcept(const std::wstring& dir_in, const std::wstring& keep_file_lower) {
  std::wstring dir = dir_in;
  while (dir.size() > 3 && (dir.back() == L'\\' || dir.back() == L'/')) {
    dir.pop_back();
  }
  std::wstring pattern = dir + L"\\*";
  WIN32_FIND_DATAW fd{};
  HANDLE h = FindFirstFileW(pattern.c_str(), &fd);
  if (h == INVALID_HANDLE_VALUE) return false;
  bool any_kept = false;
  do {
    std::wstring name = fd.cFileName;
    if (name == L"." || name == L"..") continue;
    std::wstring full = dir + L"\\" + name;
    if (fd.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) {
      any_kept = true;
      continue;
    }
    if (fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) {
      if (!DeleteTreeExcept(full, L"")) {
        any_kept = true;
      } else {
        RemoveDirectoryW(full.c_str());
      }
    } else {
      std::wstring lower = full;
      std::transform(lower.begin(), lower.end(), lower.begin(), ::towlower);
      if (!keep_file_lower.empty() && lower == keep_file_lower) {
        any_kept = true;
        continue;
      }
      SetFileAttributesW(full.c_str(), FILE_ATTRIBUTE_NORMAL);
      if (!DeleteFileW(full.c_str())) {
        any_kept = true;
      }
    }
  } while (FindNextFileW(h, &fd));
  FindClose(h);
  return !any_kept;
}

inline void KillRunningProcess(const wchar_t* exe_name) {
  HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
  if (snap == INVALID_HANDLE_VALUE) return;
  PROCESSENTRY32W pe{};
  pe.dwSize = sizeof(pe);
  DWORD self_pid = GetCurrentProcessId();
  if (Process32FirstW(snap, &pe)) {
    do {
      if (pe.th32ProcessID != self_pid && _wcsicmp(pe.szExeFile, exe_name) == 0) {
        HANDLE proc = OpenProcess(PROCESS_TERMINATE | SYNCHRONIZE, FALSE, pe.th32ProcessID);
        if (proc) {
          TerminateProcess(proc, 0);
          WaitForSingleObject(proc, 2500);
          CloseHandle(proc);
        }
      }
    } while (Process32NextW(snap, &pe));
  }
  CloseHandle(snap);
}

inline std::wstring GetKnownFolder(REFKNOWNFOLDERID id) {
  PWSTR raw = nullptr;
  std::wstring out;
  if (SUCCEEDED(SHGetKnownFolderPath(id, 0, nullptr, &raw)) && raw) {
    out = raw;
    CoTaskMemFree(raw);
  }
  return out;
}

inline bool CreateShortcutFile(
    const std::wstring& target_exe,
    const std::wstring& lnk_path,
    const std::wstring& work_dir,
    const std::wstring& desc) {
  CreateDirsRecursive(GetDirName(lnk_path));
  IShellLinkW* link = nullptr;
  HRESULT hr = CoCreateInstance(
      CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_IShellLinkW,
      reinterpret_cast<void**>(&link));
  if (FAILED(hr) || !link) return false;
  link->SetPath(target_exe.c_str());
  link->SetWorkingDirectory(work_dir.c_str());
  link->SetDescription(desc.c_str());
  link->SetIconLocation(target_exe.c_str(), 0);
  IPersistFile* pf = nullptr;
  bool ok = false;
  if (SUCCEEDED(link->QueryInterface(IID_IPersistFile, reinterpret_cast<void**>(&pf))) && pf) {
    ok = SUCCEEDED(pf->Save(lnk_path.c_str(), TRUE));
    pf->Release();
  }
  link->Release();
  return ok;
}

inline std::wstring PickFolderDialog(HWND owner, const std::wstring& initial) {
  std::wstring result;
  IFileOpenDialog* dlg = nullptr;
  HRESULT hr = CoCreateInstance(
      CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER, IID_IFileOpenDialog,
      reinterpret_cast<void**>(&dlg));
  if (FAILED(hr) || !dlg) return result;
  DWORD opts = 0;
  if (SUCCEEDED(dlg->GetOptions(&opts))) {
    dlg->SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
  }
  dlg->SetTitle(L"Выберите папку установки XyREC");
  if (!initial.empty()) {
    IShellItem* init_item = nullptr;
    if (SUCCEEDED(SHCreateItemFromParsingName(initial.c_str(), nullptr, IID_IShellItem,
                                             reinterpret_cast<void**>(&init_item))) &&
        init_item) {
      dlg->SetFolder(init_item);
      init_item->Release();
    }
  }
  if (SUCCEEDED(dlg->Show(owner))) {
    IShellItem* item = nullptr;
    if (SUCCEEDED(dlg->GetResult(&item)) && item) {
      PWSTR path = nullptr;
      if (SUCCEEDED(item->GetDisplayName(SIGDN_FILESYSPATH, &path)) && path) {
        result = path;
        CoTaskMemFree(path);
      }
      item->Release();
    }
  }
  dlg->Release();
  return result;
}

struct HitRect {
  int id = 0;
  Gdiplus::RectF rect{};
  bool hovered = false;
  bool pressed = false;
  float hover_t = 0.0f;
  float switch_t = 0.0f;
  bool switch_init = false;
};

inline void AddRoundRect(Gdiplus::GraphicsPath& path, const Gdiplus::RectF& r, float radius) {
  float d = std::min(radius * 2.0f, std::min(r.Width, r.Height));
  if (d <= 0.5f) {
    path.AddRectangle(r);
    return;
  }
  path.AddArc(r.X, r.Y, d, d, 180.0f, 90.0f);
  path.AddArc(r.GetRight() - d, r.Y, d, d, 270.0f, 90.0f);
  path.AddArc(r.GetRight() - d, r.GetBottom() - d, d, d, 0.0f, 90.0f);
  path.AddArc(r.X, r.GetBottom() - d, d, d, 90.0f, 90.0f);
  path.CloseFigure();
}

inline void FillRoundRect(
    Gdiplus::Graphics& g,
    const Gdiplus::RectF& r,
    float radius,
    Gdiplus::Color fill) {
  Gdiplus::GraphicsPath path;
  AddRoundRect(path, r, radius);
  Gdiplus::SolidBrush br(fill);
  g.FillPath(&br, &path);
}

inline void DrawRoundRect(
    Gdiplus::Graphics& g,
    const Gdiplus::RectF& r,
    float radius,
    Gdiplus::Color stroke,
    float width = 1.0f) {
  Gdiplus::GraphicsPath path;
  AddRoundRect(path, r, radius);
  Gdiplus::Pen pen(stroke, width);
  g.DrawPath(&pen, &path);
}

inline Gdiplus::Color LerpColor(Gdiplus::Color a, Gdiplus::Color b, float t) {
  t = std::max(0.0f, std::min(1.0f, t));
  auto ch = [t](BYTE x, BYTE y) -> BYTE {
    return static_cast<BYTE>(x + (y - x) * t + 0.5f);
  };
  return Gdiplus::Color(
      ch(a.GetA(), b.GetA()),
      ch(a.GetR(), b.GetR()),
      ch(a.GetG(), b.GetG()),
      ch(a.GetB(), b.GetB()));
}

inline std::unique_ptr<Gdiplus::FontFamily> CreateUiFontFamily() {
  auto fam = std::make_unique<Gdiplus::FontFamily>(L"Segoe UI Variable Text");
  if (!fam->IsAvailable()) {
    fam = std::make_unique<Gdiplus::FontFamily>(L"Segoe UI");
  }
  return fam;
}

inline void DrawWordmark(
    Gdiplus::Graphics& g,
    const Gdiplus::FontFamily& fam,
    float x,
    float y,
    float font_px,
    const wchar_t* subtitle) {
  Gdiplus::Font font(&fam, font_px, Gdiplus::FontStyleBold, Gdiplus::UnitPixel);
  Gdiplus::StringFormat fmt(Gdiplus::StringFormat::GenericTypographic());
  fmt.SetFormatFlags(Gdiplus::StringFormatFlagsNoWrap);

  Gdiplus::SolidBrush white_br(Gdiplus::Color(255, 255, 255, 255));
  Gdiplus::SolidBrush red_br(Gdiplus::Color(255, 255, 45, 45));

  Gdiplus::RectF b1, b2, b3;
  g.MeasureString(L"Xy", 2, &font, Gdiplus::PointF(x, y), &fmt, &b1);
  g.DrawString(L"Xy", 2, &font, Gdiplus::PointF(x, y), &fmt, &white_br);

  float x2 = x + b1.Width - 0.5f;
  g.MeasureString(L"R", 1, &font, Gdiplus::PointF(x2, y), &fmt, &b2);
  g.DrawString(L"R", 1, &font, Gdiplus::PointF(x2, y), &fmt, &red_br);

  float x3 = x2 + b2.Width - 0.5f;
  g.MeasureString(L"EC", 2, &font, Gdiplus::PointF(x3, y), &fmt, &b3);
  g.DrawString(L"EC", 2, &font, Gdiplus::PointF(x3, y), &fmt, &white_br);

  if (subtitle && *subtitle) {
    float tx = x3 + b3.Width + 10.0f;
    Gdiplus::Font sub_font(&fam, font_px * 0.62f, Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
    Gdiplus::RectF sb;
    g.MeasureString(subtitle, -1, &sub_font, Gdiplus::PointF(0, 0), &fmt, &sb);
    float ty = y + (b1.Height - sb.Height) * 0.5f + 1.0f;
    Gdiplus::SolidBrush muted_br(Gdiplus::Color(255, 128, 128, 128));
    g.DrawString(subtitle, -1, &sub_font, Gdiplus::PointF(tx, ty), &fmt, &muted_br);
  }
}

inline void DrawWindowControls(
    Gdiplus::Graphics& g,
    const HitRect& min_btn,
    const HitRect& close_btn) {
  auto draw_circle = [&](const HitRect& btn, bool is_close) {
    if (btn.hover_t > 0.01f) {
      Gdiplus::Color bg = is_close
                              ? LerpColor(Gdiplus::Color(0, 0, 0, 0),
                                          Gdiplus::Color(255, 180, 36, 36), btn.hover_t)
                              : LerpColor(Gdiplus::Color(0, 0, 0, 0),
                                          Gdiplus::Color(255, 34, 34, 34), btn.hover_t);
      FillRoundRect(g, btn.rect, btn.rect.Height * 0.5f, bg);
    }
    Gdiplus::Color fg = btn.hovered && is_close
                            ? Gdiplus::Color(255, 255, 255, 255)
                            : LerpColor(Gdiplus::Color(255, 145, 145, 145),
                                        Gdiplus::Color(255, 255, 255, 255), btn.hover_t);
    Gdiplus::Pen pen(fg, 1.35f);
    float cx = btn.rect.X + btn.rect.Width * 0.5f;
    float cy = btn.rect.Y + btn.rect.Height * 0.5f;
    float r = 4.0f;
    if (is_close) {
      g.DrawLine(&pen, cx - r, cy - r, cx + r, cy + r);
      g.DrawLine(&pen, cx + r, cy - r, cx - r, cy + r);
    } else {
      g.DrawLine(&pen, cx - r, cy, cx + r, cy);
    }
  };
  draw_circle(min_btn, false);
  draw_circle(close_btn, true);
}

inline void DrawPillButton(
    Gdiplus::Graphics& g,
    const Gdiplus::FontFamily& fam,
    const HitRect& btn,
    const wchar_t* label,
    bool primary,
    float font_px,
    bool enabled = true) {
  Gdiplus::RectF r = btn.rect;
  if (btn.pressed && enabled) {
    r.Inflate(-0.6f, -0.6f);
  }
  float radius = r.Height * 0.5f;
  Gdiplus::Color fill, text_col, border_col;
  if (!enabled) {
    fill = Gdiplus::Color(255, 22, 22, 22);
    text_col = Gdiplus::Color(255, 92, 92, 92);
    border_col = Gdiplus::Color(255, 32, 32, 32);
  } else if (primary) {
    fill = LerpColor(Gdiplus::Color(255, 255, 255, 255),
                     Gdiplus::Color(255, 226, 226, 226), btn.hover_t);
    if (btn.pressed) fill = Gdiplus::Color(255, 206, 206, 206);
    text_col = Gdiplus::Color(255, 0, 0, 0);
    border_col = fill;
  } else {
    fill = LerpColor(Gdiplus::Color(255, 16, 16, 16),
                     Gdiplus::Color(255, 28, 28, 28), btn.hover_t);
    if (btn.pressed) fill = Gdiplus::Color(255, 36, 36, 36);
    text_col = Gdiplus::Color(255, 228, 228, 228);
    border_col = Gdiplus::Color(255, 40, 40, 40);
  }
  FillRoundRect(g, r, radius, fill);
  if (!primary || !enabled) {
    DrawRoundRect(g, r, radius, border_col, 1.0f);
  }

  Gdiplus::Font font(
      &fam, font_px,
      primary ? Gdiplus::FontStyleBold : Gdiplus::FontStyleRegular,
      Gdiplus::UnitPixel);
  Gdiplus::StringFormat fmt;
  fmt.SetAlignment(Gdiplus::StringAlignmentCenter);
  fmt.SetLineAlignment(Gdiplus::StringAlignmentCenter);
  fmt.SetFormatFlags(Gdiplus::StringFormatFlagsNoWrap);
  Gdiplus::SolidBrush br(text_col);
  g.DrawString(label, -1, &font, r, &fmt, &br);
}

inline void DrawSwitchRow(
    Gdiplus::Graphics& g,
    const Gdiplus::FontFamily& fam,
    const HitRect& row,
    const wchar_t* label,
    bool checked,
    float font_px,
    float track_w,
    float track_h) {
  if (row.hover_t > 0.01f) {
    FillRoundRect(
        g, row.rect, 8.0f,
        Gdiplus::Color(static_cast<BYTE>(row.hover_t * 14.0f), 255, 255, 255));
  }

  float t = row.switch_init ? row.switch_t : (checked ? 1.0f : 0.0f);
  float tx = row.rect.GetRight() - track_w - 6.0f;
  float ty = row.rect.Y + (row.rect.Height - track_h) * 0.5f;
  Gdiplus::RectF track(tx, ty, track_w, track_h);

  Gdiplus::Color track_fill = LerpColor(
      Gdiplus::Color(255, 30, 30, 30),
      Gdiplus::Color(255, 255, 255, 255), t);
  Gdiplus::Color track_border = LerpColor(
      Gdiplus::Color(255, 58, 58, 58),
      Gdiplus::Color(255, 255, 255, 255), t);
  FillRoundRect(g, track, track_h * 0.5f, track_fill);
  if (t < 0.99f) {
    DrawRoundRect(g, track, track_h * 0.5f, track_border, 1.0f);
  }

  float thumb_d = track_h * (0.64f + 0.14f * t);
  float min_x = tx + (track_h - thumb_d) * 0.5f;
  float max_x = tx + track_w - (track_h - thumb_d) * 0.5f - thumb_d;
  float cx = min_x + (max_x - min_x) * t;
  float cy = ty + (track_h - thumb_d) * 0.5f;
  Gdiplus::Color thumb_col = LerpColor(
      Gdiplus::Color(255, 140, 140, 140),
      Gdiplus::Color(255, 0, 0, 0), t);
  FillRoundRect(g, Gdiplus::RectF(cx, cy, thumb_d, thumb_d), thumb_d * 0.5f, thumb_col);

  Gdiplus::Font font(&fam, font_px, Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
  Gdiplus::StringFormat fmt;
  fmt.SetAlignment(Gdiplus::StringAlignmentNear);
  fmt.SetLineAlignment(Gdiplus::StringAlignmentCenter);
  fmt.SetFormatFlags(Gdiplus::StringFormatFlagsNoWrap);
  Gdiplus::SolidBrush text_br(LerpColor(
      Gdiplus::Color(255, 198, 198, 198),
      Gdiplus::Color(255, 244, 244, 244), std::max(t * 0.7f, row.hover_t)));
  Gdiplus::RectF tr(
      row.rect.X + 4.0f, row.rect.Y,
      row.rect.Width - track_w - 18.0f, row.rect.Height);
  g.DrawString(label, -1, &font, tr, &fmt, &text_br);
}

inline void DrawProgressTrack(
    Gdiplus::Graphics& g,
    const Gdiplus::RectF& track,
    float progress) {
  float r = track.Height * 0.5f;
  FillRoundRect(g, track, r, Gdiplus::Color(255, 28, 28, 28));
  float clamped = std::max(0.0f, std::min(1.0f, progress));
  if (clamped > 0.005f) {
    float fw = std::max(track.Height, track.Width * clamped);
    Gdiplus::RectF fill(track.X, track.Y, fw, track.Height);
    FillRoundRect(g, fill, r, Gdiplus::Color(255, 255, 255, 255));
  }
}

}
