//! Two fingers across a page go back and forward, on Windows.
//!
//! The page's window belongs to Chromium, and what it makes of the touchpad never comes here. So the touchpad is read directly: a
//! precision touchpad reports where each finger is (raw input, HID usage page 0x0D, usage 5) to the program in front. [`Fingers`] turns
//! that into a two-finger swipe. A page that wants the swipe itself, to scroll sideways or to pan a map, keeps it: it is asked first
//! (`swipe.js`), and what the fingers did meanwhile is made up for.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::time::Duration;

use ardia_state::{TabId, WindowId};
use ardia_ui::window::swipe_overlay::{DetentWeight, SwipeHaptic};
use ardia_ui::window::swipe_tracker::{ScrollInput, input_seconds};
use gpui::ScrollPhase;
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS, HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps,
    HidP_Input,
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RID_INPUT, RIDI_PREPARSEDDATA, RIM_TYPEHID, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClassNameW, GetCursorPos, HWND_MESSAGE, RegisterClassW,
    WM_APP, WM_INPUT, WNDCLASSW, WindowFromPoint,
};
use windows_sys::w;

use crate::coordinator::AppCoordinator;

pub fn haptic(_pattern: SwipeHaptic) {}

pub fn detent(_fallback: SwipeHaptic, _weight: DetentWeight) {}

pub(crate) fn system_swipe_enabled() -> bool {
    true
}

const DIGITIZER: u16 = 0x0D;
const TOUCHPAD: u16 = 0x05;
const TIP: u16 = 0x42;
const CONTACT: u16 = 0x51;
const COUNT: u16 = 0x54;
const DESKTOP: u16 = 0x01;
const X: u16 = 0x30;
const Y: u16 = 0x31;

/// Points of a swipe for a millimetre of finger: about 17 mm go back.
const POINTS: f32 = 4.5;
/// How far the fingers go, in millimetres, before it shows what they do.
const DECIDE: f32 = 2.5;
const SIDEWAYS: f32 = 1.5;
/// Fingers sent by a test (test/swipe_test.py), heard only by a copy of Ardia started for tests.
const PRETEND: u32 = WM_APP + 71;
/// How long the page may take to say whether the swipe is its own.
const ASK: Duration = Duration::from_millis(220);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    pub id: u32,
    /// In millimetres.
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Nothing,
    /// Two fingers go sideways, together. How far they went so far.
    Begins([f32; 2]),
    Moves([f32; 2]),
    Ends,
    /// Another finger came down: it is something else after all.
    Stops,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Up,
    Down([Finger; 2]),
    Swipes([f32; 2]),
    /// Not a swipe. Nothing more until all fingers are up.
    Over,
}

/// What the fingers on the touchpad do.
#[derive(Clone, Debug, Default)]
pub struct Fingers {
    stage: Stage,
}

fn middle(fingers: &[Finger; 2]) -> [f32; 2] {
    [(fingers[0].x + fingers[1].x) / 2.0, (fingers[0].y + fingers[1].y) / 2.0]
}

impl Fingers {
    pub fn report(&mut self, down: &[Finger]) -> Step {
        let swiping = matches!(self.stage, Stage::Swipes(_));
        let two = match *down {
            [a, b] => Some(if a.id <= b.id { [a, b] } else { [b, a] }),
            _ => None,
        };
        match (self.stage, two) {
            (_, None) => {
                self.stage = match (down.len(), self.stage) {
                    (0, _) => Stage::Up,
                    // The first finger comes down before the second.
                    (1, Stage::Up) => Stage::Up,
                    _ => Stage::Over,
                };
                match (swiping, down.len()) {
                    (true, 0 | 1) => Step::Ends,
                    (true, _) => Step::Stops,
                    _ => Step::Nothing,
                }
            }
            (Stage::Up, Some(two)) => {
                self.stage = Stage::Down(two);
                Step::Nothing
            }
            (Stage::Over, Some(_)) => Step::Nothing,
            (Stage::Down(start), Some(two)) => {
                if [start[0].id, start[1].id] != [two[0].id, two[1].id] {
                    self.stage = Stage::Down(two);
                    return Step::Nothing;
                }
                let (from, to) = (middle(&start), middle(&two));
                let gone = [to[0] - from[0], to[1] - from[1]];
                if gone[0].hypot(gone[1]) < DECIDE {
                    // Fingers that move apart or together zoom.
                    let apart = |f: &[Finger; 2]| (f[0].x - f[1].x).hypot(f[0].y - f[1].y);
                    if (apart(&two) - apart(&start)).abs() > 2.0 * DECIDE {
                        self.stage = Stage::Over;
                    }
                    return Step::Nothing;
                }
                let own = [two[0].x - start[0].x, two[1].x - start[1].x];
                let together = own[0] * own[1] > 0.0 && (own[0] - own[1]).abs() < 0.8 * gone[0].abs();
                if together && gone[0].abs() > SIDEWAYS * gone[1].abs() {
                    self.stage = Stage::Swipes(to);
                    Step::Begins(gone)
                } else {
                    self.stage = Stage::Over;
                    Step::Nothing
                }
            }
            (Stage::Swipes(last), Some(two)) => {
                let to = middle(&two);
                self.stage = Stage::Swipes(to);
                Step::Moves([to[0] - last[0], to[1] - last[1]])
            }
        }
    }
}

/// A swipe under way: its page, and what waits for the page's word.
struct Swipe {
    number: u64,
    window: WindowId,
    tab: TabId,
    waits: Option<Vec<(ScrollPhase, [f32; 2])>>,
}

/// How a touchpad reports: what HidP needs to read it, and millimetres for one of its steps.
struct Touchpad {
    parsed: Vec<u8>,
    step: [f32; 2],
    links: Vec<u16>,
}

#[derive(Default)]
struct Reader {
    pads: HashMap<isize, Option<Touchpad>>,
    fingers: Fingers,
    swipe: Option<Swipe>,
    swipes: u64,
}

thread_local! {
    static READER: RefCell<Reader> = RefCell::default();
}

impl Touchpad {
    fn of(device: isize) -> Option<Touchpad> {
        let device = device as *mut c_void;
        let mut size = 0;
        unsafe { GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, std::ptr::null_mut(), &mut size) };
        if size == 0 {
            return None;
        }
        let mut parsed = vec![0u8; size as usize];
        let read = unsafe {
            GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, parsed.as_mut_ptr().cast(), &mut size)
        };
        if read == 0 || read == u32::MAX {
            return None;
        }
        let mut count = 64u16;
        let mut caps: Vec<HIDP_VALUE_CAPS> = vec![unsafe { std::mem::zeroed() }; usize::from(count)];
        let status = unsafe {
            HidP_GetValueCaps(HidP_Input, caps.as_mut_ptr(), &mut count, parsed.as_ptr() as isize)
        };
        if status != HIDP_STATUS_SUCCESS {
            return None;
        }
        caps.truncate(usize::from(count));
        let along = |usage: u16| {
            caps.iter().filter(move |cap| {
                cap.UsagePage == DESKTOP && !cap.IsRange && unsafe { cap.Anonymous.NotRange.Usage } == usage
            })
        };
        let step = |usage: u16, usual: f32| {
            let cap = along(usage).next()?;
            let steps = (cap.LogicalMax - cap.LogicalMin).max(1) as f32;
            // The exponent is a signed half byte; the unit is centimetres or inches.
            let power = match cap.UnitsExp & 0xF {
                exp @ 0..=7 => exp as i32,
                exp => exp as i32 - 16,
            };
            let unit = match cap.Units {
                0x11 => 10.0,
                0x13 => 25.4,
                _ => 0.0,
            };
            let size = (cap.PhysicalMax - cap.PhysicalMin) as f32 * 10f32.powi(power) * unit;
            Some(if (20.0..400.0).contains(&size) { size } else { usual } / steps)
        };
        let links = along(X).map(|cap| cap.LinkCollection).collect();
        Some(Touchpad { step: [step(X, 105.0)?, step(Y, 65.0)?], links, parsed })
    }

    fn value(&self, report: &mut [u8], page: u16, link: u16, usage: u16) -> Option<u32> {
        let mut value = 0;
        let status = unsafe {
            HidP_GetUsageValue(
                HidP_Input,
                page,
                link,
                usage,
                &mut value,
                self.parsed.as_ptr() as isize,
                report.as_mut_ptr().cast(),
                report.len() as u32,
            )
        };
        (status == HIDP_STATUS_SUCCESS).then_some(value)
    }

    fn touches(&self, report: &mut [u8], link: u16) -> bool {
        let mut usages = [0u16; 8];
        let mut count = usages.len() as u32;
        let status = unsafe {
            HidP_GetUsages(
                HidP_Input,
                DIGITIZER,
                link,
                usages.as_mut_ptr(),
                &mut count,
                self.parsed.as_ptr() as isize,
                report.as_mut_ptr().cast(),
                report.len() as u32,
            )
        };
        status == HIDP_STATUS_SUCCESS && usages[..count as usize].contains(&TIP)
    }

    fn fingers(&self, report: &mut [u8]) -> Vec<Finger> {
        let count = self.value(report, DIGITIZER, 0, COUNT).unwrap_or(0) as usize;
        let mut fingers = Vec::with_capacity(count);
        for &link in self.links.iter().take(count.max(1)) {
            if !self.touches(report, link) {
                continue;
            }
            let (Some(x), Some(y)) =
                (self.value(report, DESKTOP, link, X), self.value(report, DESKTOP, link, Y))
            else {
                continue;
            };
            fingers.push(Finger {
                id: self.value(report, DIGITIZER, link, CONTACT).unwrap_or(u32::from(link)),
                x: x as f32 * self.step[0],
                y: y as f32 * self.step[1],
            });
        }
        fingers
    }
}

pub(crate) fn install_monitor() {
    let class = w!("ArdiaTouchpad");
    let window = unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(window_procedure),
            hInstance: module,
            lpszClassName: class,
            ..std::mem::zeroed()
        });
        CreateWindowExW(
            0,
            class,
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            module,
            std::ptr::null(),
        )
    };
    // Without RIDEV_INPUTSINK the reports come only while Ardia is in front, so it costs nothing the rest of the time.
    let touchpad = RAWINPUTDEVICE { usUsagePage: DIGITIZER, usUsage: TOUCHPAD, dwFlags: 0, hwndTarget: window };
    let size = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
    if window.is_null() || unsafe { RegisterRawInputDevices(&touchpad, 1, size) } == 0 {
        log::warn!("two fingers can't go back and forward: the touchpad can't be read");
    }
}

unsafe extern "system" fn window_procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_INPUT {
        read(lparam as HRAWINPUT);
    } else if message == PRETEND && pretends() {
        // A test's fingers: how many, 20 mm apart, and where the first is, in tenths of a millimetre.
        let place = [(lparam & 0xFFFF) as f32 / 10.0, ((lparam >> 16) & 0xFFFF) as f32 / 10.0];
        let down: Vec<Finger> = (0..wparam as u32)
            .map(|id| Finger { id, x: place[0] + 20.0 * id as f32, y: place[1] })
            .collect();
        take(READER.with_borrow_mut(|reader| reader.fingers.report(&down)));
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn pretends() -> bool {
    std::env::var_os("ARDIA_TEST_INPUT").is_some_and(|on| on == "1")
}

fn read(input: HRAWINPUT) {
    let header = std::mem::size_of::<RAWINPUTHEADER>() as u32;
    let mut size = 0;
    unsafe { GetRawInputData(input, RID_INPUT, std::ptr::null_mut(), &mut size, header) };
    if size == 0 || size > 4096 {
        return;
    }
    // Aligned for RAWINPUT, which starts with a pointer-sized header.
    let mut data = vec![0u64; (size as usize).div_ceil(8)];
    let got = unsafe { GetRawInputData(input, RID_INPUT, data.as_mut_ptr().cast(), &mut size, header) };
    if got != size {
        return;
    }
    let raw = data.as_ptr().cast::<RAWINPUT>();
    let (kind, device) = unsafe { ((*raw).header.dwType, (*raw).header.hDevice as isize) };
    if kind != RIM_TYPEHID {
        return;
    }
    let (length, count, start) = unsafe {
        let hid = &(*raw).data.hid;
        (hid.dwSizeHid as usize, hid.dwCount as usize, hid.bRawData.as_ptr() as usize - raw as usize)
    };
    if length == 0 || start + length * count > size as usize {
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts_mut(data.as_mut_ptr().cast::<u8>(), size as usize) };
    for report in bytes[start..start + length * count].chunks_exact_mut(length) {
        let step = READER.with_borrow_mut(|reader| {
            let pad = reader.pads.entry(device).or_insert_with(|| Touchpad::of(device)).as_ref()?;
            let down = pad.fingers(report);
            Some(reader.fingers.report(&down))
        });
        if let Some(step) = step {
            take(step);
        }
    }
}

fn take(step: Step) {
    let points = |gone: [f32; 2]| gone.map(|mm| mm * POINTS);
    match step {
        Step::Nothing => {}
        Step::Begins(gone) => begin(points(gone)),
        Step::Moves(gone) => pass(ScrollPhase::Changed, points(gone)),
        Step::Ends => {
            pass(ScrollPhase::Ended, [0.0; 2]);
            finish();
        }
        Step::Stops => {
            pass(ScrollPhase::Cancelled, [0.0; 2]);
            finish();
        }
    }
}

/// Forgets a swipe that is over, unless the page still has to say whose it was.
fn finish() {
    READER.with_borrow_mut(|reader| {
        if reader.swipe.as_ref().is_some_and(|swipe| swipe.waits.is_none()) {
            reader.swipe = None;
        }
    });
}

fn app() -> Option<std::sync::Arc<AppCoordinator>> {
    crate::page_swipe::coordinator().get()?.upgrade()
}

fn begin(gone: [f32; 2]) {
    let Some(app) = app() else { return };
    let Some((window, tab, asks)) = app.page_under_pointer() else {
        READER.with_borrow_mut(|reader| reader.swipe = None);
        return;
    };
    let number = READER.with_borrow_mut(|reader| {
        reader.swipes += 1;
        reader.swipe = Some(Swipe {
            number: reader.swipes,
            window,
            tab: tab.clone(),
            waits: asks.then(Vec::new),
        });
        reader.swipes
    });
    pass(ScrollPhase::Began, gone);
    if !asks {
        return;
    }
    let script = include_str!("swipe.js").replace("GOES_BACK", if gone[0] > 0.0 { "true" } else { "false" });
    let asker = app.clone();
    app.spawn(async move {
        let answer = asker.evaluate_page_within(&tab, &script, ASK).await;
        let own = answer.and_then(|answer| answer.get("own")?.as_bool()).unwrap_or(false);
        let held = READER.with_borrow_mut(|reader| {
            let swipe = reader.swipe.as_mut().filter(|swipe| swipe.number == number)?;
            let held = swipe.waits.take()?;
            if own {
                reader.swipe = None;
                return None;
            }
            Some(held)
        });
        for (phase, gone) in held.unwrap_or_default() {
            pass(phase, gone);
            if matches!(phase, ScrollPhase::Ended | ScrollPhase::Cancelled) {
                finish();
            }
        }
    });
}

/// Hands a step of the swipe on, or keeps it until the page has answered.
fn pass(phase: ScrollPhase, gone: [f32; 2]) {
    let to = READER.with_borrow_mut(|reader| {
        let swipe = reader.swipe.as_mut()?;
        if let Some(waits) = &mut swipe.waits {
            waits.push((phase, gone));
            return None;
        }
        Some((swipe.window.clone(), swipe.tab.clone()))
    });
    if let (Some((window, tab)), Some(app)) = (to, app()) {
        let input = ScrollInput {
            phase,
            momentum: ScrollPhase::None,
            dx: gone[0],
            dy: gone[1],
            precise: true,
            time: input_seconds(),
        };
        app.page_scroll_from_gpui(&window, Some(&tab), input);
    }
}

impl AppCoordinator {
    /// The page whose window is under the pointer, and whether it can say what it does with a swipe.
    fn page_under_pointer(&self) -> Option<(WindowId, TabId, bool)> {
        let state = self.store().snapshot();
        let window = state.focus_order.first()?.clone();
        let asks = |url: &str| ["http://", "https://", "file://"].iter().any(|scheme| url.starts_with(scheme));
        if pretends() {
            let tab = state.active_tab(window.as_str())?;
            return Some((window, tab.id.clone(), asks(&tab.url)));
        }
        let mut at = POINT { x: 0, y: 0 };
        let mut class = [0u16; 32];
        let length = unsafe {
            if GetCursorPos(&mut at) == 0 {
                return None;
            }
            GetClassNameW(WindowFromPoint(at), class.as_mut_ptr(), class.len() as i32)
        };
        // A page's own window, or a part of it. Anything else over the page (a menu, another program) keeps its swipes.
        if !String::from_utf16_lossy(&class[..length.max(0) as usize]).starts_with("Chrome_") {
            return None;
        }
        let hwnd = crate::host_window::native_handle(self, &window)?.as_ptr();
        if unsafe { ScreenToClient(hwnd, &mut at) } == 0 {
            return None;
        }
        let (x, y) = (f64::from(at.x), f64::from(at.y));
        let tab = self.bridge.lock().page_slots.get(&window)?.iter().find_map(|(tab, page)| {
            let inside = x >= page.x && x < page.x + page.width && y >= page.y && y < page.y + page.height;
            inside.then(|| tab.clone())
        })?;
        let asks = asks(&state.tab(tab.as_str())?.url);
        Some((window, tab, asks))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(points: &[(u32, f32, f32)]) -> Vec<Finger> {
        points.iter().map(|&(id, x, y)| Finger { id, x, y }).collect()
    }

    fn steps(reports: &[&[(u32, f32, f32)]]) -> Vec<Step> {
        let mut fingers = Fingers::default();
        reports.iter().map(|report| fingers.report(&at(report))).filter(|step| *step != Step::Nothing).collect()
    }

    #[test]
    fn two_fingers_sideways_are_a_swipe() {
        let swipe = steps(&[
            &[(1, 20.0, 30.0)],
            &[(1, 20.0, 30.0), (2, 40.0, 28.0)],
            &[(1, 21.0, 30.0), (2, 41.0, 28.0)],
            &[(1, 24.0, 30.5), (2, 44.0, 28.5)],
            &[(2, 50.0, 28.5), (1, 30.0, 30.5)],
            &[(1, 30.0, 30.5)],
            &[],
        ]);
        assert_eq!(swipe, [Step::Begins([4.0, 0.5]), Step::Moves([6.0, 0.0]), Step::Ends]);
    }

    #[test]
    fn scrolling_and_pinching_are_not() {
        assert!(steps(&[&[(1, 20.0, 30.0), (2, 40.0, 30.0)], &[(1, 21.0, 36.0), (2, 41.0, 36.0)], &[(1, 60.0, 36.0), (2, 80.0, 36.0)]]).is_empty());
        assert!(steps(&[&[(1, 30.0, 30.0), (2, 40.0, 30.0)], &[(1, 25.0, 30.0), (2, 46.0, 30.0)], &[(1, 20.0, 30.0), (2, 60.0, 30.0)]]).is_empty());
        assert!(steps(&[&[(1, 30.0, 30.0)], &[(1, 60.0, 30.0)], &[]]).is_empty(), "nor is moving the pointer");
    }

    #[test]
    fn a_third_finger_stops_it_until_all_are_up() {
        let mut fingers = Fingers::default();
        fingers.report(&at(&[(1, 20.0, 30.0), (2, 40.0, 30.0)]));
        assert!(matches!(fingers.report(&at(&[(1, 25.0, 30.0), (2, 45.0, 30.0)])), Step::Begins(_)));
        assert_eq!(fingers.report(&at(&[(1, 25.0, 30.0), (2, 45.0, 30.0), (3, 60.0, 30.0)])), Step::Stops);
        assert_eq!(fingers.report(&at(&[(1, 40.0, 30.0), (2, 60.0, 30.0)])), Step::Nothing);
        fingers.report(&[]);
        fingers.report(&at(&[(4, 60.0, 30.0), (5, 80.0, 30.0)]));
        assert_eq!(fingers.report(&at(&[(4, 55.0, 30.0), (5, 75.0, 30.0)])), Step::Begins([-5.0, 0.0]));
    }
}
