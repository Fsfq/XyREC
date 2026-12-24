#include "setup_ui.h"

#include <compressapi.h>

#include <atomic>
#include <mutex>
#include <thread>

using namespace xyrec_setup;

namespace {

#ifndef XYREC_VERSION_W
#define XYREC_VERSION_W L"0.1.6"
#endif

constexpr UINT WM_APP_PROGRESS = WM_APP + 1;
constexpr UINT WM_APP_DONE = WM_APP + 2;
constexpr UINT_PTR kAnimTimerId = 1;

enum HitId {
  kHitNone = 0,
  kHitMin = 1,
  kHitClose = 2,
  kHitBrowse = 3,
  kHitChkDesktop = 4,
  kHitChkStartMenu = 5,
  kHitChkAutostart = 6,
  kHitChkLaunch = 7,
  kHitCancel = 8,
  kHitPrimary = 9,
  kHitOpenDir = 10,
};

enum Page {
  kPageSetup = 0,
  kPageInstalling = 1,
  kPageDone = 2,
};

#pragma pack(push, 1)
struct PayloadFooter {
  uint64_t raw_size;
  uint64_t comp_size;
  char magic[8];
};
#pragma pack(pop)

struct InstallerState {
  HWND hwnd = nullptr;
  UINT dpi = 96;
  Page page = kPageSetup;

  std::wstring install_dir;
  bool chk_desktop = true;
  bool chk_start_menu = true;
  bool chk_autostart = false;
  bool chk_launch = true;

  std::vector<HitRect> hits;
  int captured_hit = kHitNone;
  bool mouse_tracked = false;

  std::atomic<float> target_progress{0.0f};
  float visual_progress = 0.0f;
  std::mutex status_mtx;
  std::wstring status_text = L"Подготовка установки...";
  std::wstring error_text;
  bool install_ok = false;
  bool is_update = false;
  bool silent_update = false;
  std::wstring prev_version;
  uint64_t est_raw_mb = 0;

  std::thread worker;
};

InstallerState* g_state = nullptr;

std::wstring ReadRegSz(HKEY root, const wchar_t* subkey, const wchar_t* value_name) {
  HKEY hkey = nullptr;
  if (RegOpenKeyExW(root, subkey, 0, KEY_READ, &hkey) != ERROR_SUCCESS) return L"";
  wchar_t buf[MAX_PATH * 2]{};
  DWORD size = sizeof(buf);
  DWORD type = 0;
  std::wstring out;
  if (RegQueryValueExW(hkey, value_name, nullptr, &type, reinterpret_cast<BYTE*>(buf), &size) ==
          ERROR_SUCCESS &&
      (type == REG_SZ || type == REG_EXPAND_SZ)) {
    out = buf;
  }
  RegCloseKey(hkey);
  return out;
}

uint64_t GetFreeSpaceMb(const std::wstring& path) {
  std::wstring probe = path;
  while (probe.size() > 3 && GetFileAttributesW(probe.c_str()) == INVALID_FILE_ATTRIBUTES) {
    size_t slash = probe.find_last_of(L"\\/");
    if (slash == std::wstring::npos || slash < 2) break;
    probe = probe.substr(0, slash);
  }
  if (probe.size() == 2 && probe[1] == L':') probe += L"\\";
  ULARGE_INTEGER avail{};
  if (GetDiskFreeSpaceExW(probe.c_str(), &avail, nullptr, nullptr)) {
    return static_cast<uint64_t>(avail.QuadPart / (1024 * 1024));
  }
  return 0;
}

float S(float logical) {
  return logical * (static_cast<float>(g_state ? g_state->dpi : 96) / 96.0f);
}

bool SwitchChecked(int hit_id) {
  if (!g_state) return false;
  switch (hit_id) {
    case kHitChkDesktop: return g_state->chk_desktop;
    case kHitChkStartMenu: return g_state->chk_start_menu;
    case kHitChkAutostart: return g_state->chk_autostart;
    case kHitChkLaunch: return g_state->chk_launch;
    default: return false;
  }
}

bool ReadPayloadFooter(const std::wstring& exe_path, PayloadFooter* footer, uint64_t* file_len) {
  HANDLE h = CreateFileW(exe_path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                         OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (h == INVALID_HANDLE_VALUE) return false;
  LARGE_INTEGER sz{};
  bool ok = false;
  if (GetFileSizeEx(h, &sz) && sz.QuadPart > static_cast<LONGLONG>(sizeof(PayloadFooter))) {
    *file_len = static_cast<uint64_t>(sz.QuadPart);
    LARGE_INTEGER pos{};
    pos.QuadPart = sz.QuadPart - static_cast<LONGLONG>(sizeof(PayloadFooter));
    DWORD read_bytes = 0;
    if (SetFilePointerEx(h, pos, nullptr, FILE_BEGIN) &&
        ReadFile(h, footer, sizeof(PayloadFooter), &read_bytes, nullptr) &&
        read_bytes == sizeof(PayloadFooter) &&
        memcmp(footer->magic, "XYRECPK1", 8) == 0) {
      ok = true;
    }
  }
  CloseHandle(h);
  return ok;
}

void SetStatus(const std::wstring& msg, float progress) {
  if (!g_state) return;
  {
    std::lock_guard<std::mutex> lk(g_state->status_mtx);
    g_state->status_text = msg;
  }
  g_state->target_progress.store(progress, std::memory_order_release);
  PostMessageW(g_state->hwnd, WM_APP_PROGRESS, 0, 0);
}

void SetRegSz(HKEY root, const wchar_t* subkey, const wchar_t* name, const std::wstring& val) {
  HKEY hk = nullptr;
  if (RegCreateKeyExW(root, subkey, 0, nullptr, 0, KEY_WRITE, nullptr, &hk, nullptr) == ERROR_SUCCESS) {
    RegSetValueExW(
        hk, name, 0, REG_SZ,
        reinterpret_cast<const BYTE*>(val.c_str()),
        static_cast<DWORD>((val.size() + 1) * sizeof(wchar_t)));
    RegCloseKey(hk);
  }
}

void SetRegDword(HKEY root, const wchar_t* subkey, const wchar_t* name, DWORD val) {
  HKEY hk = nullptr;
  if (RegCreateKeyExW(root, subkey, 0, nullptr, 0, KEY_WRITE, nullptr, &hk, nullptr) == ERROR_SUCCESS) {
    RegSetValueExW(hk, name, 0, REG_DWORD, reinterpret_cast<const BYTE*>(&val), sizeof(val));
    RegCloseKey(hk);
  }
}

void DeleteRegValue(HKEY root, const wchar_t* subkey, const wchar_t* name) {
  HKEY hk = nullptr;
  if (RegOpenKeyExW(root, subkey, 0, KEY_SET_VALUE, &hk) == ERROR_SUCCESS) {
    RegDeleteValueW(hk, name);
    RegCloseKey(hk);
  }
}

void RunInstallWorker() {
  CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  auto fail = [](const std::wstring& err) {
    if (g_state) {
      std::lock_guard<std::mutex> lk(g_state->status_mtx);
      g_state->error_text = err;
      g_state->install_ok = false;
    }
    if (g_state && g_state->hwnd) PostMessageW(g_state->hwnd, WM_APP_DONE, 0, 0);
    CoUninitialize();
  };

  SetStatus(L"Завершение запущенных процессов XyREC...", 0.06f);
  KillRunningProcess(L"xyrec.exe");

  std::wstring exe = GetExePath();
  PayloadFooter footer{};
  uint64_t file_len = 0;
  if (!ReadPayloadFooter(exe, &footer, &file_len) ||
      file_len <= sizeof(PayloadFooter) ||
      footer.comp_size >= file_len - sizeof(PayloadFooter)) {
    fail(L"Пакет установки повреждён или не содержит файлов.");
    return;
  }

  SetStatus(L"Распаковка архива...", 0.14f);
  std::vector<uint8_t> comp_buf(static_cast<size_t>(footer.comp_size));
  HANDLE h = CreateFileW(exe.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                         OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (h == INVALID_HANDLE_VALUE) {
    fail(L"Не удалось открыть файл установщика.");
    return;
  }
  LARGE_INTEGER start_pos{};
  start_pos.QuadPart = static_cast<LONGLONG>(file_len - sizeof(PayloadFooter) - footer.comp_size);
  bool read_ok = SetFilePointerEx(h, start_pos, nullptr, FILE_BEGIN) != 0;
  size_t off = 0;
  while (read_ok && off < comp_buf.size()) {
    DWORD chunk = static_cast<DWORD>(std::min<size_t>(comp_buf.size() - off, 1u << 24));
    DWORD rb = 0;
    if (!ReadFile(h, comp_buf.data() + off, chunk, &rb, nullptr) || rb == 0) {
      read_ok = false;
      break;
    }
    off += rb;
  }
  CloseHandle(h);
  if (!read_ok) {
    fail(L"Ошибка чтения данных установки.");
    return;
  }

  DECOMPRESSOR_HANDLE decomp = nullptr;
  if (!CreateDecompressor(COMPRESS_ALGORITHM_LZMS, nullptr, &decomp)) {
    fail(L"Системный декодер сжатия недоступен.");
    return;
  }
  const uint64_t kMaxRawBytes = 512ULL * 1024 * 1024;
  if (footer.raw_size == 0 || footer.raw_size > kMaxRawBytes) {
    CloseDecompressor(decomp);
    fail(L"Некорректный размер архива установки.");
    return;
  }
  std::vector<uint8_t> raw_buf;
  try {
    raw_buf.resize(static_cast<size_t>(footer.raw_size));
  } catch (const std::bad_alloc&) {
    CloseDecompressor(decomp);
    fail(L"Недостаточно памяти для распаковки архива.");
    return;
  }
  SIZE_T out_size = 0;
  BOOL dec_ok = Decompress(decomp, comp_buf.data(), comp_buf.size(),
                           raw_buf.data(), raw_buf.size(), &out_size);
  CloseDecompressor(decomp);
  comp_buf.clear();
  comp_buf.shrink_to_fit();
  if (!dec_ok || out_size != raw_buf.size()) {
    fail(L"Ошибка распаковки архива (LZMS).");
    return;
  }

  const std::wstring dest_root = g_state->install_dir;
  if (!CreateDirsRecursive(dest_root)) {
    fail(L"Не удалось создать папку установки.");
    return;
  }

  size_t cursor = 0;
  auto read_u32 = [&](uint32_t& out) -> bool {
    if (cursor + 4 > raw_buf.size()) return false;
    memcpy(&out, raw_buf.data() + cursor, 4);
    cursor += 4;
    return true;
  };
  auto read_u64 = [&](uint64_t& out) -> bool {
    if (cursor + 8 > raw_buf.size()) return false;
    memcpy(&out, raw_buf.data() + cursor, 8);
    cursor += 8;
    return true;
  };

  uint32_t file_count = 0;
  if (!read_u32(file_count) || file_count == 0) {
    fail(L"Архив пуст или повреждён.");
    return;
  }

  for (uint32_t i = 0; i < file_count; ++i) {
    uint32_t path_len = 0;
    if (!read_u32(path_len) || path_len == 0 || path_len > raw_buf.size() - cursor) {
      fail(L"Ошибка структуры архива.");
      return;
    }
    std::string rel_utf8(reinterpret_cast<const char*>(raw_buf.data() + cursor), path_len);
    cursor += path_len;
    uint64_t data_len = 0;
    if (!read_u64(data_len) || data_len > raw_buf.size() - cursor) {
      fail(L"Ошибка чтения файла из архива.");
      return;
    }

    std::wstring rel_w = Utf8ToWide(rel_utf8);
    if (rel_w.empty() || rel_w[0] == L'\\' || rel_w[0] == L'/' ||
        rel_w.find(L'\0') != std::wstring::npos ||
        rel_w.find(L':') != std::wstring::npos || rel_w.find(L"..") != std::wstring::npos) {
      fail(L"Небезопасный путь в архиве.");
      return;
    }
    float frac = 0.18f + 0.68f * (static_cast<float>(i + 1) / static_cast<float>(file_count));
    SetStatus(L"Копирование: " + rel_w, frac);

    std::wstring full_dest = dest_root + L"\\" + rel_w;
    CreateDirsRecursive(GetDirName(full_dest));
    HANDLE fh = CreateFileW(full_dest.c_str(), GENERIC_WRITE, 0, nullptr,
                            CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (fh == INVALID_HANDLE_VALUE) {
      fail(L"Нет доступа для записи файла:\n" + rel_w);
      return;
    }
    size_t written_total = 0;
    bool w_ok = true;
    while (written_total < data_len) {
      DWORD chunk = static_cast<DWORD>(std::min<uint64_t>(data_len - written_total, 1u << 22));
      DWORD wr = 0;
      if (!WriteFile(fh, raw_buf.data() + cursor + written_total, chunk, &wr, nullptr) || wr == 0) {
        w_ok = false;
        break;
      }
      written_total += wr;
    }
    CloseHandle(fh);
    if (!w_ok) {
      fail(L"Ошибка записи файла: " + rel_w);
      return;
    }
    cursor += static_cast<size_t>(data_len);
  }

  SetStatus(L"Создание ярлыков и регистрация...", 0.92f);
  std::wstring app_exe = dest_root + L"\\xyrec.exe";
  std::wstring uninst_exe = dest_root + L"\\uninstall.exe";

  if (g_state->chk_desktop) {
    std::wstring desktop = GetKnownFolder(FOLDERID_Desktop);
    if (!desktop.empty()) {
      CreateShortcutFile(app_exe, desktop + L"\\XyREC.lnk", dest_root, L"XyREC Screen Recorder");
    }
  }
  if (g_state->chk_start_menu) {
    std::wstring programs = GetKnownFolder(FOLDERID_Programs);
    if (!programs.empty()) {
      std::wstring dir = programs + L"\\XyREC";
      CreateShortcutFile(app_exe, dir + L"\\XyREC.lnk", dest_root, L"XyREC Screen Recorder");
      CreateShortcutFile(uninst_exe, dir + L"\\Удалить XyREC.lnk", dest_root, L"Удалить XyREC");
    }
  }

  const wchar_t* kRunKey = L"Software\\Microsoft\\Windows\\CurrentVersion\\Run";
  if (g_state->chk_autostart) {
    SetRegSz(HKEY_CURRENT_USER, kRunKey, L"XyREC", L"\"" + app_exe + L"\"");
  } else {
    DeleteRegValue(HKEY_CURRENT_USER, kRunKey, L"XyREC");
  }

  const wchar_t* kUninstKey =
      L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\XyREC";
  SetRegSz(HKEY_CURRENT_USER, kUninstKey, L"DisplayName", L"XyREC");
  SetRegSz(HKEY_CURRENT_USER, kUninstKey, L"DisplayVersion", XYREC_VERSION_W);
  SetRegSz(HKEY_CURRENT_USER, kUninstKey, L"Publisher", L"XyREC");
  SetRegSz(HKEY_CURRENT_USER, kUninstKey, L"InstallLocation", dest_root);
  SetRegSz(HKEY_CURRENT_USER, kUninstKey, L"DisplayIcon", app_exe + L",0");
  SetRegSz(HKEY_CURRENT_USER, kUninstKey, L"UninstallString", L"\"" + uninst_exe + L"\"");
  SetRegDword(HKEY_CURRENT_USER, kUninstKey, L"NoModify", 1);
  SetRegDword(HKEY_CURRENT_USER, kUninstKey, L"NoRepair", 1);
  SetRegDword(HKEY_CURRENT_USER, kUninstKey, L"EstimatedSize",
              static_cast<DWORD>(footer.raw_size / 1024));

  SetStatus(L"Готово", 1.0f);
  {
    std::lock_guard<std::mutex> lk(g_state->status_mtx);
    g_state->install_ok = true;
  }
  Sleep(140);
  PostMessageW(g_state->hwnd, WM_APP_DONE, 1, 0);
  CoUninitialize();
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
    if (!hr.switch_init) {
      hr.switch_t = SwitchChecked(hr.id) ? 1.0f : 0.0f;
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
  float btn_y = h - S(16) - btn_h;

  if (g_state->page == kPageSetup) {
    float browse_w = S(84);
    g_state->hits.push_back(preserve(
        {kHitBrowse, Gdiplus::RectF(w - pad - browse_w, S(92), browse_w, S(38))}));

    float row_h = S(36);
    float ry0 = S(158);
    float rw = w - pad * 2;
    g_state->hits.push_back(preserve({kHitChkDesktop, Gdiplus::RectF(pad, ry0 + row_h * 0, rw, row_h)}));
    g_state->hits.push_back(preserve({kHitChkStartMenu, Gdiplus::RectF(pad, ry0 + row_h * 1, rw, row_h)}));
    g_state->hits.push_back(preserve({kHitChkAutostart, Gdiplus::RectF(pad, ry0 + row_h * 2, rw, row_h)}));
    g_state->hits.push_back(preserve({kHitChkLaunch, Gdiplus::RectF(pad, ry0 + row_h * 3, rw, row_h)}));

    float pri_w = S(138);
    float sec_w = S(96);
    g_state->hits.push_back(preserve({kHitPrimary, Gdiplus::RectF(w - pad - pri_w, btn_y, pri_w, btn_h)}));
    g_state->hits.push_back(preserve({kHitCancel, Gdiplus::RectF(w - pad - pri_w - S(3) - sec_w, btn_y, sec_w, btn_h)}));
  } else if (g_state->page == kPageDone) {
    float pri_w = S(138);
    g_state->hits.push_back(preserve({kHitPrimary, Gdiplus::RectF(w - pad - pri_w, btn_y, pri_w, btn_h)}));
    if (g_state->install_ok) {
      float open_w = S(140);
      g_state->hits.push_back(preserve({kHitOpenDir, Gdiplus::RectF(w - pad - pri_w - S(3) - open_w, btn_y, open_w, btn_h)}));
      float row_w = w - pad * 2;
      g_state->hits.push_back(preserve({kHitChkLaunch, Gdiplus::RectF(pad, S(214), row_w, S(36))}));
    }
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
    bool primary,
    float rl,
    float rr,
    float font_px) {
  Gdiplus::GraphicsPath gp;
  BuildAsymRoundRect(gp, hr.rect, rl, rr);
  if (primary) {
    int lum = hr.pressed ? 215 : static_cast<int>(255 - 20 * hr.hover_t);
    Gdiplus::SolidBrush bg(Gdiplus::Color(255, lum, lum, lum));
    g.FillPath(&bg, &gp);
    Gdiplus::SolidBrush fg(Gdiplus::Color(255, 0, 0, 0));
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
  std::wstring ver_badge = g_state->is_update && !g_state->prev_version.empty()
                               ? (g_state->prev_version + L" → " + std::wstring(XYREC_VERSION_W))
                               : std::wstring(XYREC_VERSION_W);
  DrawWordmark(g, *fam, pad, S(16), S(19), ver_badge.c_str());

  Gdiplus::Pen div_pen(Gdiplus::Color(255, 22, 22, 22), 1.0f);
  g.DrawLine(&div_pen, 1.0f, S(52), static_cast<float>(cw) - 1.0f, S(52));

  if (const auto* min_btn = FindHit(kHitMin)) {
    if (const auto* cls_btn = FindHit(kHitClose)) {
      DrawWindowControls(g, *min_btn, *cls_btn);
    }
  }

  Gdiplus::StringFormat fmt_left;
  fmt_left.SetAlignment(Gdiplus::StringAlignmentNear);
  fmt_left.SetLineAlignment(Gdiplus::StringAlignmentCenter);
  fmt_left.SetTrimming(Gdiplus::StringTrimmingEllipsisPath);
  fmt_left.SetFormatFlags(Gdiplus::StringFormatFlagsNoWrap);

  Gdiplus::StringFormat fmt_right;
  fmt_right.SetAlignment(Gdiplus::StringAlignmentFar);
  fmt_right.SetLineAlignment(Gdiplus::StringAlignmentCenter);
  fmt_right.SetFormatFlags(Gdiplus::StringFormatFlagsNoWrap);

  Gdiplus::Font lbl_font(fam.get(), S(12), Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
  Gdiplus::Font val_font(fam.get(), S(12.5f), Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
  Gdiplus::Font title_font(fam.get(), S(18), Gdiplus::FontStyleBold, Gdiplus::UnitPixel);
  Gdiplus::SolidBrush white_br(Gdiplus::Color(255, 242, 242, 242));
  Gdiplus::SolidBrush muted_br(Gdiplus::Color(255, 134, 134, 134));

  if (g_state->page == kPageSetup) {
    g.DrawString(L"Папка установки", -1, &lbl_font,
                 Gdiplus::RectF(pad, S(68), cw - pad * 2, S(18)), &fmt_left, &muted_br);

    Gdiplus::RectF path_box(pad, S(92), cw - pad * 2 - S(87), S(38));
    Gdiplus::GraphicsPath path_gp;
    BuildAsymRoundRect(path_gp, path_box, S(12), S(4));
    Gdiplus::SolidBrush path_bg(Gdiplus::Color(255, 14, 14, 14));
    Gdiplus::Pen path_bd(Gdiplus::Color(255, 36, 36, 36), 1.0f);
    g.FillPath(&path_bg, &path_gp);
    g.DrawPath(&path_bd, &path_gp);
    Gdiplus::RectF path_text_r(path_box.X + S(14), path_box.Y, path_box.Width - S(22), path_box.Height);
    g.DrawString(g_state->install_dir.c_str(), -1, &val_font, path_text_r, &fmt_left, &white_br);

    if (const auto* browse_btn = FindHit(kHitBrowse)) {
      Gdiplus::GraphicsPath btn_gp;
      BuildAsymRoundRect(btn_gp, browse_btn->rect, S(4), browse_btn->rect.Height * 0.5f);
      int lum = static_cast<int>(18 + 18 * browse_btn->hover_t);
      if (browse_btn->pressed) lum = 46;
      Gdiplus::SolidBrush btn_bg(Gdiplus::Color(255, lum, lum, lum));
      Gdiplus::Pen btn_bd(Gdiplus::Color(255, 42 + static_cast<int>(20 * browse_btn->hover_t),
                                         42 + static_cast<int>(20 * browse_btn->hover_t),
                                         42 + static_cast<int>(20 * browse_btn->hover_t)),
                          1.0f);
      g.FillPath(&btn_bg, &btn_gp);
      g.DrawPath(&btn_bd, &btn_gp);
      Gdiplus::StringFormat fmt_c;
      fmt_c.SetAlignment(Gdiplus::StringAlignmentCenter);
      fmt_c.SetLineAlignment(Gdiplus::StringAlignmentCenter);
      Gdiplus::Font btn_font(fam.get(), S(12.5f), Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
      g.DrawString(L"Обзор", -1, &btn_font, browse_btn->rect, &fmt_c, &white_br);
    }

    g.DrawLine(&div_pen, pad, S(146), static_cast<float>(cw) - pad, S(146));

    auto draw_sw = [&](int id, const wchar_t* text, bool val) {
      if (const auto* r = FindHit(id)) {
        DrawSwitchRow(g, *fam, *r, text, val, S(13), S(34), S(19));
      }
    };
    draw_sw(kHitChkDesktop, L"Ярлык на рабочем столе", g_state->chk_desktop);
    draw_sw(kHitChkStartMenu, L"Ярлык в меню «Пуск»", g_state->chk_start_menu);
    draw_sw(kHitChkAutostart, L"Запускать вместе с Windows", g_state->chk_autostart);
    draw_sw(kHitChkLaunch, L"Открыть XyREC после установки", g_state->chk_launch);

    float foot_y = static_cast<float>(ch) - S(68);
    g.DrawLine(&div_pen, 1.0f, foot_y, static_cast<float>(cw) - 1.0f, foot_y);

    if (g_state->est_raw_mb > 0) {
      uint64_t free_mb = GetFreeSpaceMb(g_state->install_dir);
      wchar_t sz_str[96]{};
      if (free_mb > 0) {
        swprintf_s(sz_str, L"~%llu МБ  |  Свободно %.1f ГБ",
                   static_cast<unsigned long long>(g_state->est_raw_mb),
                   static_cast<double>(free_mb) / 1024.0);
      } else {
        swprintf_s(sz_str, L"~%llu МБ", static_cast<unsigned long long>(g_state->est_raw_mb));
      }
      g.DrawString(sz_str, -1, &lbl_font,
                   Gdiplus::RectF(pad, foot_y, S(220), S(68)), &fmt_left, &muted_br);
    }

    if (const auto* cancel_btn = FindHit(kHitCancel)) {
      DrawConnectedButton(g, *fam, *cancel_btn, L"Отмена", false, cancel_btn->rect.Height * 0.5f, S(4), S(13));
    }
    if (const auto* inst_btn = FindHit(kHitPrimary)) {
      DrawConnectedButton(g, *fam, *inst_btn, g_state->is_update ? L"Обновить" : L"Установить", true, S(4), inst_btn->rect.Height * 0.5f, S(13));
    }
  } else if (g_state->page == kPageInstalling) {
    g.DrawString(g_state->is_update ? L"Обновление XyREC" : L"Установка XyREC", -1, &title_font,
                 Gdiplus::RectF(pad, S(146), cw - pad * 2, S(28)), &fmt_left, &white_br);

    std::wstring st;
    {
      std::lock_guard<std::mutex> lk(g_state->status_mtx);
      st = g_state->status_text;
    }
    g.DrawString(st.c_str(), -1, &lbl_font,
                 Gdiplus::RectF(pad, S(184), cw - pad * 2 - S(52), S(20)), &fmt_left, &muted_br);

    int pct = static_cast<int>(std::round(g_state->visual_progress * 100.0f));
    wchar_t pct_str[16]{};
    swprintf_s(pct_str, L"%d%%", pct);
    g.DrawString(pct_str, -1, &val_font,
                 Gdiplus::RectF(cw - pad - S(48), S(184), S(48), S(20)), &fmt_right, &white_br);

    Gdiplus::RectF track(pad, S(214), cw - pad * 2, S(6));
    DrawProgressTrack(g, track, g_state->visual_progress);
  } else if (g_state->page == kPageDone) {
    if (g_state->install_ok) {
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

      g.DrawString(g_state->is_update ? L"XyREC обновлён" : L"XyREC установлен", -1, &title_font,
                   Gdiplus::RectF(pad + S(52), S(90), cw - pad * 2 - S(52), S(28)), &fmt_left, &white_br);

      Gdiplus::RectF dir_box(pad, S(148), cw - pad * 2, S(42));
      FillRoundRect(g, dir_box, S(10), Gdiplus::Color(255, 14, 14, 14));
      DrawRoundRect(g, dir_box, S(10), Gdiplus::Color(255, 32, 32, 32), 1.0f);
      g.DrawString(g_state->install_dir.c_str(), -1, &val_font,
                   Gdiplus::RectF(dir_box.X + S(14), dir_box.Y, dir_box.Width - S(28), dir_box.Height),
                   &fmt_left, &muted_br);

      if (const auto* r = FindHit(kHitChkLaunch)) {
        DrawSwitchRow(g, *fam, *r, L"Запустить XyREC после закрытия", g_state->chk_launch, S(13), S(34), S(19));
      }

      float foot_y = static_cast<float>(ch) - S(68);
      g.DrawLine(&div_pen, 1.0f, foot_y, static_cast<float>(cw) - 1.0f, foot_y);
      if (const auto* open_btn = FindHit(kHitOpenDir)) {
        DrawConnectedButton(g, *fam, *open_btn, L"Открыть папку", false, open_btn->rect.Height * 0.5f, S(4), S(13));
      }
      if (const auto* done_btn = FindHit(kHitPrimary)) {
        DrawConnectedButton(g, *fam, *done_btn, L"Готово", true, S(4), done_btn->rect.Height * 0.5f, S(13));
      }
    } else {
      g.DrawString(L"Ошибка установки", -1, &title_font,
                   Gdiplus::RectF(pad, S(94), cw - pad * 2, S(28)), &fmt_left, &white_br);
      std::wstring err;
      {
        std::lock_guard<std::mutex> lk(g_state->status_mtx);
        err = g_state->error_text;
      }
      Gdiplus::StringFormat fmt_wrap;
      fmt_wrap.SetAlignment(Gdiplus::StringAlignmentNear);
      g.DrawString(err.c_str(), -1, &val_font,
                   Gdiplus::RectF(pad, S(132), cw - pad * 2, S(140)), &fmt_wrap, &muted_br);

      float foot_y = static_cast<float>(ch) - S(68);
      g.DrawLine(&div_pen, 1.0f, foot_y, static_cast<float>(cw) - 1.0f, foot_y);
      if (const auto* done_btn = FindHit(kHitPrimary)) {
        DrawPillButton(g, *fam, *done_btn, L"Закрыть", true, S(13));
      }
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
      if (g_state->page != kPageInstalling) {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
      }
      break;
    case kHitBrowse: {
      std::wstring chosen = PickFolderDialog(hwnd, g_state->install_dir);
      if (!chosen.empty()) {
        std::wstring tail = chosen.size() >= 5 ? chosen.substr(chosen.size() - 5) : L"";
        if (_wcsicmp(tail.c_str(), L"XyREC") != 0) {
          chosen += L"\\XyREC";
        }
        g_state->install_dir = chosen;
        InvalidateRect(hwnd, nullptr, FALSE);
      }
      break;
    }
    case kHitChkDesktop:
      g_state->chk_desktop = !g_state->chk_desktop;
      InvalidateRect(hwnd, nullptr, FALSE);
      break;
    case kHitChkStartMenu:
      g_state->chk_start_menu = !g_state->chk_start_menu;
      InvalidateRect(hwnd, nullptr, FALSE);
      break;
    case kHitChkAutostart:
      g_state->chk_autostart = !g_state->chk_autostart;
      InvalidateRect(hwnd, nullptr, FALSE);
      break;
    case kHitChkLaunch:
      g_state->chk_launch = !g_state->chk_launch;
      InvalidateRect(hwnd, nullptr, FALSE);
      break;
    case kHitOpenDir:
      if (!g_state->install_dir.empty()) {
        ShellExecuteW(nullptr, L"open", g_state->install_dir.c_str(), nullptr, nullptr, SW_SHOWNORMAL);
      }
      break;
    case kHitPrimary:
      if (g_state->page == kPageSetup) {
        uint64_t free_mb = GetFreeSpaceMb(g_state->install_dir);
        if (free_mb > 0 && g_state->est_raw_mb > 0 && free_mb < g_state->est_raw_mb + 20) {
          wchar_t warn[196]{};
          swprintf_s(warn, L"Недостаточно места на диске.\nНужно ~%llu МБ, свободно %llu МБ.",
                     static_cast<unsigned long long>(g_state->est_raw_mb + 20),
                     static_cast<unsigned long long>(free_mb));
          MessageBoxW(hwnd, warn, L"XyREC", MB_ICONWARNING);
          break;
        }
        g_state->page = kPageInstalling;
        g_state->visual_progress = 0.02f;
        g_state->target_progress.store(0.05f, std::memory_order_release);
        g_state->worker = std::thread(RunInstallWorker);
        InvalidateRect(hwnd, nullptr, FALSE);
      } else if (g_state->page == kPageDone) {
        if (g_state->install_ok && g_state->chk_launch) {
          std::wstring app_exe = g_state->install_dir + L"\\xyrec.exe";
          ShellExecuteW(nullptr, L"open", app_exe.c_str(), nullptr,
                        g_state->install_dir.c_str(), SW_SHOWNORMAL);
        }
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
      }
      break;
  }
}

LRESULT CALLBACK SetupWndProc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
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

          if (h.id >= kHitChkDesktop && h.id <= kHitChkLaunch) {
            float stgt = SwitchChecked(h.id) ? 1.0f : 0.0f;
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
        if (g_state->page == kPageInstalling) {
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

    case WM_APP_PROGRESS:
      InvalidateRect(hwnd, nullptr, FALSE);
      return 0;

    case WM_CAPTURECHANGED:
      if (g_state) {
        g_state->captured_hit = kHitNone;
        for (auto& h : g_state->hits) h.pressed = false;
        InvalidateRect(hwnd, nullptr, FALSE);
      }
      return 0;

    case WM_APP_DONE:
      if (g_state) {
        if (g_state->worker.joinable()) g_state->worker.join();
        if (g_state->silent_update) {
          if (g_state->install_ok) {
            std::wstring app_exe = g_state->install_dir + L"\\xyrec.exe";
            ShellExecuteW(nullptr, L"open", app_exe.c_str(), nullptr,
                          g_state->install_dir.c_str(), SW_SHOWNORMAL);
            PostQuitMessage(0);
          } else {
            PostQuitMessage(1);
          }
          DestroyWindow(hwnd);
          return 0;
        }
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
      if (g_state && g_state->page == kPageInstalling) return 0;
      DestroyWindow(hwnd);
      return 0;

    case WM_DESTROY:
      KillTimer(hwnd, kAnimTimerId);
      if (g_state && g_state->worker.joinable()) g_state->worker.join();
      PostQuitMessage(0);
      return 0;
  }
  return DefWindowProcW(hwnd, msg, wparam, lparam);
}

}

int WINAPI wWinMain(HINSTANCE hInstance, HINSTANCE, PWSTR lpCmdLine, int) {
  SetProcessDPIAware();
  CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);

  Gdiplus::GdiplusStartupInput gdi_in;
  ULONG_PTR gdi_token = 0;
  Gdiplus::GdiplusStartup(&gdi_token, &gdi_in, nullptr);

  InstallerState state{};
  g_state = &state;

  const wchar_t* kUninstKey = L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\XyREC";
  std::wstring existing_dir = ReadRegSz(HKEY_CURRENT_USER, kUninstKey, L"InstallLocation");
  std::wstring existing_ver = ReadRegSz(HKEY_CURRENT_USER, kUninstKey, L"DisplayVersion");
  if (!existing_dir.empty()) {
    state.install_dir = existing_dir;
    state.is_update = true;
    state.prev_version = existing_ver;
  } else {
    std::wstring local_app = GetKnownFolder(FOLDERID_LocalAppData);
    state.install_dir = local_app.empty() ? L"C:\\XyREC" : (local_app + L"\\Programs\\XyREC");
  }

  if (lpCmdLine) {
    std::wstring cmd(lpCmdLine);
    auto has_flag = [&](const wchar_t* flag) -> bool {
      size_t flen = wcslen(flag);
      size_t pos = 0;
      while ((pos = cmd.find(flag, pos)) != std::wstring::npos) {
        bool left_ok = (pos == 0 || cmd[pos - 1] == L' ' || cmd[pos - 1] == L'\t');
        bool right_ok = (pos + flen == cmd.size() || cmd[pos + flen] == L' ' || cmd[pos + flen] == L'\t');
        if (left_ok && right_ok) return true;
        pos += flen;
      }
      return false;
    };
    if (has_flag(L"--update") || has_flag(L"--silent")) {
      state.silent_update = true;
      state.chk_launch = true;
    }
  }

  PayloadFooter footer{};
  uint64_t flen = 0;
  if (ReadPayloadFooter(GetExePath(), &footer, &flen)) {
    state.est_raw_mb = std::max<uint64_t>(1, footer.raw_size / (1024 * 1024));
  }

  const wchar_t* kCls = L"XYREC_SETUP_WND";
  WNDCLASSEXW wc{};
  wc.cbSize = sizeof(wc);
  wc.lpfnWndProc = SetupWndProc;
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
    FreeLibrary(sh);
  }
  state.dpi = init_dpi;

  int win_w = ScaleDpi(500, init_dpi);
  int win_h = ScaleDpi(396, init_dpi);
  int win_x = mi.rcWork.left + ((mi.rcWork.right - mi.rcWork.left) - win_w) / 2;
  int win_y = mi.rcWork.top + ((mi.rcWork.bottom - mi.rcWork.top) - win_h) / 2;

  HWND hwnd = CreateWindowExW(
      WS_EX_APPWINDOW, kCls, L"XyREC — Установка",
      WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU | WS_CLIPCHILDREN,
      win_x, win_y, win_w, win_h, nullptr, nullptr, hInstance, nullptr);
  if (!hwnd) {
    Gdiplus::GdiplusShutdown(gdi_token);
    CoUninitialize();
    return 1;
  }

  state.hwnd = hwnd;
  state.dpi = GetDpiForHwnd(hwnd);
  ApplyFramelessDarkTheme(hwnd);
  SetTimer(hwnd, kAnimTimerId, 16, nullptr);
  ShowWindow(hwnd, SW_SHOWNORMAL);
  UpdateWindow(hwnd);

  if (state.silent_update) {
    state.page = kPageInstalling;
    state.visual_progress = 0.04f;
    state.target_progress.store(0.06f, std::memory_order_release);
    state.worker = std::thread(RunInstallWorker);
    InvalidateRect(hwnd, nullptr, FALSE);
  }

  MSG msg{};
  while (GetMessageW(&msg, nullptr, 0, 0)) {
    TranslateMessage(&msg);
    DispatchMessageW(&msg);
  }

  Gdiplus::GdiplusShutdown(gdi_token);
  CoUninitialize();
  return static_cast<int>(msg.wParam);
}
