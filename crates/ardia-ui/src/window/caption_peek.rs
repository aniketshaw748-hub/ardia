//! Minimise, maximise and close, out of the way: they lie under the page. When the pointer rests in the top right corner, or touches
//! the top edge near it, the page's corner peels back (`peel.rs`) and uncovers them. The one under the pointer lights up whole. Over a
//! page, `pointer/corner.rs` in ardia-app passes the pointer on. The same place whether the sidebar is open, hidden or peeking
//! (ardia-browser/ardia#10579, #11541).
//!
//! All of it is shown above the page on a surface of its own (`Deferred::beyond_window`). Cutting a hole for it out of the page's
//! window on every frame, as other UI over a page does, takes Windows 25 to 90 ms a frame while the page is on screen.

use std::time::{Duration, Instant};

use ardia_state::shortcuts::Platform;
use gpui::{
    AnyElement, Context, DispatchPhase, Hsla, MouseButton, MouseExitEvent, MouseMoveEvent, MouseUpEvent,
    Window, canvas, deferred, div, prelude::*,
};

use crate::window::browser_window::BrowserWindowView;
use crate::primitives::a11y::Accessible;
use crate::primitives::icons::icon;
use crate::primitives::theme_bridge::hsla;
use crate::window::caption_buttons::{
    CaptionInk, CloseWith, Control, Spot, WindowFrame, act, captions, close_hover_fill,
    close_pressed_fill, closes_the_browser_window, press_caption,
};
use crate::window::chrome::Chrome;
use crate::window::layout::Rect;
use crate::window::motion::{Curve, Motion};
use crate::window::peel::{self, OPEN, Peel};
use crate::window::place_at::PlaceAt;

/// One section. They lie side by side, so a push into the corner is a press on close.
const PITCH: f32 = 44.0;
/// The icons are in the middle of this height.
const HEIGHT: f32 = 36.0;
const GLYPH: f32 = 13.0;
/// Windows rounds the corners of a window that is not maximised; what lies under the page follows its top right one.
const WINDOW_CORNER: f32 = 8.0;
/// Room for the curl and its shadow, beside the fold and below it.
const ROOM: [f32; 2] = [20.0, 44.0];
/// How much lighter than a menu it is on dark, so it stands out from a dark page.
const LIFT: f32 = 0.045;
/// The part of the top edge that brings them in. Over a page it is cut one point high, so nothing of the page is lost.
const TRIGGER_WIDTH: f32 = 300.0;
const TRIGGER_CUT: f32 = 1.0;
const TRIGGER_HEIGHT: f32 = 3.0;
const REACH: f32 = 14.0;
const GROW: Duration = Duration::from_millis(340);
const SHRINK: Duration = Duration::from_millis(220);
const LINGER: Duration = Duration::from_millis(350);

/// Layouts whose window buttons are drawn here instead of in the sidebar or on a plate over the page.
pub fn drawn_here(platform: Platform, spot: Spot) -> bool {
    platform == Platform::Windows && matches!(spot, Spot::ArcSidebar | Spot::Bare)
}

fn at_rest(width: f32, count: usize) -> Rect {
    let wide = count as f32 * PITCH;
    Rect::new(width - wide, 0.0, wide, HEIGHT)
}

/// The corner that brings them in, in points of the window: where the icons will be.
pub fn corner_size() -> (f32, f32) {
    let zoom = crate::scale::current();
    (3.0 * PITCH * zoom, HEIGHT * zoom)
}

/// The section at a point, counted from the side, when the corner is open.
fn section_at(x: f32, y: f32, width: f32, count: usize) -> Option<usize> {
    let at = [width - x, y];
    let free = at[0] >= 0.0 && y >= 0.0 && count > 0 && Peel::new(1.0).past_fold(at) < 0.0;
    free.then(|| ((at[0] / PITCH) as usize).min(count - 1))
}

/// The device pixel at or left of `x`.
fn on_pixel(x: f32, dpi: f32) -> f32 {
    (x * dpi + 0.01).floor() / dpi
}

/// How much of an icon shows, with its middle this far past the fold: the curl uncovers it.
fn uncovered(past_fold: f32) -> f32 {
    ((2.0 - past_fold) / 8.0).clamp(0.0, 1.0)
}

/// Whether the pointer is where the buttons should be out.
fn wants_out(out: bool, x: f32, y: f32, width: f32) -> bool {
    let pill = at_rest(width, 3);
    if out {
        x >= width - OPEN[0] - REACH && y < OPEN[1] + REACH
    } else {
        x >= pill.x && y < pill.bottom() || x >= width - TRIGGER_WIDTH && y < TRIGGER_HEIGHT
    }
}

pub(crate) struct CaptionPeek {
    motion: Motion,
    over: bool,
    close: Option<gpui::Task<()>>,
    /// The section under the pointer, counted from the side, and whether it is held down.
    lit: Option<usize>,
    held: bool,
    /// The page's colour in the corner, as the page said it.
    sheet: Option<Hsla>,
}

impl Default for CaptionPeek {
    fn default() -> Self {
        Self {
            motion: Motion::rest(0.0),
            over: false,
            close: None,
            lit: None,
            held: false,
            sheet: None,
        }
    }
}

impl CaptionPeek {
    pub(crate) fn running(&self, now: Instant) -> bool {
        self.motion.running(now)
    }

    fn out(&self) -> bool {
        self.motion.target() > 0.5
    }
}

impl BrowserWindowView {
    fn move_captions(&mut self, out: bool, cx: &mut Context<Self>) {
        let now = crate::sidebar::motion_clock::now();
        let time = if self.reduce_motion(cx) {
            Duration::ZERO
        } else {
            if out { GROW } else { SHRINK }
        };
        let to = if out { 1.0 } else { 0.0 };
        self.captions.motion.go(to, time, Curve::Linear, now);
        cx.notify();
    }

    fn captions_over(&mut self, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.captions.over = over;
        if over {
            self.captions.close = None;
            if !self.captions.out() {
                self.ask_sheet_color(cx);
                self.move_captions(true, cx);
            }
        } else if self.captions.out() && self.captions.close.is_none() {
            self.close_captions_later(window, cx);
        }
    }

    /// The back of the page has the page's colour. It answers within a frame or two.
    fn ask_sheet_color(&mut self, cx: &mut Context<Self>) {
        self.captions.sheet = None;
        let Some(tab) = self.active_tab().map(|tab| tab.id.clone()) else {
            return;
        };
        let answer = self.host.first_look(tab);
        cx.spawn(async move |view, cx| {
            let answer = answer.await.ok().flatten();
            let color = answer.as_ref().and_then(|look| {
                let said = look.get("corner")?.as_str()?;
                // A page that sets no colour is white.
                crate::window::search_cut::css_color(said).or(Some(gpui::white()))
            });
            let _ = view.update(cx, |view, cx| {
                view.captions.sheet = color;
                cx.notify();
            });
        })
        .detach();
    }

    fn close_captions_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.captions.close = Some(cx.spawn_in(window, async move |view, cx| {
            cx.background_executor().timer(LINGER).await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.captions.close = None;
                if view.captions.over {
                    return;
                }
                // Going from one button to the next can look like leaving the window. If the pointer rests on them, look again.
                let (x, y) = crate::scale::logical_point(window.mouse_position());
                let width = f32::from(window.viewport_size().width) / crate::scale::current();
                let resting = window.is_window_hovered() && section_at(x, y, width, 3).is_some();
                if resting {
                    view.close_captions_later(window, cx);
                } else {
                    view.move_captions(false, cx);
                }
            });
        }));
    }
}

pub(crate) fn window_buttons(
    c: &Chrome,
    platform: Platform,
    maximized: bool,
    frame: WindowFrame,
    captions_now: (&CaptionPeek, Instant),
    dpi: f32,
    cx: &Context<BrowserWindowView>,
) -> Vec<AnyElement> {
    let layout = c.layout;
    if !drawn_here(platform, Spot::of(layout)) || frame.full_screen || layout.page_full_screen {
        return Vec::new();
    }
    let (peek, now) = captions_now;
    let shown = peek.motion.value(now);
    let width = layout.width;
    let controls = captions(platform, maximized, frame);
    let count = controls.len();
    let moved = cx.listener(move |view, event: &MouseMoveEvent, window, cx| {
        let (x, y) = crate::scale::logical_point(event.position);
        let over = wants_out(view.captions.out(), x, y, width);
        if over != view.captions.over || (over && !view.captions.out()) {
            view.captions_over(over, window, cx);
        }
        let lit = section_at(x, y, width, count).filter(|_| view.captions.out());
        if lit != view.captions.lit {
            view.captions.lit = lit;
            cx.notify();
        }
    });
    let released = cx.listener(|view, _: &MouseUpEvent, _, cx| {
        if std::mem::take(&mut view.captions.held) {
            cx.notify();
        }
    });
    let left = cx.listener(|view, _: &MouseExitEvent, window, cx| {
        if view.captions.lit.take().is_some() {
            cx.notify();
        }
        if view.captions.over {
            view.captions_over(false, window, cx);
        }
    });
    let watch = canvas(
        |_, _, _| {},
        move |_, _, window: &mut Window, _| {
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    moved(event, window, cx);
                }
            });
            window.on_mouse_event(move |event: &MouseExitEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    left(event, window, cx);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    released(event, window, cx);
                }
            });
        },
    )
    .absolute()
    .size_full()
    .into_any_element();
    let trigger = div()
        .debug_selector(|| "caption-trigger".into())
        .place_at(Rect::new(width - TRIGGER_WIDTH, 0.0, TRIGGER_WIDTH, TRIGGER_CUT))
        .child(crate::content::web_slot::page_hole(0.0))
        .into_any_element();
    let mut drawn = vec![watch, trigger];
    if shown <= 0.0 {
        return drawn;
    }
    let peel = Peel::new(shown);
    let ink = CaptionInk::of_palette(c.p);
    let corner = if maximized { 0.0 } else { WINDOW_CORNER };
    // Sizes are rounded to device pixels, so what ends at the window's edge has to start on one, or it stops a pixel short of it.
    let surface_x = on_pixel(width - OPEN[0] - ROOM[0], dpi);
    let surface = Rect::new(surface_x, 0.0, width - surface_x, OPEN[1] + ROOM[1]);
    let plate: Hsla = c.p.popover_fill.opacity(1.0 / c.p.popover_fill.a.max(0.01));
    let lift = if c.p.dark { LIFT } else { 0.0 };
    let close_with = closes_the_browser_window(c);
    let lit = peek.lit.filter(|_| peek.out());
    let lit_fill = lit.map(|section| {
        let close = controls.get(count - 1 - section) == Some(&Control::Close);
        match (close, peek.held) {
            (true, false) => close_hover_fill(),
            (true, true) => close_pressed_fill(),
            (false, false) => ink.hover,
            (false, true) => ink.pressed,
        }
    });
    let under = canvas(
        |_, _, _| {},
        move |bounds, _, window: &mut Window, _| {
            peel::paint_shadow(peel, bounds, window);
            let all = peel.uncovered(0.0, OPEN[0], corner);
            peel::fill(&all, plate, bounds, window);
            peel::fill(&all, gpui::white().opacity(lift), bounds, window);
            if let Some((section, color)) = lit.zip(lit_fill) {
                let from = section as f32 * PITCH;
                // The last one goes on to where the fold meets the top edge.
                let to = if section + 1 == count { OPEN[0] } else { from + PITCH };
                peel::fill(&peel.uncovered(from, to, corner), color, bounds, window);
            }
        },
    )
    .absolute()
    .inset_0();
    // Until the page has said it, and for pages of our own: as light as the browser is.
    let own = if c.p.dark { gpui::rgb(0x1a1a1c) } else { gpui::rgb(0xffffff) };
    let sheet = peek.sheet.map_or(own, gpui::Rgba::from);
    let over = canvas(
        |_, _, _| {},
        move |bounds, _, window: &mut Window, _| {
            if !peel.is_shut() {
                peel::paint_curl(peel, sheet, bounds, window);
            }
        },
    )
    .absolute()
    .inset_0();
    let buttons = controls.into_iter().enumerate().map(|(index, control)| {
        let from_side = count - 1 - index;
        let middle = (from_side as f32 + 0.5) * PITCH;
        let left = surface.w - (from_side + 1) as f32 * PITCH;
        let shows = uncovered(peel.past_fold([middle, HEIGHT / 2.0]));
        // As far down as the fold is in the middle of the section: below that is the page's.
        let high = OPEN[1] * (1.0 - middle / OPEN[0]);
        let color = if control == Control::Close && lit == Some(from_side) {
            hsla(ardia_theme::RgbaColor::WHITE)
        } else {
            ink.icon
        };
        panel_button(control, Rect::new(left, 0.0, PITCH, high), std::rc::Rc::clone(&close_with))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _, _, cx| {
                    view.captions.held = true;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .place_at(Rect::new(0.0, 0.0, PITCH, HEIGHT))
                    .opacity(shows)
                    .child(div().centred_overlay().child(icon(control.glyph(), GLYPH, color))),
            )
    });
    drawn.push(
        deferred(
            div()
                .debug_selector(|| "caption-panel".into())
                .place_at(surface)
                .overflow_hidden()
                // Nothing to see: it keeps the surface one size while the corner opens in it.
                .bg(gpui::black().opacity(0.001))
                .child(under)
                .children(buttons)
                .child(over),
        )
        .beyond_window()
        .into_any_element(),
    );
    drawn
}

/// One section: all that is uncovered of it takes the press.
fn panel_button(control: Control, cell: Rect, close_with: CloseWith) -> gpui::Stateful<gpui::Div> {
    let name = control.selector();
    let press_with = std::rc::Rc::clone(&close_with);
    // On a surface of its own it is not the window's frame to Windows, so the press is the app's.
    div()
        .id(name)
        .debug_selector(move || name.into())
        .place_at(cell)
        .a11y_button(control.label())
        .on_a11y_action(gpui::accesskit::Action::Click, move |_, window, cx| {
            press_caption(control, &press_with, window, cx)
        })
        .occlude()
        .on_click(move |_, window, cx| {
            ardia_telemetry::counts::count("window_buttons_pressed");
            act(control, &close_with, window, cx);
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_corner_and_the_top_edge_near_it_bring_them_in() {
        let width = 1536.0;
        assert!(wants_out(false, 1535.0, 0.0, width), "a slam into the corner");
        assert!(wants_out(false, 1240.0, 1.0, width));
        assert!(!wants_out(false, 1200.0, 0.0, width), "the rest of the top edge is the page's");
        assert!(wants_out(false, 1500.0, 12.0, width), "the corner itself");
        assert!(wants_out(false, 1400.0, 34.0, width), "all of where they will be");
        assert!(!wants_out(false, 1380.0, 12.0, width) && !wants_out(false, 1500.0, 40.0, width));
    }

    #[test]
    fn they_stay_while_the_pointer_is_near_them() {
        let width = 1536.0;
        assert!(wants_out(true, width - OPEN[0] + 5.0, OPEN[1] + 5.0, width));
        assert!(!wants_out(true, width - OPEN[0] - 60.0, 10.0, width));
        assert!(!wants_out(true, 1500.0, 200.0, width));
    }

    #[test]
    fn each_section_goes_down_to_the_fold() {
        let width = 1536.0;
        assert_eq!(section_at(1535.5, 0.2, width, 3), Some(0), "the very corner is close");
        assert_eq!(section_at(1514.0, 60.0, width, 3), Some(0));
        assert_eq!(section_at(1470.0, 18.0, width, 3), Some(1));
        assert_eq!(section_at(1426.0, 18.0, width, 3), Some(2));
        assert_eq!(section_at(1380.0, 3.0, width, 3), Some(2), "the last one goes on to the end of the fold");
        assert_eq!(section_at(1426.0, 50.0, width, 3), None, "the curl");
        assert_eq!(section_at(1300.0, 3.0, width, 3), None);
    }

    #[test]
    fn what_reaches_the_windows_edge_is_whole_pixels_wide() {
        for dpi in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for x in [1398.0, 1444.3, 1489.9] {
                let at = on_pixel(x, dpi);
                assert!(at <= x + 0.02 && x - at < 1.0 / dpi + 0.02);
                assert!(((at * dpi).round() - at * dpi).abs() < 1e-2, "{x} at {dpi}");
            }
        }
    }

    #[test]
    fn the_curl_uncovers_the_icon_nearest_the_side_first() {
        let shows = |shown: f32, middle: f32| uncovered(Peel::new(shown).past_fold([middle, 18.0]));
        assert!(shows(0.25, 22.0) > shows(0.25, 66.0) && shows(0.4, 66.0) > shows(0.4, 110.0));
        assert!([22.0, 66.0, 110.0].iter().all(|at| shows(0.0, *at) == 0.0 && shows(1.0, *at) == 1.0));
    }
}
