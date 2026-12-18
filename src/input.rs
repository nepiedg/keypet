//! Global keyboard input. On Windows this is an event-driven low-level
//! keyboard hook: it does not poll every virtual key, so idle CPU stays tiny.

use std::sync::mpsc::Sender;

use crate::keys::Keycode;

pub enum InputEvent {
    Down(Keycode),
    Up(Keycode),
}

#[cfg(target_os = "windows")]
pub fn start_input(ctx: eframe::egui::Context, sender: Sender<InputEvent>) {
    imp::start(ctx, sender);
}

#[cfg(not(target_os = "windows"))]
pub fn start_input(_ctx: eframe::egui::Context, _sender: Sender<InputEvent>) {
    // This prototype targets Windows. The UI still runs elsewhere, but live
    // global keyboard capture requires the platform-specific hook below.
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Mutex, OnceLock};

    use super::InputEvent;
    use crate::keys::Keycode;

    const WH_KEYBOARD_LL: i32 = 13;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_KEYUP: u32 = 0x0101;
    const WM_SYSKEYDOWN: u32 = 0x0104;
    const WM_SYSKEYUP: u32 = 0x0105;

    static SENDER: OnceLock<Mutex<Sender<InputEvent>>> = OnceLock::new();
    static REPAINT: OnceLock<eframe::egui::Context> = OnceLock::new();
    static HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);

    #[repr(C)]
    struct KbdLlHookStruct {
        vk_code: u32,
        scan_code: u32,
        flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowsHookExW(
            id_hook: i32,
            lpfn: Option<unsafe extern "system" fn(i32, usize, isize) -> isize>,
            hmod: isize,
            thread_id: u32,
        ) -> isize;
        fn CallNextHookEx(hhk: isize, ncode: i32, wparam: usize, lparam: isize) -> isize;
        fn UnhookWindowsHookEx(hhk: isize) -> i32;
        fn GetMessageW(msg: *mut c_void, hwnd: isize, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const c_void) -> i32;
        fn DispatchMessageW(msg: *const c_void) -> isize;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(module_name: *const u16) -> isize;
    }

    unsafe extern "system" fn keyboard_hook(code: i32, wparam: usize, lparam: isize) -> isize {
        if code >= 0 && lparam != 0 {
            let message = wparam as u32;
            let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
            let up = message == WM_KEYUP || message == WM_SYSKEYUP;
            if down || up {
                let info = &*(lparam as *const KbdLlHookStruct);
                let key = Keycode::from_vk(info.vk_code as u16);
                if let Some(lock) = SENDER.get() {
                    if let Ok(sender) = lock.lock() {
                        let event = if down {
                            InputEvent::Down(key)
                        } else {
                            InputEvent::Up(key)
                        };
                        let _ = sender.send(event);
                    }
                }
                if let Some(ctx) = REPAINT.get() {
                    ctx.request_repaint();
                }
            }
        }
        CallNextHookEx(0, code, wparam, lparam)
    }

    pub fn start(ctx: eframe::egui::Context, sender: Sender<InputEvent>) {
        let _ = SENDER.set(Mutex::new(sender));
        let _ = REPAINT.set(ctx);

        std::thread::Builder::new()
            .name("keypet-keyboard-hook".to_owned())
            .spawn(|| unsafe {
                let module = GetModuleHandleW(ptr::null());
                let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0);
                if hook == 0 {
                    HOOK_ACTIVE.store(false, Ordering::Relaxed);
                    return;
                }
                HOOK_ACTIVE.store(true, Ordering::Relaxed);

                // A low-level hook is delivered through this thread's message
                // queue. The thread sleeps in GetMessage while no keys arrive.
                let mut msg = [0u64; 8];
                loop {
                    let result = GetMessageW(msg.as_mut_ptr() as *mut c_void, 0, 0, 0);
                    if result <= 0 {
                        break;
                    }
                    TranslateMessage(msg.as_ptr() as *const c_void);
                    DispatchMessageW(msg.as_ptr() as *const c_void);
                }
                UnhookWindowsHookEx(hook);
                HOOK_ACTIVE.store(false, Ordering::Relaxed);
            })
            .ok();
    }
}
