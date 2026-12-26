#ifndef UNICODE
#define UNICODE
#endif
#ifndef _UNICODE
#define _UNICODE
#endif
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0A00
#endif
#ifndef WINVER
#define WINVER 0x0A00
#endif
#define WIN32_LEAN_AND_MEAN

#include <windows.h>
#include <windowsx.h>
#include <dwmapi.h>
#include <objidl.h>
#include <shellapi.h>

#include <atomic>
#include <cstdint>
#include <cstring>
#include <mutex>
#include <string>
#include <vector>

#include "flutter_windows.h"
#include "flutter_texture_registrar.h"
#include "mini_dock_native.h"

#ifndef DWMWA_USE_IMMERSIVE_DARK_MODE
#define DWMWA_USE_IMMERSIVE_DARK_MODE 20
#endif

#ifndef DWMWA_WINDOW_CORNER_PREFERENCE
#define DWMWA_WINDOW_CORNER_PREFERENCE 33
#endif

#ifndef DWMWCP_DONOTROUND
#define DWMWCP_DONOTROUND 1
#endif
#ifndef DWMWCP_ROUND
#define DWMWCP_ROUND 2
#endif

#ifndef PROCESS_POWER_THROTTLING_CURRENT_VERSION
#define PROCESS_POWER_THROTTLING_CURRENT_VERSION 1
#endif
#ifndef PROCESS_POWER_THROTTLING_EXECUTION_SPEED
#define PROCESS_POWER_THROTTLING_EXECUTION_SPEED 0x1
#endif

using PreviewNotifyFn = void (*)(void* user_data);
using FnRecxInit = int32_t (*)();
using FnRecxShutdown = void (*)();
using FnRecxSetHostHwnd = void (*)(int64_t);
using FnRecxSetTextureId = void (*)(int64_t);
using FnRecxSetPreviewCb = void (*)(PreviewNotifyFn, void*);
using FnRecxCopyPreview = int32_t (*)(uint8_t*, size_t, uint32_t*, uint32_t*);
using FnRecxSetWindowVisible = void (*)(int32_t);
using FnRecxGetCloseToTray = int32_t (*)();
using FnRecxSetMiniMode = void (*)(int32_t);
using FnRecxGetMiniMode = int32_t (*)();
using FnRecxStrOut = char* (*)();
using FnRecxFreeString = void (*)(char*);
using FnRecxPauseRec = int32_t (*)(int32_t);

constexpr UINT WM_APP_SET_MINI_MODE = WM_APP + 2;
constexpr UINT WM_APP_FORCE_QUIT = WM_APP + 3;
constexpr UINT WM_APP_TRAY = WM_APP + 10;
constexpr UINT ID_TRAY_SHOW = 1001;
constexpr UINT ID_TRAY_MINI = 1002;
constexpr UINT ID_TRAY_QUIT = 1003;

struct RecxApi {
  HMODULE dll = nullptr;
  FnRecxInit init = nullptr;
  FnRecxShutdown shutdown = nullptr;
  FnRecxSetHostHwnd set_host_hwnd = nullptr;
  FnRecxSetTextureId set_texture_id = nullptr;
  FnRecxSetPreviewCb set_preview_cb = nullptr;
  FnRecxCopyPreview copy_preview = nullptr;
  FnRecxSetWindowVisible set_window_visible = nullptr;
  FnRecxGetCloseToTray get_close_to_tray = nullptr;
  FnRecxSetMiniMode set_mini_mode = nullptr;
  FnRecxGetMiniMode get_mini_mode = nullptr;
  FnRecxStrOut start_recording = nullptr;
  FnRecxStrOut stop_recording = nullptr;
  FnRecxPauseRec pause_recording = nullptr;
  FnRecxStrOut take_screenshot = nullptr;
  FnRecxStrOut get_telemetry_json = nullptr;
  FnRecxFreeString free_string = nullptr;

  bool load(const std::wstring& exe_dir) {
    std::wstring path = exe_dir + L"\\recx_engine.dll";
    dll = LoadLibraryW(path.c_str());
    if (!dll) dll = LoadLibraryW(L"recx_engine.dll");
    if (!dll) return false;
    init = reinterpret_cast<FnRecxInit>(GetProcAddress(dll, "recx_init"));
    shutdown = reinterpret_cast<FnRecxShutdown>(GetProcAddress(dll, "recx_shutdown"));
    set_host_hwnd = reinterpret_cast<FnRecxSetHostHwnd>(GetProcAddress(dll, "recx_set_host_hwnd"));
    set_texture_id = reinterpret_cast<FnRecxSetTextureId>(GetProcAddress(dll, "recx_set_texture_id"));
    set_preview_cb = reinterpret_cast<FnRecxSetPreviewCb>(GetProcAddress(dll, "recx_set_preview_callback"));
    copy_preview = reinterpret_cast<FnRecxCopyPreview>(GetProcAddress(dll, "recx_copy_preview_rgba"));
    set_window_visible = reinterpret_cast<FnRecxSetWindowVisible>(GetProcAddress(dll, "recx_set_window_visible"));
    get_close_to_tray = reinterpret_cast<FnRecxGetCloseToTray>(GetProcAddress(dll, "recx_get_close_to_tray"));
    set_mini_mode = reinterpret_cast<FnRecxSetMiniMode>(GetProcAddress(dll, "recx_set_mini_mode"));
    get_mini_mode = reinterpret_cast<FnRecxGetMiniMode>(GetProcAddress(dll, "recx_get_mini_mode"));
    start_recording = reinterpret_cast<FnRecxStrOut>(GetProcAddress(dll, "recx_start_recording"));
    stop_recording = reinterpret_cast<FnRecxStrOut>(GetProcAddress(dll, "recx_stop_recording"));
    pause_recording = reinterpret_cast<FnRecxPauseRec>(GetProcAddress(dll, "recx_pause_recording"));
    take_screenshot = reinterpret_cast<FnRecxStrOut>(GetProcAddress(dll, "recx_take_screenshot"));
    get_telemetry_json = reinterpret_cast<FnRecxStrOut>(GetProcAddress(dll, "recx_get_telemetry_json"));
    free_string = reinterpret_cast<FnRecxFreeString>(GetProcAddress(dll, "recx_free_string"));
    return init && set_host_hwnd && set_texture_id && set_preview_cb && copy_preview;
  }
};

struct PreviewTextureBridge {
  RecxApi* api = nullptr;
  std::atomic<FlutterDesktopTextureRegistrarRef> registrar{nullptr};
  std::atomic<int64_t> texture_id{-1};
  std::mutex mutex;
  std::atomic<bool> active{true};
  std::atomic<int> in_flight{0};
  std::atomic<int> ref_count{1};
  std::vector<uint8_t> pixel_buf;
  FlutterDesktopPixelBuffer descriptor{};

  void retain() {
    ref_count.fetch_add(1, std::memory_order_relaxed);
  }

  void release() {
    if (ref_count.fetch_sub(1, std::memory_order_acq_rel) == 1) {
      delete this;
    }
  }
};

static void ReleasePreviewPixelBuffer(void* context) {
  auto* bridge = static_cast<PreviewTextureBridge*>(context);
  if (bridge) {
    bridge->in_flight.fetch_sub(1, std::memory_order_release);
    bridge->release();
  }
}

static const FlutterDesktopPixelBuffer* CopyPreviewPixelBuffer(
    size_t /*width*/,
    size_t /*height*/,
    void* user_data) {
  auto* bridge = static_cast<PreviewTextureBridge*>(user_data);
  if (!bridge || !bridge->active.load(std::memory_order_relaxed)) {
    return nullptr;
  }
  std::lock_guard<std::mutex> lock(bridge->mutex);
  if (!bridge->active.load(std::memory_order_relaxed) ||
      !bridge->api || !bridge->api->copy_preview) {
    return nullptr;
  }
  if (bridge->in_flight.load(std::memory_order_acquire) != 0) {
    return nullptr;
  }

  uint32_t w = 0;
  uint32_t h = 0;
  int32_t res = bridge->api->copy_preview(
      bridge->pixel_buf.empty() ? nullptr : bridge->pixel_buf.data(),
      bridge->pixel_buf.size(),
      &w,
      &h);

  if (res < 0) {
    size_t needed = static_cast<size_t>(-res);
    bridge->pixel_buf.resize(needed);
    res = bridge->api->copy_preview(
        bridge->pixel_buf.data(),
        bridge->pixel_buf.size(),
        &w,
        &h);
  }

  if (res != 1 || w == 0 || h == 0 || bridge->pixel_buf.empty()) {
    return nullptr;
  }

  bridge->retain();
  bridge->in_flight.fetch_add(1, std::memory_order_acq_rel);
  bridge->descriptor.buffer = bridge->pixel_buf.data();
  bridge->descriptor.width = w;
  bridge->descriptor.height = h;
  bridge->descriptor.release_callback = ReleasePreviewPixelBuffer;
  bridge->descriptor.release_context = bridge;
  return &bridge->descriptor;
}

static void OnRustPreviewFrameReady(void* user_data) {
  auto* bridge = static_cast<PreviewTextureBridge*>(user_data);
  if (!bridge || !bridge->active.load(std::memory_order_relaxed)) return;
  FlutterDesktopTextureRegistrarRef reg =
      bridge->registrar.load(std::memory_order_acquire);
  int64_t tid = bridge->texture_id.load(std::memory_order_acquire);
  if (reg && tid >= 0) {
    FlutterDesktopTextureRegistrarMarkExternalTextureFrameAvailable(reg, tid);
  }
}

struct AppState {
  HWND hwnd = nullptr;
  HWND flutter_hwnd = nullptr;
  HINSTANCE hinstance = nullptr;
  WNDPROC orig_flutter_wndproc = nullptr;
  FlutterDesktopViewControllerRef controller = nullptr;
  RecxApi rust;
  PreviewTextureBridge* preview = nullptr;
  bool first_frame_shown = false;
  bool window_visible = true;
  bool mini_mode = false;
  bool force_quit = false;
  bool tray_added = false;
  NOTIFYICONDATAW tray_icon{};
  UINT taskbar_created_msg = 0;
};

static AppState* g_app = nullptr;

static void ShrinkPreviewBuffer(AppState* app) {
  if (!app || !app->preview) return;
  std::lock_guard<std::mutex> lock(app->preview->mutex);
  if (app->preview->in_flight.load(std::memory_order_acquire) != 0) return;
  if (app->preview->pixel_buf.capacity() > 0) {
    std::vector<uint8_t>().swap(app->preview->pixel_buf);
  }
  app->preview->descriptor = {};
}

static bool IsRecordingActive() {
  if (!g_app || !g_app->rust.get_telemetry_json || !g_app->rust.free_string) return false;
  char* raw = g_app->rust.get_telemetry_json();
  if (!raw) return false;
  bool rec = (std::strstr(raw, "\"state\":\"recording\"") != nullptr ||
              std::strstr(raw, "\"state\": \"recording\"") != nullptr ||
              std::strstr(raw, "\"state\":\"paused\"") != nullptr ||
              std::strstr(raw, "\"state\": \"paused\"") != nullptr);
  g_app->rust.free_string(raw);
  return rec;
}

static void SetEcoQoS(bool enable_throttling) {
  struct RecxPowerThrottlingState {
    ULONG Version;
    ULONG ControlMask;
    ULONG StateMask;
  };
  using FnSetProcessInfo = BOOL(WINAPI*)(HANDLE, int, LPVOID, DWORD);
  static FnSetProcessInfo fn = []() -> FnSetProcessInfo {
    HMODULE k32 = GetModuleHandleW(L"kernel32.dll");
    return k32 ? reinterpret_cast<FnSetProcessInfo>(
                     GetProcAddress(k32, "SetProcessInformation"))
               : nullptr;
  }();
  if (!fn) return;
  RecxPowerThrottlingState state{};
  state.Version = PROCESS_POWER_THROTTLING_CURRENT_VERSION;
  state.ControlMask = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
  state.StateMask = enable_throttling ? PROCESS_POWER_THROTTLING_EXECUTION_SPEED : 0;
  // 4 = ProcessPowerThrottling
  fn(GetCurrentProcess(), 4, &state, sizeof(state));
}

static void TrimWorkingSet() {
  if (IsRecordingActive()) return;
  SetProcessWorkingSetSize(
      GetCurrentProcess(), static_cast<SIZE_T>(-1), static_cast<SIZE_T>(-1));
}

static std::wstring GetExeDir() {
  std::wstring full(MAX_PATH, L'\0');
  for (;;) {
    DWORD len = GetModuleFileNameW(nullptr, &full[0], static_cast<DWORD>(full.size()));
    if (len == 0) return L".";
    if (len < full.size() - 1) {
      full.resize(len);
      break;
    }
    full.resize(full.size() * 2);
  }
  size_t pos = full.find_last_of(L"\\/");
  return (pos == std::wstring::npos) ? L"." : full.substr(0, pos);
}

static int ScaleDpi(int px, UINT dpi) {
  return MulDiv(px, static_cast<int>(dpi), 96);
}

static LRESULT HitTestBorder(HWND top_hwnd, POINT screen_pt) {
  if (IsZoomed(top_hwnd) || (g_app && g_app->mini_mode)) {
    return HTCLIENT;
  }
  RECT rc{};
  GetWindowRect(top_hwnd, &rc);
  UINT dpi = FlutterDesktopGetDpiForHWND(top_hwnd);
  int border = ScaleDpi(6, dpi);

  bool left = screen_pt.x >= rc.left && screen_pt.x < rc.left + border;
  bool right = screen_pt.x <= rc.right && screen_pt.x > rc.right - border;
  bool top = screen_pt.y >= rc.top && screen_pt.y < rc.top + border;
  bool bottom = screen_pt.y <= rc.bottom && screen_pt.y > rc.bottom - border;

  if (top && left) return HTTOPLEFT;
  if (top && right) return HTTOPRIGHT;
  if (bottom && left) return HTBOTTOMLEFT;
  if (bottom && right) return HTBOTTOMRIGHT;
  if (left) return HTLEFT;
  if (right) return HTRIGHT;
  if (top) return HTTOP;
  if (bottom) return HTBOTTOM;
  return HTCLIENT;
}

static LRESULT CALLBACK FlutterChildWndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
  if (msg == WM_NCHITTEST && g_app && g_app->hwnd) {
    POINT pt{GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
    if (HitTestBorder(g_app->hwnd, pt) != HTCLIENT) {
      return HTTRANSPARENT;
    }
  }
  if (g_app && g_app->orig_flutter_wndproc) {
    return CallWindowProcW(g_app->orig_flutter_wndproc, hwnd, msg, wp, lp);
  }
  return DefWindowProcW(hwnd, msg, wp, lp);
}

static void OnNextFrameCallback(void* user_data) {
  auto* app = static_cast<AppState*>(user_data);
  if (app && !app->first_frame_shown && app->hwnd) {
    app->first_frame_shown = true;
    ShowWindow(app->hwnd, SW_SHOW);
    UpdateWindow(app->hwnd);
  }
}

static void EnsureTrayIcon(HWND hwnd, HINSTANCE hInstance) {
  if (!g_app || g_app->tray_added) return;
  NOTIFYICONDATAW nid{};
  nid.cbSize = sizeof(nid);
  nid.hWnd = hwnd;
  nid.uID = 1;
  nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
  nid.uCallbackMessage = WM_APP_TRAY;
  nid.hIcon = static_cast<HICON>(LoadImageW(
      hInstance, MAKEINTRESOURCEW(1), IMAGE_ICON,
      GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR));
  wcsncpy_s(nid.szTip, L"XyREC", _TRUNCATE);
  if (Shell_NotifyIconW(NIM_ADD, &nid)) {
    g_app->tray_icon = nid;
    g_app->tray_added = true;
  } else if (nid.hIcon) {
    DestroyIcon(nid.hIcon);
  }
}

static void RefreshTrayIconForDpi(HWND hwnd, UINT dpi) {
  if (!g_app || !g_app->tray_added || dpi == 0) return;
  int cx = GetSystemMetricsForDpi(SM_CXSMICON, dpi);
  int cy = GetSystemMetricsForDpi(SM_CYSMICON, dpi);
  HICON new_icon = static_cast<HICON>(LoadImageW(
      g_app->hinstance, MAKEINTRESOURCEW(1), IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR));
  if (!new_icon) return;
  NOTIFYICONDATAW nid = g_app->tray_icon;
  nid.hWnd = hwnd;
  nid.uFlags = NIF_ICON;
  nid.hIcon = new_icon;
  if (Shell_NotifyIconW(NIM_MODIFY, &nid)) {
    if (g_app->tray_icon.hIcon) DestroyIcon(g_app->tray_icon.hIcon);
    g_app->tray_icon.hIcon = new_icon;
  } else {
    DestroyIcon(new_icon);
  }
}

static void RemoveTrayIcon() {
  if (g_app && g_app->tray_added) {
    Shell_NotifyIconW(NIM_DELETE, &g_app->tray_icon);
    g_app->tray_added = false;
  }
  if (g_app && g_app->tray_icon.hIcon) {
    DestroyIcon(g_app->tray_icon.hIcon);
    g_app->tray_icon.hIcon = nullptr;
  }
}

static void SyncWindowVisible(bool visible) {
  if (!g_app || g_app->window_visible == visible) return;
  g_app->window_visible = visible;
  if (g_app->preview) {
    g_app->preview->active.store(visible && !g_app->mini_mode, std::memory_order_relaxed);
  }
  if (g_app->rust.set_window_visible) {
    g_app->rust.set_window_visible(visible ? 1 : 0);
  }
}

static void RestoreAndShowWindow(HWND hwnd) {
  if (IsIconic(hwnd)) {
    ShowWindow(hwnd, SW_RESTORE);
  } else {
    ShowWindow(hwnd, SW_SHOW);
  }
  SetForegroundWindow(hwnd);
  SyncWindowVisible(true);
}

static void OnNativeMiniDockExpand(HWND main_hwnd);

static void SetMiniMode(HWND hwnd, bool enable) {
  if (!g_app) return;
  if (g_app->mini_mode == enable) {
    if (enable) {
      xyrec_minidock::NativeMiniDockApi dock_api{
          g_app->rust.start_recording,
          g_app->rust.stop_recording,
          g_app->rust.pause_recording,
          g_app->rust.take_screenshot,
          g_app->rust.get_telemetry_json,
          g_app->rust.free_string,
      };
      xyrec_minidock::ShowNativeMiniDock(g_app->hinstance, hwnd, dock_api, OnNativeMiniDockExpand);
    } else {
      RestoreAndShowWindow(hwnd);
    }
    return;
  }

  if (enable) {
    g_app->mini_mode = true;
    if (g_app->preview) {
      g_app->preview->active.store(false, std::memory_order_relaxed);
    }
    if (g_app->rust.set_mini_mode) g_app->rust.set_mini_mode(1);

    ShowWindow(hwnd, SW_HIDE);
    SyncWindowVisible(false);
    ShrinkPreviewBuffer(g_app);
    TrimWorkingSet();

    xyrec_minidock::NativeMiniDockApi dock_api{
        g_app->rust.start_recording,
        g_app->rust.stop_recording,
        g_app->rust.pause_recording,
        g_app->rust.take_screenshot,
        g_app->rust.get_telemetry_json,
        g_app->rust.free_string,
    };
    xyrec_minidock::ShowNativeMiniDock(g_app->hinstance, hwnd, dock_api, OnNativeMiniDockExpand);
  } else {
    g_app->mini_mode = false;
    if (g_app->rust.set_mini_mode) g_app->rust.set_mini_mode(0);
    xyrec_minidock::HideNativeMiniDock();

    RestoreAndShowWindow(hwnd);
    if (g_app->preview) {
      g_app->preview->active.store(g_app->window_visible, std::memory_order_relaxed);
    }
    if (g_app->rust.set_host_hwnd) {
      g_app->rust.set_host_hwnd(reinterpret_cast<int64_t>(hwnd));
    }
  }
}

static void OnNativeMiniDockExpand(HWND main_hwnd) {
  SetMiniMode(main_hwnd, false);
}

static void ShowTrayMenu(HWND hwnd) {
  HMENU menu = CreatePopupMenu();
  if (!menu) return;
  AppendMenuW(menu, MF_STRING, ID_TRAY_SHOW, L"Открыть XyREC");
  AppendMenuW(
      menu,
      MF_STRING | (g_app && g_app->mini_mode ? MF_CHECKED : 0),
      ID_TRAY_MINI,
      L"Мини-панель");
  AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
  AppendMenuW(menu, MF_STRING, ID_TRAY_QUIT, L"Выход");

  POINT pt{};
  GetCursorPos(&pt);
  SetForegroundWindow(hwnd);
  UINT cmd = TrackPopupMenu(
      menu, TPM_RETURNCMD | TPM_RIGHTALIGN | TPM_BOTTOMALIGN,
      pt.x, pt.y, 0, hwnd, nullptr);
  PostMessageW(hwnd, WM_NULL, 0, 0);
  DestroyMenu(menu);

  if (cmd == ID_TRAY_SHOW) {
    if (g_app && g_app->mini_mode) SetMiniMode(hwnd, false);
    else RestoreAndShowWindow(hwnd);
  } else if (cmd == ID_TRAY_MINI) {
    SetMiniMode(hwnd, !(g_app && g_app->mini_mode));
  } else if (cmd == ID_TRAY_QUIT) {
    if (g_app) g_app->force_quit = true;
    ShowWindow(hwnd, SW_HIDE);
    RemoveTrayIcon();
    DestroyWindow(hwnd);
  }
}

static LRESULT CALLBACK MainWndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
  if (msg == WM_DPICHANGED) {
    RefreshTrayIconForDpi(hwnd, HIWORD(wp));
    auto* suggested = reinterpret_cast<const RECT*>(lp);
    if (suggested) {
      SetWindowPos(
          hwnd,
          nullptr,
          suggested->left,
          suggested->top,
          suggested->right - suggested->left,
          suggested->bottom - suggested->top,
          SWP_NOZORDER | SWP_NOACTIVATE);
    }
  }

  if (g_app && g_app->controller) {
    LRESULT flutter_result = 0;
    if (FlutterDesktopViewControllerHandleTopLevelWindowProc(
            g_app->controller, hwnd, msg, wp, lp, &flutter_result)) {
      return flutter_result;
    }
  }

  switch (msg) {
    case WM_NCCALCSIZE: {
      if (wp == TRUE) {
        if (IsZoomed(hwnd)) {
          auto* params = reinterpret_cast<NCCALCSIZE_PARAMS*>(lp);
          HMONITOR mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
          MONITORINFO mi{};
          mi.cbSize = sizeof(mi);
          if (GetMonitorInfoW(mon, &mi)) {
            params->rgrc[0] = mi.rcWork;
          }
        }
        return 0;
      }
      break;
    }

    case WM_NCHITTEST: {
      POINT pt{GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
      LRESULT hit = HitTestBorder(hwnd, pt);
      if (hit != HTCLIENT) return hit;
      return HTCLIENT;
    }

    case WM_GETMINMAXINFO: {
      auto* mmi = reinterpret_cast<MINMAXINFO*>(lp);
      UINT dpi = FlutterDesktopGetDpiForHWND(hwnd);
      if (g_app && g_app->mini_mode) {
        mmi->ptMinTrackSize.x = ScaleDpi(60, dpi);
        mmi->ptMinTrackSize.y = ScaleDpi(260, dpi);
      } else {
        mmi->ptMinTrackSize.x = ScaleDpi(960, dpi);
        mmi->ptMinTrackSize.y = ScaleDpi(620, dpi);
      }
      return 0;
    }

    case WM_APP_SET_MINI_MODE: {
      SetMiniMode(hwnd, wp != 0);
      return 0;
    }

    case WM_APP_FORCE_QUIT: {
      if (g_app) g_app->force_quit = true;
      ShowWindow(hwnd, SW_HIDE);
      RemoveTrayIcon();
      DestroyWindow(hwnd);
      return 0;
    }

    case WM_APP_TRAY: {
      if (lp == WM_LBUTTONUP || lp == WM_LBUTTONDBLCLK) {
        if (g_app && g_app->mini_mode) {
          SetMiniMode(hwnd, false);
        } else {
          RestoreAndShowWindow(hwnd);
        }
      } else if (lp == WM_RBUTTONUP || lp == WM_CONTEXTMENU) {
        ShowTrayMenu(hwnd);
      }
      return 0;
    }

    case WM_CLOSE: {
      bool to_tray = g_app && !g_app->force_quit &&
          g_app->rust.get_close_to_tray && g_app->rust.get_close_to_tray() != 0;
      if (to_tray) {
        ShowWindow(hwnd, SW_HIDE);
        SyncWindowVisible(false);
        ShrinkPreviewBuffer(g_app);
        TrimWorkingSet();
        return 0;
      }
      ShowWindow(hwnd, SW_HIDE);
      RemoveTrayIcon();
      DestroyWindow(hwnd);
      return 0;
    }

    case WM_SIZE: {
      bool minimized = (wp == SIZE_MINIMIZED);
      if (g_app && !g_app->mini_mode && IsWindowVisible(hwnd)) {
        SyncWindowVisible(!minimized);
      }
      if (minimized) {
        ShrinkPreviewBuffer(g_app);
        TrimWorkingSet();
        SetEcoQoS(!IsRecordingActive());
      } else {
        SetEcoQoS(false);
      }
      if (g_app && g_app->flutter_hwnd) {
        RECT rc{};
        GetClientRect(hwnd, &rc);
        SetWindowPos(
            g_app->flutter_hwnd,
            nullptr,
            0,
            0,
            rc.right - rc.left,
            rc.bottom - rc.top,
            SWP_NOZORDER | SWP_NOACTIVATE);
      }
      return 0;
    }

    case WM_DPICHANGED: {
      return 0;
    }

    case WM_ACTIVATE: {
      if (g_app && g_app->flutter_hwnd && LOWORD(wp) != WA_INACTIVE) {
        SetFocus(g_app->flutter_hwnd);
      }
      break;
    }

    case WM_ACTIVATEAPP: {
      if (wp == FALSE) {
        bool rec = IsRecordingActive();
        SetEcoQoS(!rec);
      } else {
        SetEcoQoS(false);
      }
      break;
    }

    case WM_FONTCHANGE: {
      if (g_app && g_app->controller) {
        FlutterDesktopEngineReloadSystemFonts(
            FlutterDesktopViewControllerGetEngine(g_app->controller));
      }
      break;
    }

    case WM_DESTROY: {
      xyrec_minidock::DestroyNativeMiniDock();
      RemoveTrayIcon();
      if (g_app) {
        PreviewTextureBridge* preview = g_app->preview;
        g_app->preview = nullptr;
        if (preview) {
          preview->active.store(false, std::memory_order_release);
          {
            std::lock_guard<std::mutex> lk(preview->mutex);
            preview->api = nullptr;
          }
        }
        if (g_app->rust.set_preview_cb) {
          g_app->rust.set_preview_cb(nullptr, nullptr);
        }
        if (preview) {
          FlutterDesktopTextureRegistrarRef reg =
              preview->registrar.exchange(nullptr, std::memory_order_acq_rel);
          int64_t tid =
              preview->texture_id.exchange(-1, std::memory_order_acq_rel);
          if (reg && tid >= 0) {
            FlutterDesktopTextureRegistrarUnregisterExternalTexture(
                reg, tid, nullptr, nullptr);
          }
        }
        if (g_app->rust.shutdown) {
          g_app->rust.shutdown();
        }
        if (preview) {
          for (int wait_i = 0;
               wait_i < 25 && preview->in_flight.load(std::memory_order_acquire) != 0;
               ++wait_i) {
            Sleep(10);
          }
          {
            std::lock_guard<std::mutex> lk(preview->mutex);
            if (preview->in_flight.load(std::memory_order_acquire) == 0 &&
                preview->pixel_buf.capacity() > 0) {
              std::vector<uint8_t>().swap(preview->pixel_buf);
            }
            preview->descriptor = {};
          }
          preview->release();
        }
        if (g_app->controller) {
          FlutterDesktopViewControllerDestroy(g_app->controller);
          g_app->controller = nullptr;
        }
        if (g_app->rust.dll) {
          FreeLibrary(g_app->rust.dll);
          g_app->rust.dll = nullptr;
        }
        g_app = nullptr;
      }
      PostQuitMessage(0);
      return 0;
    }
  }

  if (g_app && g_app->taskbar_created_msg != 0 && msg == g_app->taskbar_created_msg) {
    if (g_app->tray_icon.hIcon) {
      DestroyIcon(g_app->tray_icon.hIcon);
      g_app->tray_icon.hIcon = nullptr;
    }
    g_app->tray_added = false;
    EnsureTrayIcon(hwnd, g_app->hinstance);
    return 0;
  }

  return DefWindowProcW(hwnd, msg, wp, lp);
}

int WINAPI wWinMain(HINSTANCE hInstance, HINSTANCE, PWSTR, int) {
  const wchar_t* kClassName = L"XYREC_FLUTTER_HOST_CLASS";
  HANDLE instance_mutex = CreateMutexW(nullptr, TRUE, L"Local\\XyREC_SingleInstance_Mutex");
  if (instance_mutex && GetLastError() == ERROR_ALREADY_EXISTS) {
    HWND existing = FindWindowW(kClassName, nullptr);
    if (existing) {
      PostMessageW(existing, WM_APP_SET_MINI_MODE, 0, 0);
      SetForegroundWindow(existing);
    }
    CloseHandle(instance_mutex);
    return 0;
  }

  SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
  CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);

  AppState app{};
  app.hinstance = hInstance;
  app.taskbar_created_msg = RegisterWindowMessageW(L"TaskbarCreated");
  g_app = &app;

  auto cleanup_exit = [&](int code) {
    RemoveTrayIcon();
    if (app.rust.shutdown) app.rust.shutdown();
    if (app.rust.dll) FreeLibrary(app.rust.dll);
    CoUninitialize();
    if (instance_mutex) CloseHandle(instance_mutex);
    return code;
  };

  std::wstring exe_dir = GetExeDir();
  if (!app.rust.load(exe_dir)) {
    MessageBoxW(nullptr, L"Не удалось загрузить recx_engine.dll", L"XyREC", MB_ICONERROR);
    return cleanup_exit(1);
  }
  app.rust.init();
  WNDCLASSEXW wc{};
  wc.cbSize = sizeof(wc);
  wc.style = 0;
  wc.lpfnWndProc = MainWndProc;
  wc.hInstance = hInstance;
  wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
  wc.hIcon = static_cast<HICON>(LoadImageW(
      hInstance, MAKEINTRESOURCEW(1), IMAGE_ICON,
      GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON), LR_DEFAULTCOLOR | LR_SHARED));
  wc.hIconSm = static_cast<HICON>(LoadImageW(
      hInstance, MAKEINTRESOURCEW(1), IMAGE_ICON,
      GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR | LR_SHARED));
  wc.hbrBackground = nullptr;
  wc.lpszClassName = kClassName;
  RegisterClassExW(&wc);

  POINT zero_pt{0, 0};
  HMONITOR mon = MonitorFromPoint(zero_pt, MONITOR_DEFAULTTOPRIMARY);
  UINT dpi = FlutterDesktopGetDpiForMonitor(mon);
  int win_w = ScaleDpi(1180, dpi);
  int win_h = ScaleDpi(740, dpi);
  MONITORINFO mi{};
  mi.cbSize = sizeof(mi);
  GetMonitorInfoW(mon, &mi);
  int win_x = mi.rcWork.left + ((mi.rcWork.right - mi.rcWork.left) - win_w) / 2;
  int win_y = mi.rcWork.top + ((mi.rcWork.bottom - mi.rcWork.top) - win_h) / 2;

  DWORD style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
  HWND hwnd = CreateWindowExW(
      WS_EX_APPWINDOW,
      kClassName,
      L"XyREC",
      style,
      win_x,
      win_y,
      win_w,
      win_h,
      nullptr,
      nullptr,
      hInstance,
      nullptr);

  if (!hwnd) {
    MessageBoxW(nullptr, L"Не удалось создать окно XyREC", L"XyREC", MB_ICONERROR);
    return cleanup_exit(1);
  }
  app.hwnd = hwnd;

  BOOL dark = TRUE;
  DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark, sizeof(dark));
  DWORD corner_pref = DWMWCP_ROUND;
  DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner_pref, sizeof(corner_pref));
  MARGINS margins{0, 0, 0, 1};
  DwmExtendFrameIntoClientArea(hwnd, &margins);

  // Скрыть рамку
  SetWindowPos(
      hwnd,
      nullptr,
      0,
      0,
      0,
      0,
      SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);

  app.rust.set_host_hwnd(reinterpret_cast<int64_t>(hwnd));
  EnsureTrayIcon(hwnd, hInstance);

  std::wstring assets_path = exe_dir + L"\\data\\flutter_assets";
  std::wstring icu_path = exe_dir + L"\\data\\icudtl.dat";
  std::wstring aot_path = exe_dir + L"\\data\\app.so";

  FlutterDesktopEngineProperties props{};
  props.assets_path = assets_path.c_str();
  props.icu_data_path = icu_path.c_str();
  props.aot_library_path = aot_path.c_str();
  props.dart_entrypoint = nullptr;
  props.dart_entrypoint_argc = 0;
  props.dart_entrypoint_argv = nullptr;
  props.gpu_preference = NoPreference;
  props.ui_thread_policy = Default;

  FlutterDesktopEngineRef engine = FlutterDesktopEngineCreate(&props);
  if (!engine) {
    MessageBoxW(nullptr, L"Не удалось создать Flutter Engine", L"XyREC", MB_ICONERROR);
    return cleanup_exit(1);
  }

  RECT rc{};
  GetClientRect(hwnd, &rc);
  app.controller = FlutterDesktopViewControllerCreate(
      rc.right - rc.left, rc.bottom - rc.top, engine);
  if (!app.controller) {
    MessageBoxW(nullptr, L"Не удалось запустить Flutter View", L"XyREC", MB_ICONERROR);
    return cleanup_exit(1);
  }

  // После запуска
  FlutterDesktopEngineRef running_engine =
      FlutterDesktopViewControllerGetEngine(app.controller);
  FlutterDesktopTextureRegistrarRef tex_reg =
      FlutterDesktopEngineGetTextureRegistrar(running_engine);
  if (tex_reg) {
    auto* bridge = new PreviewTextureBridge();
    bridge->api = &app.rust;
    bridge->registrar.store(tex_reg, std::memory_order_release);
    app.preview = bridge;

    FlutterDesktopTextureInfo tex_info{};
    tex_info.type = kFlutterDesktopPixelBufferTexture;
    tex_info.pixel_buffer_config.callback = CopyPreviewPixelBuffer;
    tex_info.pixel_buffer_config.user_data = bridge;

    int64_t tid =
        FlutterDesktopTextureRegistrarRegisterExternalTexture(tex_reg, &tex_info);
    if (tid >= 0) {
      bridge->texture_id.store(tid, std::memory_order_release);
      app.rust.set_texture_id(tid);
      app.rust.set_preview_cb(OnRustPreviewFrameReady, bridge);
      FlutterDesktopTextureRegistrarMarkExternalTextureFrameAvailable(
          tex_reg, tid);
    } else {
      app.preview = nullptr;
      bridge->release();
    }
  }

  FlutterDesktopViewRef view = FlutterDesktopViewControllerGetView(app.controller);
  app.flutter_hwnd = FlutterDesktopViewGetHWND(view);
  SetParent(app.flutter_hwnd, hwnd);
  MoveWindow(app.flutter_hwnd, 0, 0, rc.right - rc.left, rc.bottom - rc.top, TRUE);

  app.orig_flutter_wndproc = reinterpret_cast<WNDPROC>(SetWindowLongPtrW(
      app.flutter_hwnd, GWLP_WNDPROC, reinterpret_cast<LONG_PTR>(FlutterChildWndProc)));

  FlutterDesktopEngineSetNextFrameCallback(
      FlutterDesktopViewControllerGetEngine(app.controller),
      OnNextFrameCallback,
      &app);

  MSG msg{};
  while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
    TranslateMessage(&msg);
    DispatchMessageW(&msg);
  }

  CoUninitialize();
  if (instance_mutex) CloseHandle(instance_mutex);
  return static_cast<int>(msg.wParam);
}
