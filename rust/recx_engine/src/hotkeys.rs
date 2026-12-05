use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, VK_F10, VK_F11, VK_F9,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PostThreadMessageW, MSG, WM_HOTKEY, WM_QUIT,
};

pub const HK_NONE: i32 = 0;
pub const HK_TOGGLE_RECORD: i32 = 1;
pub const HK_TOGGLE_PAUSE: i32 = 2;
pub const HK_SCREENSHOT: i32 = 3;

pub struct HotkeyListener {
    pending: Arc<AtomicI32>,
    thread_id: Arc<AtomicU32>,
}

impl HotkeyListener {
    pub fn start() -> Self {
        let pending = Arc::new(AtomicI32::new(HK_NONE));
        let thread_id = Arc::new(AtomicU32::new(0));

        let p_clone = Arc::clone(&pending);
        let tid_clone = Arc::clone(&thread_id);

        thread::spawn(move || unsafe {
            tid_clone.store(GetCurrentThreadId(), Ordering::Release);
            let _ = RegisterHotKey(Some(HWND(std::ptr::null_mut())), HK_TOGGLE_RECORD, HOT_KEY_MODIFIERS(0), VK_F9.0 as u32);
            let _ = RegisterHotKey(Some(HWND(std::ptr::null_mut())), HK_TOGGLE_PAUSE, HOT_KEY_MODIFIERS(0), VK_F10.0 as u32);
            let _ = RegisterHotKey(Some(HWND(std::ptr::null_mut())), HK_SCREENSHOT, HOT_KEY_MODIFIERS(0), VK_F11.0 as u32);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_HOTKEY {
                    let id = msg.wParam.0 as i32;
                    if id == HK_TOGGLE_RECORD || id == HK_TOGGLE_PAUSE || id == HK_SCREENSHOT {
                        p_clone.store(id, Ordering::Release);
                    }
                }
            }

            let _ = UnregisterHotKey(Some(HWND(std::ptr::null_mut())), HK_TOGGLE_RECORD);
            let _ = UnregisterHotKey(Some(HWND(std::ptr::null_mut())), HK_TOGGLE_PAUSE);
            let _ = UnregisterHotKey(Some(HWND(std::ptr::null_mut())), HK_SCREENSHOT);
        });

        Self { pending, thread_id }
    }

    pub fn take_pending(&self) -> i32 {
        self.pending.swap(HK_NONE, Ordering::AcqRel)
    }

    pub fn stop(&self) {
        let tid = self.thread_id.load(Ordering::Acquire);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, Default::default(), Default::default());
            }
        }
    }
}
