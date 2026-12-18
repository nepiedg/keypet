//! Small Win32 helpers used to place the borderless overlay on screen.
//!
//! Keyboard input is handled by a device event listener. Click-through is
//! handled by winit through `ViewportCommand::MousePassthrough`. These helpers
//! only position the native window inside the usable desktop area.

#[cfg(target_os = "windows")]
mod platform {
    use std::ffi::c_void;

    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const HWND_TOPMOST: isize = -1;
    const SPI_GETWORKAREA: u32 = 0x0030;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> isize;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        fn SystemParametersInfoW(action: u32, param: u32, value: *mut c_void, win_ini: u32) -> i32;
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn work_area() -> Option<Rect> {
        let mut rect = Rect::default();
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rect as *mut Rect as *mut c_void, 0)
        };
        (ok != 0).then_some(rect)
    }

    fn window_rect(hwnd: isize) -> Option<Rect> {
        let mut rect = Rect::default();
        let ok = unsafe { GetWindowRect(hwnd, &mut rect) };
        (ok != 0).then_some(rect)
    }

    fn move_to(hwnd: isize, x: i32, y: i32) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    pub fn find(title: &str) -> Option<isize> {
        let title = wide(title);
        let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
        (hwnd != 0).then_some(hwnd)
    }

    pub fn hide_offscreen(hwnd: isize) {
        // Keep the event loop alive while the overlay is effectively invisible.
        move_to(hwnd, -32000, -32000);
    }

    pub fn move_by(hwnd: isize, dx: i32, dy: i32) {
        let Some(window) = window_rect(hwnd) else {
            return;
        };
        move_to(hwnd, window.left + dx, window.top + dy);
    }

    pub fn place_bottom_right(hwnd: isize, margin_x: i32, margin_y: i32) {
        let (Some(area), Some(window)) = (work_area(), window_rect(hwnd)) else {
            return;
        };
        let x = (area.right - (window.right - window.left) - margin_x).max(area.left);
        let y = (area.bottom - (window.bottom - window.top) - margin_y).max(area.top);
        move_to(hwnd, x, y);
    }

    pub fn place_bottom_center(hwnd: isize, margin_y: i32) {
        let (Some(area), Some(window)) = (work_area(), window_rect(hwnd)) else {
            return;
        };
        let width = window.right - window.left;
        let height = window.bottom - window.top;
        let x = area.left + ((area.right - area.left - width) / 2).max(0);
        let y = (area.bottom - height - margin_y).max(area.top);
        move_to(hwnd, x, y);
    }

    pub fn place_center(hwnd: isize) {
        let (Some(area), Some(window)) = (work_area(), window_rect(hwnd)) else {
            return;
        };
        let width = window.right - window.left;
        let height = window.bottom - window.top;
        let x = area.left + ((area.right - area.left - width) / 2).max(0);
        let y = area.top + ((area.bottom - area.top - height) / 2).max(0);
        move_to(hwnd, x, y);
    }
}

#[cfg(target_os = "windows")]
pub use platform::{
    find, hide_offscreen, move_by, place_bottom_center, place_bottom_right, place_center,
};

#[cfg(not(target_os = "windows"))]
pub fn find(_title: &str) -> Option<isize> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn hide_offscreen(_hwnd: isize) {}

#[cfg(not(target_os = "windows"))]
pub fn place_bottom_right(_hwnd: isize, _margin_x: i32, _margin_y: i32) {}

#[cfg(not(target_os = "windows"))]
pub fn place_bottom_center(_hwnd: isize, _margin_y: i32) {}

#[cfg(not(target_os = "windows"))]
pub fn place_center(_hwnd: isize) {}
