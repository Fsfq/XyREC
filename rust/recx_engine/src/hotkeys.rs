use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PostThreadMessageW, MSG, WM_HOTKEY, WM_QUIT,
};

pub const HK_NONE: i32 = 0;
pub const HK_TOGGLE_RECORD: i32 = 1;
pub const HK_TOGGLE_PAUSE: i32 = 2;
pub const HK_SCREENSHOT: i32 = 3;
pub const HK_SAVE_REPLAY: i32 = 4;

pub struct HotkeyListener {
    pending: Arc<AtomicI32>,
    thread_id: Arc<AtomicU32>,
}

impl HotkeyListener {
    pub fn start_with_replay(rec_vk: u32, pause_vk: u32, shot_vk: u32, replay_vk: u32) -> Self {
        let pending = Arc::new(AtomicI32::new(HK_NONE));
        let thread_id = Arc::new(AtomicU32::new(0));
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<()>(1);

        let p_clone = Arc::clone(&pending);
        let tid_clone = Arc::clone(&thread_id);

        thread::spawn(move || unsafe {
            tid_clone.store(GetCurrentThreadId(), Ordering::Release);
            let _ = ready_tx.send(());
            if rec_vk != 0 {
                let _ = RegisterHotKey(Some(HWND(std::ptr::null_mut())), HK_TOGGLE_RECORD, HOT_KEY_MODIFIERS(0), rec_vk);
            }
            if pause_vk != 0 {
                let _ = RegisterHotKey(Some(HWND(std::ptr::null_mut())), HK_TOGGLE_PAUSE, HOT_KEY_MODIFIERS(0), pause_vk);
            }
            if shot_vk != 0 {
                let _ = RegisterHotKey(Some(HWND(std::ptr::null_mut())), HK_SCREENSHOT, HOT_KEY_MODIFIERS(0), shot_vk);
            }
            if replay_vk != 0 {
                let _ = RegisterHotKey(Some(HWND(std::ptr::null_mut())), HK_SAVE_REPLAY, HOT_KEY_MODIFIERS(0), replay_vk);
            }

            let mut msg = MSG::default();
            loop {
                let ret = GetMessageW(&mut msg, None, 0, 0);
                if ret.0 <= 0 {
                    break;
                }
                if msg.message == WM_HOTKEY {
                    let id = msg.wParam.0 as i32;
                    if id == HK_TOGGLE_RECORD
                        || id == HK_TOGGLE_PAUSE
                        || id == HK_SCREENSHOT
                        || id == HK_SAVE_REPLAY
                    {
                        p_clone.store(id, Ordering::Release);
                    }
                }
            }

            let _ = UnregisterHotKey(Some(HWND(std::ptr::null_mut())), HK_TOGGLE_RECORD);
            let _ = UnregisterHotKey(Some(HWND(std::ptr::null_mut())), HK_TOGGLE_PAUSE);
            let _ = UnregisterHotKey(Some(HWND(std::ptr::null_mut())), HK_SCREENSHOT);
            let _ = UnregisterHotKey(Some(HWND(std::ptr::null_mut())), HK_SAVE_REPLAY);
        });

        let _ = ready_rx.recv_timeout(std::time::Duration::from_millis(200));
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

impl Drop for HotkeyListener {
    fn drop(&mut self) {
        self.stop();
    }
}
