#pragma once

#include <windows.h>
#include <windowsx.h>
#include <objidl.h>
#include <gdiplus.h>

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>

#ifndef WDA_EXCLUDEFROMCAPTURE
#define WDA_EXCLUDEFROMCAPTURE 0x00000011
#endif

namespace xyrec_minidock {

using FnFreeString = void (*)(char*);
using FnStrOut = char* (*)();
using FnPauseRec = int32_t (*)(int32_t);

struct NativeMiniDockApi {
  FnStrOut start_recording = nullptr;
  FnStrOut stop_recording = nullptr;
  FnPauseRec pause_recording = nullptr;
  FnStrOut take_screenshot = nullptr;
  FnStrOut get_telemetry_json = nullptr;
  FnFreeString free_string = nullptr;
};

using FnOnExpandCallback = void (*)(HWND main_hwnd);

namespace detail {

constexpr UINT_PTR kTimerAnim = 101;
constexpr UINT_PTR kTimerPoll = 102;
constexpr UINT_PTR kTimerLeave = 103;
constexpr UINT kLeaveGraceMs = 400;

enum ButtonId {
  kBtnNone = 0,
  kBtnRecord = 1,
  kBtnPause = 2,
  kBtnShot = 3,
  kBtnExpand = 4,
};

struct DockBtn {
  int id = kBtnNone;
  Gdiplus::RectF rect{};
  bool hovered = false;
  float hover_t = 0.0f;
};

struct MiniDockState {
  HWND hwnd = nullptr;
  HWND main_hwnd = nullptr;
  HINSTANCE hinstance = nullptr;
  NativeMiniDockApi api{};
  FnOnExpandCallback on_expand = nullptr;
  bool visible = false;

  UINT dpi = 96;
  bool hovered = false;
  bool mouse_tracked = false;
  float expand_t = 0.0f;
  bool dragging = false;
  bool drag_moved = false;
  int drag_start_screen_y = 0;
  int drag_start_win_y = 0;
  int anchor_center_y = -1;

  bool is_recording = false;
  bool is_paused = false;
  uint64_t elapsed_ms = 0;

  DockBtn btns[4]{};
  int pressed_btn = kBtnNone;

  HBITMAP dib_bmp = nullptr;
  void* dib_bits = nullptr;
  int dib_w = 0;
  int dib_h = 0;
};

inline MiniDockState* g_dock = nullptr;

inline float S(float logical) {
  UINT d = g_dock ? g_dock->dpi : 96;
  return logical * (static_cast<float>(d) / 96.0f);
}

inline void AddCapsulePath(Gdiplus::GraphicsPath& path, const Gdiplus::RectF& r, float r_left, float r_right) {
  float dl = std::min(r_left * 2.0f, std::min(r.Width, r.Height));
  float dr = std::min(r_right * 2.0f, std::min(r.Width, r.Height));
  if (dl <= 0.5f && dr <= 0.5f) {
    path.AddRectangle(r);
    return;
  }
  if (dl > 0.5f) {
    path.AddArc(r.X, r.Y, dl, dl, 180.0f, 90.0f);
  } else {
    path.AddLine(r.X, r.Y, r.X, r.Y);
  }
  if (dr > 0.5f) {
    path.AddArc(r.GetRight() - dr, r.Y, dr, dr, 270.0f, 90.0f);
    path.AddArc(r.GetRight() - dr, r.GetBottom() - dr, dr, dr, 0.0f, 90.0f);
  } else {
    path.AddLine(r.GetRight(), r.Y, r.GetRight(), r.GetBottom());
  }
  if (dl > 0.5f) {
    path.AddArc(r.X, r.GetBottom() - dl, dl, dl, 90.0f, 90.0f);
  } else {
    path.AddLine(r.X, r.GetBottom(), r.X, r.GetBottom());
  }
  path.CloseFigure();
}

inline void FillRoundRect(Gdiplus::Graphics& g, const Gdiplus::RectF& r, float rad, Gdiplus::Color c) {
  Gdiplus::GraphicsPath p;
  AddCapsulePath(p, r, rad, rad);
  Gdiplus::SolidBrush br(c);
  g.FillPath(&br, &p);
}

inline void DrawRoundRect(Gdiplus::Graphics& g, const Gdiplus::RectF& r, float rad, Gdiplus::Color c, float w) {
  Gdiplus::GraphicsPath p;
  AddCapsulePath(p, r, rad, rad);
  Gdiplus::Pen pen(c, w);
  g.DrawPath(&pen, &p);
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

inline float SmoothStep(float t) {
  t = std::max(0.0f, std::min(1.0f, t));
  return t * t * (3.0f - 2.0f * t);
}

inline void PollTelemetry() {
  if (!g_dock || !g_dock->api.get_telemetry_json) return;
  char* raw = g_dock->api.get_telemetry_json();
  if (!raw) return;
  std::string json(raw);
  if (g_dock->api.free_string) g_dock->api.free_string(raw);

  bool prev_rec = g_dock->is_recording;
  bool prev_pause = g_dock->is_paused;
  uint64_t prev_sec = g_dock->elapsed_ms / 1000;

  g_dock->is_recording = (json.find("\"state\":\"recording\"") != std::string::npos ||
                          json.find("\"state\": \"recording\"") != std::string::npos);
  g_dock->is_paused = (json.find("\"state\":\"paused\"") != std::string::npos ||
                       json.find("\"state\": \"paused\"") != std::string::npos);

  size_t pos = json.find("\"elapsed_ms\":");
  if (pos != std::string::npos) {
    pos += 13;
    while (pos < json.size() && json[pos] == ' ') pos++;
    g_dock->elapsed_ms = std::strtoull(json.c_str() + pos, nullptr, 10);
  } else {
    g_dock->elapsed_ms = 0;
  }

  if (prev_rec != g_dock->is_recording || prev_pause != g_dock->is_paused ||
      prev_sec != (g_dock->elapsed_ms / 1000)) {
    InvalidateRect(g_dock->hwnd, nullptr, FALSE);
  }
}

inline void EnsureDib(int w, int h) {
  if (!g_dock) return;
  if (g_dock->dib_bmp && g_dock->dib_w == w && g_dock->dib_h == h) return;
  if (g_dock->dib_bmp) {
    DeleteObject(g_dock->dib_bmp);
    g_dock->dib_bmp = nullptr;
    g_dock->dib_bits = nullptr;
  }
  BITMAPINFO bmi{};
  bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
  bmi.bmiHeader.biWidth = w;
  bmi.bmiHeader.biHeight = -h;
  bmi.bmiHeader.biPlanes = 1;
  bmi.bmiHeader.biBitCount = 32;
  bmi.bmiHeader.biCompression = BI_RGB;
  HDC screen_dc = GetDC(nullptr);
  g_dock->dib_bmp = CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &g_dock->dib_bits, nullptr, 0);
  ReleaseDC(nullptr, screen_dc);
  g_dock->dib_w = w;
  g_dock->dib_h = h;
}

inline void UpdateDockLayout(float t_raw, int* out_x, int* out_y, int* out_w, int* out_h) {
  HMONITOR mon = MonitorFromWindow(g_dock->hwnd, MONITOR_DEFAULTTONEAREST);
  MONITORINFO mi{sizeof(mi)};
  GetMonitorInfoW(mon, &mi);

  float t = SmoothStep(t_raw);
  float w_f = S(24.0f) + (S(60.0f) - S(24.0f)) * t;
  float h_f = S(104.0f) + (S(270.0f) - S(104.0f)) * t;
  float right_gap = S(8.0f) * t;

  int w = std::max(8, static_cast<int>(std::lround(w_f)));
  int h = std::max(32, static_cast<int>(std::lround(h_f)));

  if (g_dock->anchor_center_y < 0) {
    g_dock->anchor_center_y = mi.rcWork.top + (mi.rcWork.bottom - mi.rcWork.top) / 2;
  }
  int min_cy = mi.rcWork.top + static_cast<int>(S(145.0f));
  int max_cy = mi.rcWork.bottom - static_cast<int>(S(145.0f));
  if (max_cy < min_cy) max_cy = min_cy;
  g_dock->anchor_center_y = std::max(min_cy, std::min(max_cy, g_dock->anchor_center_y));

  int x = mi.rcWork.right - w - static_cast<int>(std::lround(right_gap));
  int y = g_dock->anchor_center_y - h / 2;
  *out_x = x;
  *out_y = y;
  *out_w = w;
  *out_h = h;

  float bx_40 = (w_f - S(40.0f)) * 0.5f;
  float bx_36 = (w_f - S(36.0f)) * 0.5f;
  g_dock->btns[0].id = kBtnRecord;
  g_dock->btns[0].rect = Gdiplus::RectF(bx_40, S(48.0f), S(40.0f), S(40.0f));
  g_dock->btns[1].id = kBtnPause;
  g_dock->btns[1].rect = Gdiplus::RectF(bx_36, S(98.0f), S(36.0f), S(36.0f));
  g_dock->btns[2].id = kBtnShot;
  g_dock->btns[2].rect = Gdiplus::RectF(bx_36, S(144.0f), S(36.0f), S(36.0f));
  g_dock->btns[3].id = kBtnExpand;
  g_dock->btns[3].rect = Gdiplus::RectF(bx_36, S(204.0f), S(36.0f), S(36.0f));
}

inline void RenderLayeredDock() {
  if (!g_dock || !g_dock->hwnd || !g_dock->visible) return;

  int x = 0, y = 0, w = 0, h = 0;
  UpdateDockLayout(g_dock->expand_t, &x, &y, &w, &h);
  EnsureDib(w, h);
  if (!g_dock->dib_bmp || !g_dock->dib_bits) return;

  std::memset(g_dock->dib_bits, 0, static_cast<size_t>(w) * static_cast<size_t>(h) * 4);

  HDC screen_dc = GetDC(nullptr);
  HDC mem_dc = CreateCompatibleDC(screen_dc);
  HGDIOBJ old_bmp = SelectObject(mem_dc, g_dock->dib_bmp);

  {
    Gdiplus::Graphics g(mem_dc);
    g.SetSmoothingMode(Gdiplus::SmoothingModeAntiAlias);
    g.SetTextRenderingHint(Gdiplus::TextRenderingHintAntiAliasGridFit);

    float t = SmoothStep(g_dock->expand_t);
    Gdiplus::RectF body(0.5f, 0.5f, static_cast<float>(w) - 1.0f, static_cast<float>(h) - 1.0f);
    float r_left = S(10.0f) + (S(29.0f) - S(10.0f)) * t;
    float r_right = S(29.0f) * t;

    BYTE bg_alpha = static_cast<BYTE>(195.0f + 45.0f * t);
    Gdiplus::GraphicsPath shell_path;
    AddCapsulePath(shell_path, body, r_left, r_right);
    Gdiplus::SolidBrush shell_br(Gdiplus::Color(bg_alpha, 12, 12, 12));
    g.FillPath(&shell_br, &shell_path);

    BYTE stroke_alpha = static_cast<BYTE>(70.0f + 45.0f * t);
    Gdiplus::Pen shell_pen(Gdiplus::Color(stroke_alpha, 68, 68, 68), 1.0f);
    g.DrawPath(&shell_pen, &shell_path);

    if (t < 0.55f) {
      float cue_alpha = (1.0f - t / 0.55f);
      if (g_dock->is_recording) {
        float ds = S(6.0f);
        FillRoundRect(
            g, Gdiplus::RectF((w - ds) * 0.5f, (h - ds) * 0.5f, ds, ds),
            ds * 0.5f,
            Gdiplus::Color(static_cast<BYTE>(255 * cue_alpha), 255, 45, 45));
      } else {
        float bw = S(3.0f), bh = S(24.0f);
        FillRoundRect(
            g, Gdiplus::RectF((w - bw) * 0.5f, (h - bh) * 0.5f, bw, bh),
            bw * 0.5f,
            Gdiplus::Color(static_cast<BYTE>(175 * cue_alpha), 220, 220, 220));
      }
    }

    if (t > 0.55f) {
      float ui_a = std::min(1.0f, (t - 0.55f) / 0.45f);
      auto A = [ui_a](BYTE a) -> BYTE { return static_cast<BYTE>(a * ui_a); };

      Gdiplus::FontFamily fam(L"Segoe UI Variable Text");
      Gdiplus::FontFamily fallback(L"Segoe UI");
      const Gdiplus::FontFamily& use_fam = fam.IsAvailable() ? fam : fallback;

      uint64_t total_sec = g_dock->elapsed_ms / 1000;
      uint64_t mm = total_sec / 60;
      uint64_t ss = total_sec % 60;
      wchar_t time_buf[16]{};
      swprintf_s(time_buf, L"%02llu:%02llu",
                 static_cast<unsigned long long>(mm),
                 static_cast<unsigned long long>(ss));

      Gdiplus::Font tf(&use_fam, S(11.5f), Gdiplus::FontStyleBold, Gdiplus::UnitPixel);
      Gdiplus::StringFormat fmt;
      fmt.SetAlignment(Gdiplus::StringAlignmentCenter);
      fmt.SetLineAlignment(Gdiplus::StringAlignmentCenter);
      Gdiplus::Color tcol = g_dock->is_recording
                                ? Gdiplus::Color(A(255), 255, 45, 45)
                                : g_dock->is_paused
                                      ? Gdiplus::Color(A(220), 180, 180, 180)
                                      : Gdiplus::Color(A(245), 245, 245, 245);
      Gdiplus::SolidBrush tbr(tcol);
      g.DrawString(time_buf, -1, &tf, Gdiplus::RectF(0, S(16), static_cast<float>(w), S(22)), &fmt, &tbr);

      {
        const auto& b = g_dock->btns[0];
        bool active = g_dock->is_recording || g_dock->is_paused;
        float rad = active ? S(13.0f) : b.rect.Width * 0.5f;
        Gdiplus::Color fill = g_dock->is_recording
                                  ? Gdiplus::Color(A(255), 255, 45, 45)
                                  : g_dock->is_paused
                                        ? Gdiplus::Color(A(255), 46, 46, 46)
                                        : LerpColor(Gdiplus::Color(A(255), 24, 24, 24),
                                                    Gdiplus::Color(A(255), 40, 40, 40), b.hover_t);
        FillRoundRect(g, b.rect, rad, fill);
        if (!active) {
          DrawRoundRect(g, b.rect, rad, Gdiplus::Color(A(245), 255, 255, 255), S(1.5f));
        }
        float ds = S(13.0f);
        Gdiplus::RectF inner(
            b.rect.X + (b.rect.Width - ds) * 0.5f,
            b.rect.Y + (b.rect.Height - ds) * 0.5f,
            ds, ds);
        FillRoundRect(
            g, inner, active ? S(3.5f) : ds * 0.5f,
            active ? Gdiplus::Color(A(255), 255, 255, 255)
                   : Gdiplus::Color(A(255), 255, 45, 45));
      }

      {
        const auto& b = g_dock->btns[1];
        bool enabled = g_dock->is_recording || g_dock->is_paused;
        BYTE alpha_mul = enabled ? 255 : 90;
        auto Ae = [ui_a, alpha_mul](BYTE a) -> BYTE {
          return static_cast<BYTE>(a * ui_a * (alpha_mul / 255.0f));
        };
        Gdiplus::Color fill = g_dock->is_paused
                                  ? Gdiplus::Color(Ae(255), 255, 255, 255)
                                  : LerpColor(Gdiplus::Color(Ae(255), 28, 28, 28),
                                              Gdiplus::Color(Ae(255), 46, 46, 46), b.hover_t);
        FillRoundRect(g, b.rect, b.rect.Width * 0.5f, fill);
        Gdiplus::Color fg = g_dock->is_paused
                                ? Gdiplus::Color(Ae(255), 0, 0, 0)
                                : Gdiplus::Color(Ae(255), 235, 235, 235);
        float cx = b.rect.X + b.rect.Width * 0.5f;
        float cy = b.rect.Y + b.rect.Height * 0.5f;
        if (g_dock->is_paused) {
          Gdiplus::PointF tri[3] = {
              {cx - S(3.5f), cy - S(5.5f)},
              {cx + S(5.5f), cy},
              {cx - S(3.5f), cy + S(5.5f)},
          };
          Gdiplus::SolidBrush pbr(fg);
          g.FillPolygon(&pbr, tri, 3);
        } else {
          Gdiplus::SolidBrush pbr(fg);
          float bar_w = S(2.8f), bar_h = S(11.0f);
          FillRoundRect(g, Gdiplus::RectF(cx - S(4.2f), cy - bar_h * 0.5f, bar_w, bar_h), S(1.2f), fg);
          FillRoundRect(g, Gdiplus::RectF(cx + S(1.4f), cy - bar_h * 0.5f, bar_w, bar_h), S(1.2f), fg);
        }
      }

      {
        const auto& b = g_dock->btns[2];
        Gdiplus::Color fill = LerpColor(Gdiplus::Color(A(255), 28, 28, 28),
                                        Gdiplus::Color(A(255), 46, 46, 46), b.hover_t);
        FillRoundRect(g, b.rect, b.rect.Width * 0.5f, fill);
        Gdiplus::Color fg(A(235), 235, 235, 235);
        float cx = b.rect.X + b.rect.Width * 0.5f;
        float cy = b.rect.Y + b.rect.Height * 0.5f;
        DrawRoundRect(g, Gdiplus::RectF(cx - S(7.0f), cy - S(5.0f), S(14.0f), S(10.0f)), S(2.5f), fg, S(1.4f));
        DrawRoundRect(g, Gdiplus::RectF(cx - S(2.6f), cy - S(2.6f), S(5.2f), S(5.2f)), S(2.6f), fg, S(1.4f));
      }

      Gdiplus::Pen dpen(Gdiplus::Color(A(180), 42, 42, 42), 1.0f);
      g.DrawLine(&dpen, w * 0.5f - S(11.0f), S(192.0f), w * 0.5f + S(11.0f), S(192.0f));

      {
        const auto& b = g_dock->btns[3];
        if (b.hover_t > 0.02f) {
          FillRoundRect(
              g, b.rect, b.rect.Width * 0.5f,
              Gdiplus::Color(A(static_cast<BYTE>(190 * b.hover_t)), 36, 36, 36));
        }
        Gdiplus::Color fg = LerpColor(Gdiplus::Color(A(210), 175, 175, 175),
                                      Gdiplus::Color(A(255), 255, 255, 255), b.hover_t);
        Gdiplus::Pen ep(fg, S(1.5f));
        ep.SetStartCap(Gdiplus::LineCapRound);
        ep.SetEndCap(Gdiplus::LineCapRound);
        float cx = b.rect.X + b.rect.Width * 0.5f;
        float cy = b.rect.Y + b.rect.Height * 0.5f;
        float r = S(5.2f);
        g.DrawLine(&ep, cx + r, cy - r, cx + S(1.2f), cy - S(1.2f));
        g.DrawLine(&ep, cx + r, cy - r, cx + S(1.6f), cy - r);
        g.DrawLine(&ep, cx + r, cy - r, cx + r, cy - S(1.6f));
        g.DrawLine(&ep, cx - r, cy + r, cx - S(1.2f), cy + S(1.2f));
        g.DrawLine(&ep, cx - r, cy + r, cx - S(1.6f), cy + r);
        g.DrawLine(&ep, cx - r, cy + r, cx - r, cy + S(1.6f));
      }
    }
  }

  POINT src_pt{0, 0};
  POINT dst_pt{x, y};
  SIZE sz{w, h};
  BLENDFUNCTION bf{};
  bf.BlendOp = AC_SRC_OVER;
  bf.SourceConstantAlpha = 255;
  bf.AlphaFormat = AC_SRC_ALPHA;
  UpdateLayeredWindow(g_dock->hwnd, screen_dc, &dst_pt, &sz, mem_dc, &src_pt, 0, &bf, ULW_ALPHA);

  SelectObject(mem_dc, old_bmp);
  DeleteDC(mem_dc);
  ReleaseDC(nullptr, screen_dc);
}

inline int HitTestButton(float x, float y) {
  if (!g_dock || g_dock->expand_t < 0.72f) return kBtnNone;
  for (const auto& b : g_dock->btns) {
    if (b.rect.Contains(x, y)) return b.id;
  }
  return kBtnNone;
}

inline void FireButton(int btn_id) {
  if (!g_dock) return;
  auto call_and_free = [](FnStrOut fn) {
    if (!fn) return;
    char* p = fn();
    if (p && g_dock->api.free_string) g_dock->api.free_string(p);
  };

  switch (btn_id) {
    case kBtnRecord:
      if (g_dock->is_recording || g_dock->is_paused) {
        call_and_free(g_dock->api.stop_recording);
      } else {
        call_and_free(g_dock->api.start_recording);
      }
      PollTelemetry();
      RenderLayeredDock();
      break;
    case kBtnPause:
      if (g_dock->is_recording || g_dock->is_paused) {
        if (g_dock->api.pause_recording) {
          g_dock->api.pause_recording(g_dock->is_paused ? 0 : 1);
        }
        PollTelemetry();
        RenderLayeredDock();
      }
      break;
    case kBtnShot:
      call_and_free(g_dock->api.take_screenshot);
      break;
    case kBtnExpand:
      if (g_dock->on_expand && g_dock->main_hwnd) {
        g_dock->on_expand(g_dock->main_hwnd);
      }
      break;
  }
}

inline LRESULT CALLBACK MiniDockWndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
  switch (msg) {
    case WM_MOUSEACTIVATE:
      return MA_NOACTIVATE;

    case WM_NCHITTEST:
      return HTCLIENT;

    case WM_NCLBUTTONDBLCLK:
      return 0;

    case WM_SYSCOMMAND:
      if ((wp & 0xFFF0) == SC_MAXIMIZE || (wp & 0xFFF0) == SC_SIZE) {
        return 0;
      }
      break;

    case WM_SETCURSOR:
      if (LOWORD(lp) == HTCLIENT && g_dock) {
        POINT pt{};
        GetCursorPos(&pt);
        ScreenToClient(hwnd, &pt);
        int hit = HitTestButton(static_cast<float>(pt.x), static_cast<float>(pt.y));
        SetCursor(LoadCursorW(nullptr, hit != kBtnNone ? IDC_HAND : IDC_ARROW));
        return TRUE;
      }
      break;

    case WM_MOUSEMOVE:
      if (g_dock) {
        KillTimer(hwnd, kTimerLeave);
        if (!g_dock->mouse_tracked) {
          TRACKMOUSEEVENT tme{sizeof(tme), TME_LEAVE, hwnd, 0};
          TrackMouseEvent(&tme);
          g_dock->mouse_tracked = true;
        }
        if (!g_dock->hovered) {
          g_dock->hovered = true;
          SetTimer(hwnd, kTimerAnim, 16, nullptr);
        }
        if (g_dock->dragging) {
          POINT sp{};
          GetCursorPos(&sp);
          int dy = sp.y - g_dock->drag_start_screen_y;
          if (std::abs(dy) > 3) g_dock->drag_moved = true;
          g_dock->anchor_center_y = g_dock->drag_start_win_y + dy;
          RenderLayeredDock();
          return 0;
        }
        float mx = static_cast<float>(GET_X_LPARAM(lp));
        float my = static_cast<float>(GET_Y_LPARAM(lp));
        bool hover_changed = false;
        for (auto& b : g_dock->btns) {
          bool now_hov = (g_dock->expand_t > 0.72f) && b.rect.Contains(mx, my);
          if (now_hov != b.hovered) {
            b.hovered = now_hov;
            hover_changed = true;
          }
        }
        if (hover_changed) {
          SetTimer(hwnd, kTimerAnim, 16, nullptr);
        }
      }
      return 0;

    case WM_MOUSELEAVE:
      if (g_dock) {
        g_dock->mouse_tracked = false;
        for (auto& b : g_dock->btns) b.hovered = false;
        if (!g_dock->dragging) {
          SetTimer(hwnd, kTimerLeave, kLeaveGraceMs, nullptr);
        }
      }
      return 0;

    case WM_LBUTTONDOWN:
      if (g_dock) {
        float mx = static_cast<float>(GET_X_LPARAM(lp));
        float my = static_cast<float>(GET_Y_LPARAM(lp));
        int hit = HitTestButton(mx, my);
        g_dock->pressed_btn = hit;
        if (hit == kBtnNone) {
          POINT sp{};
          GetCursorPos(&sp);
          g_dock->dragging = true;
          g_dock->drag_moved = false;
          g_dock->drag_start_screen_y = sp.y;
          g_dock->drag_start_win_y = g_dock->anchor_center_y;
        }
        SetCapture(hwnd);
      }
      return 0;

    case WM_CAPTURECHANGED:
      if (g_dock) {
        g_dock->dragging = false;
        g_dock->drag_moved = false;
        g_dock->pressed_btn = kBtnNone;
      }
      return 0;

    case WM_LBUTTONUP:
      if (g_dock) {
        if (GetCapture() == hwnd) ReleaseCapture();
        bool was_drag = g_dock->dragging;
        bool moved = g_dock->drag_moved;
        int pressed = g_dock->pressed_btn;
        g_dock->dragging = false;
        g_dock->drag_moved = false;
        g_dock->pressed_btn = kBtnNone;

        if (!was_drag && pressed != kBtnNone) {
          float mx = static_cast<float>(GET_X_LPARAM(lp));
          float my = static_cast<float>(GET_Y_LPARAM(lp));
          if (HitTestButton(mx, my) == pressed) {
            FireButton(pressed);
          }
        } else if (was_drag && !moved && !g_dock->hovered) {
          g_dock->hovered = true;
          SetTimer(hwnd, kTimerAnim, 16, nullptr);
        }
      }
      return 0;

    case WM_TIMER:
      if (!g_dock || !g_dock->visible) return 0;
      if (wp == kTimerLeave) {
        KillTimer(hwnd, kTimerLeave);
        POINT pt{};
        GetCursorPos(&pt);
        RECT wr{};
        GetWindowRect(hwnd, &wr);
        if (!PtInRect(&wr, pt) && !g_dock->dragging) {
          g_dock->hovered = false;
          SetTimer(hwnd, kTimerAnim, 16, nullptr);
        }
        return 0;
      }
      if (wp == kTimerPoll) {
        PollTelemetry();
        if (g_dock->hovered || g_dock->expand_t > 0.0f) {
          RenderLayeredDock();
        }
        return 0;
      }
      if (wp == kTimerAnim) {
        bool dirty = false;
        float target = (g_dock->hovered || g_dock->dragging) ? 1.0f : 0.0f;
        float diff = target - g_dock->expand_t;
        if (std::fabs(diff) > 0.008f) {
          g_dock->expand_t += diff * 0.42f;
          dirty = true;
        } else if (g_dock->expand_t != target) {
          g_dock->expand_t = target;
          dirty = true;
        }
        for (auto& b : g_dock->btns) {
          float bt = b.hovered ? 1.0f : 0.0f;
          float bd = bt - b.hover_t;
          if (std::fabs(bd) > 0.01f) {
            b.hover_t += bd * 0.28f;
            dirty = true;
          } else if (b.hover_t != bt) {
            b.hover_t = bt;
            dirty = true;
          }
        }
        if (dirty) {
          RenderLayeredDock();
        } else {
          KillTimer(hwnd, kTimerAnim);
        }
        return 0;
      }
      break;

    case WM_DESTROY:
      KillTimer(hwnd, kTimerAnim);
      KillTimer(hwnd, kTimerPoll);
      KillTimer(hwnd, kTimerLeave);
      if (g_dock && g_dock->dib_bmp) {
        DeleteObject(g_dock->dib_bmp);
        g_dock->dib_bmp = nullptr;
        g_dock->dib_bits = nullptr;
      }
      return 0;
  }
  return DefWindowProcW(hwnd, msg, wp, lp);
}

inline void EnsureCreated(HINSTANCE hinst, HWND main_hwnd, const NativeMiniDockApi& api, FnOnExpandCallback cb) {
  if (!g_dock) {
    g_dock = new MiniDockState();
  }
  g_dock->hinstance = hinst;
  g_dock->main_hwnd = main_hwnd;
  g_dock->api = api;
  g_dock->on_expand = cb;
  if (g_dock->hwnd) return;

  const wchar_t* kCls = L"XYREC_NATIVE_MINIDOCK";
  WNDCLASSEXW wc{};
  wc.cbSize = sizeof(wc);
  wc.lpfnWndProc = MiniDockWndProc;
  wc.hInstance = hinst;
  wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
  wc.lpszClassName = kCls;
  RegisterClassExW(&wc);

  HWND hwnd = CreateWindowExW(
      WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
      kCls, L"XyREC Mini", WS_POPUP,
      0, 0, 24, 104, nullptr, nullptr, hinst, nullptr);
  g_dock->hwnd = hwnd;
  if (hwnd) {
    SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
  }
}

}

inline void ShowNativeMiniDock(
    HINSTANCE hinst,
    HWND main_hwnd,
    const NativeMiniDockApi& api,
    FnOnExpandCallback on_expand) {
  detail::EnsureCreated(hinst, main_hwnd, api, on_expand);
  if (!detail::g_dock || !detail::g_dock->hwnd) return;

  HMODULE u32 = GetModuleHandleW(L"user32.dll");
  if (u32) {
    using FnGetDpiForWindow = UINT(WINAPI*)(HWND);
    auto fn = reinterpret_cast<FnGetDpiForWindow>(GetProcAddress(u32, "GetDpiForWindow"));
    if (fn) {
      UINT d = fn(main_hwnd ? main_hwnd : detail::g_dock->hwnd);
      if (d > 0) detail::g_dock->dpi = d;
    }
  }

  detail::g_dock->visible = true;
  detail::g_dock->hovered = false;
  detail::g_dock->expand_t = 0.0f;
  detail::PollTelemetry();
  detail::RenderLayeredDock();
  ShowWindow(detail::g_dock->hwnd, SW_SHOWNOACTIVATE);
  SetTimer(detail::g_dock->hwnd, detail::kTimerPoll, 120, nullptr);
}

inline void HideNativeMiniDock() {
  if (!detail::g_dock || !detail::g_dock->hwnd) return;
  detail::g_dock->visible = false;
  detail::g_dock->hovered = false;
  detail::g_dock->dragging = false;
  KillTimer(detail::g_dock->hwnd, detail::kTimerAnim);
  KillTimer(detail::g_dock->hwnd, detail::kTimerPoll);
  KillTimer(detail::g_dock->hwnd, detail::kTimerLeave);
  ShowWindow(detail::g_dock->hwnd, SW_HIDE);
}

inline void DestroyNativeMiniDock() {
  if (!detail::g_dock) return;
  if (detail::g_dock->hwnd) {
    DestroyWindow(detail::g_dock->hwnd);
    detail::g_dock->hwnd = nullptr;
  }
  delete detail::g_dock;
  detail::g_dock = nullptr;
}

}
