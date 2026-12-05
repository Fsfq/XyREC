use std::ffi::CStr;
use std::thread;
use std::time::Duration;

fn take_str(ptr: *mut std::ffi::c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let s = unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() };
    recx_engine::recx_free_string(ptr);
    s
}

fn main() {
    recx_engine::recx_init();
    let sources = take_str(recx_engine::recx_get_sources_json());
    println!("SOURCES: {}", &sources[..sources.len().min(300)]);

    let start_resp = take_str(recx_engine::recx_start_recording());
    println!("START: {}", start_resp);

    for i in 0..8 {
        thread::sleep(Duration::from_millis(350));
        let tel = take_str(recx_engine::recx_get_telemetry_json());
        println!("TICK {}: {}", i, tel);
    }

    let path = take_str(recx_engine::recx_stop_recording());
    println!("SAVED: {}", path);

    let shot = take_str(recx_engine::recx_take_screenshot());
    println!("SHOT: {}", shot);

    recx_engine::recx_shutdown();
}
