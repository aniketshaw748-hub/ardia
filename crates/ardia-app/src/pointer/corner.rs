//! The window buttons come out when the pointer rests in the window's top right corner. Over a page only the page's window hears
//! the pointer, so its moves there are passed on to the app's window. What can be clicked on the page stays the page's: over a
//! link or a button (the hand) nothing is passed on, so an account button in the corner of a site still works.

use std::cell::Cell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GA_ROOTOWNER, GetAncestor, GetClassNameW, GetClientRect, GetCursor, GetCursorPos,
    IDC_HAND, KillTimer, LoadCursorW, MSG, PostMessageW, SetTimer, WM_MOUSEMOVE, WindowFromPoint,
};

/// Long enough to pass through the corner and for the page to show its hand, short enough to feel at once.
const REST_MS: u32 = 60;
/// Then the panel is there. A pointer that rests is told so, as Windows only speaks up when it moves.
const SETTLE_MS: u32 = 140;
const APP_WINDOW: &str = "GpuiFast::Window";
const PANEL_WINDOW: &str = "GpuiFast::PopupInput";

#[derive(Clone, Copy)]
struct Seen {
    page: HWND,
    app: HWND,
    at: POINT,
}

thread_local! {
    static SEEN: Cell<Option<Seen>> = const { Cell::new(None) };
    static TIMER: Cell<usize> = const { Cell::new(0) };
}

/// Every message on its way to a window of this thread. Only a page's pointer moves matter here.
pub(super) fn note(message: &MSG) {
    if message.message != WM_MOUSEMOVE || message.wParam != 0 {
        return;
    }
    let page = unsafe { GetAncestor(message.hwnd, GA_ROOT) };
    let app = unsafe { GetAncestor(message.hwnd, GA_ROOTOWNER) };
    if app.is_null() || app == page || !is(app, APP_WINDOW) {
        return;
    }
    let mut at = POINT {
        x: i32::from(message.lParam as i16),
        y: i32::from((message.lParam >> 16) as i16),
    };
    unsafe { ClientToScreen(message.hwnd, &mut at) };
    if !in_corner(app, at) {
        SEEN.set(None);
        return;
    }
    SEEN.set(Some(Seen { page, app, at }));
    if TIMER.get() == 0 {
        TIMER.set(unsafe { SetTimer(std::ptr::null_mut(), 0, REST_MS, Some(rested)) });
    }
}

unsafe extern "system" fn rested(_: HWND, _: u32, timer: usize, _: u32) {
    stop(timer);
    let Some(seen) = SEEN.take() else {
        return;
    };
    let here = now_at(seen);
    let hand = unsafe { LoadCursorW(std::ptr::null_mut(), IDC_HAND) };
    let on_page = pretend() || unsafe { GetAncestor(WindowFromPoint(here), GA_ROOT) } == seen.page;
    if !in_corner(seen.app, here) || !on_page || unsafe { GetCursor() } == hand {
        return;
    }
    tell(seen.app, here);
    TIMER.set(unsafe { SetTimer(std::ptr::null_mut(), 0, SETTLE_MS, Some(settled)) });
}

unsafe extern "system" fn settled(_: HWND, _: u32, timer: usize, _: u32) {
    stop(timer);
    let mut here = POINT::default();
    if unsafe { GetCursorPos(&mut here) } == 0 {
        return;
    }
    let under = unsafe { WindowFromPoint(here) };
    if !under.is_null() && is(under, PANEL_WINDOW) {
        tell(under, here);
    }
}

fn stop(timer: usize) {
    unsafe { KillTimer(std::ptr::null_mut(), timer) };
    TIMER.set(0);
}

fn tell(window: HWND, at: POINT) {
    let mut point = at;
    unsafe {
        ScreenToClient(window, &mut point);
        let packed = ((point.y & 0xffff) << 16) | (point.x & 0xffff);
        PostMessageW(window, WM_MOUSEMOVE, 0, packed as LPARAM);
    }
}

fn now_at(seen: Seen) -> POINT {
    let mut here = seen.at;
    if !pretend() {
        unsafe { GetCursorPos(&mut here) };
    }
    here
}

/// Tests play the pointer with messages; the real one is somewhere else then.
fn pretend() -> bool {
    std::env::var_os("ARDIA_TEST_INPUT").is_some_and(|on| on == "1")
}

fn in_corner(app: HWND, at: POINT) -> bool {
    let mut client = RECT::default();
    let mut corner = POINT::default();
    let dpi = unsafe {
        GetClientRect(app, &mut client);
        corner.x = client.right;
        ClientToScreen(app, &mut corner);
        GetDpiForWindow(app)
    };
    let scale = dpi as f32 / 96.0;
    let (width, height) = ardia_ui::window::caption_peek::corner_size();
    holds(
        (corner.x - at.x) as f32,
        (at.y - corner.y) as f32,
        width * scale,
        height * scale,
    )
}

fn holds(from_right: f32, from_top: f32, width: f32, height: f32) -> bool {
    from_right > 0.0 && from_right <= width && from_top >= 0.0 && from_top < height
}

fn is(window: HWND, class: &str) -> bool {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    let name = &name[..usize::try_from(length).unwrap_or(0)];
    name.iter().copied().eq(class.encode_utf16())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_corner_is_as_large_as_the_panel() {
        assert!(holds(1.0, 0.0, 138.0, 36.0), "the very corner");
        assert!(holds(100.0, 30.0, 138.0, 36.0));
        assert!(!holds(139.0, 10.0, 138.0, 36.0), "left of it");
        assert!(!holds(40.0, 36.0, 138.0, 36.0), "below it");
        assert!(!holds(0.0, 10.0, 138.0, 36.0), "the next screen");
        assert!(!holds(40.0, -1.0, 138.0, 36.0));
    }
}
