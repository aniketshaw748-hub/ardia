//! Mouse gestures on Windows: hold the right button over a page and draw. The press is kept back until it is clear what it is; a press
//! that draws nothing is then given to the page after all, which opens its menu as always.

use std::cell::Cell;

use ardia_state::TabId;
use serde_json::Value;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, MSG, PostMessageW, WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
    WM_MOUSEMOVE, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP,
};

use crate::mouse_gestures::{
    Point, Release, Site, Tracker, Verdict, admits, coordinator, enabled, tracker,
};

/// Shift, Control and the other buttons in a mouse message: with one of them, the press is for the page.
const HELD_WITH: usize = 0x01 | 0x04 | 0x08 | 0x10 | 0x20 | 0x40;

thread_local! {
    /// Right button messages given back to the page that must pass.
    static GIVEN_BACK: Cell<u8> = const { Cell::new(0) };
    static PRESSED: Cell<(isize, usize, isize)> = const { Cell::new((0, 0, 0)) };
}

pub(crate) fn install() {}

pub fn shut_down() {
    tracker(Tracker::clear);
}

pub fn cancel() {
    tracker(Tracker::cancel);
}

pub fn driving<R>(run: impl FnOnce() -> R) -> R {
    run()
}

pub(crate) fn trail_report() -> Value {
    Value::Null
}

/// The pointer on the screen, in points. The strokes count upwards, as on a Mac.
fn point(seen: &MSG) -> Point {
    let scale = f64::from(unsafe { GetDpiForWindow(seen.hwnd) }.max(96)) / 96.0;
    Point::new(f64::from(seen.pt.x) / scale, -f64::from(seen.pt.y) / scale)
}

fn over_a_page(hwnd: HWND) -> bool {
    let mut class = [0u16; 32];
    let length = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..length.max(0) as usize]).starts_with("Chrome_")
}

fn site(seen: &MSG) -> Option<Site> {
    let app = coordinator().get()?.upgrade()?;
    let state = app.store().snapshot();
    let window = state.focus_order.first()?.clone();
    let owner = crate::host_window::native_handle(&app, &window)?.as_ptr();
    let mut at = POINT { x: seen.pt.x, y: seen.pt.y };
    if unsafe { ScreenToClient(owner, &mut at) } == 0 {
        return None;
    }
    let (x, y) = (f64::from(at.x), f64::from(at.y));
    let tab: TabId = app.bridge.lock().page_slots.get(&window)?.iter().find_map(|(tab, page)| {
        let inside = x >= page.x && x < page.x + page.width && y >= page.y && y < page.y + page.height;
        inside.then(|| tab.clone())
    })?;
    admits(&state, &window, &tab).then(|| Site { window, tab, page: seen.hwnd as usize })
}

/// Takes a mouse message on its way to a page; `true` if the page must not see it.
pub(crate) fn note(seen: &MSG) -> bool {
    let time = f64::from(seen.time) / 1000.0;
    match seen.message {
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_RBUTTONUP if GIVEN_BACK.get() > 0 => {
            GIVEN_BACK.set(GIVEN_BACK.get() - 1);
            false
        }
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
            if !enabled() || seen.wParam & HELD_WITH != 0 || !over_a_page(seen.hwnd) {
                return false;
            }
            let place = site(seen);
            let at = point(seen);
            let taken = tracker(|tracker| tracker.press(time, place, at, at, false)) == Verdict::Swallow;
            if taken {
                PRESSED.set((seen.hwnd as isize, seen.wParam, seen.lParam));
                unsafe { SetCapture(seen.hwnd) };
            }
            taken
        }
        WM_MOUSEMOVE => {
            if !tracker(|tracker| tracker.is_tracking()) {
                return false;
            }
            let at = point(seen);
            tracker(|tracker| tracker.drag(at));
            true
        }
        WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_CAPTURECHANGED => {
            tracker(Tracker::cancel);
            false
        }
        WM_RBUTTONUP => release(seen, time),
        _ => false,
    }
}

fn release(seen: &MSG, time: f64) -> bool {
    if !tracker(|tracker| tracker.is_tracking()) {
        return false;
    }
    let (page, keys, place) = PRESSED.get();
    let app = coordinator().get().and_then(|app| app.upgrade());
    let there = |site: &Site, _: Point| {
        app.as_ref().is_some_and(|app| admits(&app.store().snapshot(), &site.window, &site.tab))
    };
    let at = point(seen);
    let end = tracker(|tracker| tracker.release(time, at, enabled(), there));
    unsafe {
        if GetCapture() as isize == page {
            ReleaseCapture();
        }
    }
    match end {
        Release::Pass => return false,
        Release::Replay => {
            GIVEN_BACK.set(2);
            unsafe {
                PostMessageW(page as HWND, WM_RBUTTONDOWN, keys, place);
                PostMessageW(page as HWND, WM_RBUTTONUP, seen.wParam, seen.lParam);
            }
        }
        Release::Run { site, action } => {
            if let Some(app) = app {
                let runner = app.clone();
                app.spawn(async move {
                    let ran = runner.run_mouse_gesture(&site, action);
                    tracker(|tracker| tracker.ran(action, ran));
                });
            }
        }
        Release::Cancelled | Release::PageGone | Release::Unrecognized => {}
    }
    true
}
