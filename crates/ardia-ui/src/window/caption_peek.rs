//! Minimise, maximise and close, out of the way: a panel that grows out of the window's right edge into the top corner when
//! the pointer is there, or touches the top edge near it. Three sections share the panel, and the one under the pointer lights up
//! whole. Over a page, `pointer/corner.rs` in ardia-app passes the pointer on. The same place whether the sidebar is open, hidden or peeking
//! (ardia-browser/ardia#10579, #11541).
//!
//! The panel is shown above the page on a surface of its own (`Deferred::beyond_window`). Cutting a hole for it out of the page's
//! window on every frame, as other UI over a page does, takes Windows 25 to 90 ms a frame while the page is on screen.

use std::time::{Duration, Instant};

use ardia_state::shortcuts::Platform;
use gpui::{
    AnyElement, Context, DispatchPhase, MouseButton, MouseExitEvent, MouseMoveEvent, Window, canvas,
    deferred, div, prelude::*,
};

use crate::scale::px;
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
use crate::window::place_at::PlaceAt;

/// One section. They fill the panel side by side, so a push into the corner is a press on close.
const PITCH: f32 = 46.0;
const HEIGHT: f32 = 36.0;
const CORNER: f32 = 12.0;
const GLYPH: f32 = 13.0;
/// Windows rounds the corners of a window that is not maximised; the panel follows its top right one.
const WINDOW_CORNER: f32 = 8.0;
/// Room around the panel on its surface, for the shadow and for growing a little too far.
const ROOM: f32 = 36.0;
/// The lines between the sections.
const LINE: f32 = 0.07;
/// How much lighter than a menu it is on dark, so it stands out from a dark page.
const LIFT: f32 = 0.045;
/// Where it comes out of the edge: a drop this high, level with the icons.
const DROP: f32 = 22.0;
/// The part of the top edge that brings them in. Over a page it is cut one point high, so nothing of the page is lost.
const TRIGGER_WIDTH: f32 = 300.0;
const TRIGGER_CUT: f32 = 1.0;
const TRIGGER_HEIGHT: f32 = 3.0;
const REACH: f32 = 24.0;
const GROW: Duration = Duration::from_millis(280);
const SHRINK: Duration = Duration::from_millis(160);
const LINGER: Duration = Duration::from_millis(350);

/// Layouts whose window buttons are drawn here instead of in the sidebar or on a plate over the page.
pub fn drawn_here(platform: Platform, spot: Spot) -> bool {
    platform == Platform::Windows && matches!(spot, Spot::ArcSidebar | Spot::Bare)
}

fn at_rest(width: f32, count: usize) -> Rect {
    let wide = count as f32 * PITCH;
    Rect::new(width - wide, 0.0, wide, HEIGHT)
}

/// The corner that brings them in, as large as the panel, in points of the window.
pub fn corner_size() -> (f32, f32) {
    let zoom = crate::scale::current();
    (3.0 * PITCH * zoom, HEIGHT * zoom)
}

fn part(shown: f32, from: f32, to: f32) -> f32 {
    let t = ((shown - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far it has grown out of the edge: a little too far, then back.
fn stretch(shown: f32) -> f32 {
    let t = shown.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.2 * t * t * t + 1.2 * t * t
}

/// The panel on its way: a drop out of the right edge that widens, then rises into the corner, with the radii of its corners from
/// the top left round. At the end only the lower left one is round.
fn grown(rest: Rect, shown: f32, window_corner: f32) -> (Rect, [f32; 4]) {
    let wide = rest.w * stretch(shown);
    let rise = part(shown, 0.1, 0.75);
    let between = |from: f32, to: f32| from + (to - from) * rise;
    let top = between((HEIGHT - DROP) / 2.0, 0.0);
    let bottom = between((HEIGHT + DROP) / 2.0, HEIGHT);
    let round = |radius: f32| radius.min(wide.max(0.0));
    (
        Rect::new(rest.right() - wide, top, wide, bottom - top),
        [
            round(between(DROP / 2.0, 0.0)),
            round(window_corner * part(shown, 0.6, 0.75)),
            0.0,
            round(between(DROP / 2.0, CORNER)),
        ],
    )
}

/// The device pixel at or left of `x`.
fn on_pixel(x: f32, dpi: f32) -> f32 {
    (x * dpi + 0.01).floor() / dpi
}

/// How much of an icon is there. The one nearest the edge comes first.
fn arrived(shown: f32, from_edge: usize) -> f32 {
    let start = 0.2 + 0.13 * from_edge as f32;
    part(shown, start, start + 0.45)
}

/// Whether the pointer is where the buttons should be out.
fn wants_out(out: bool, x: f32, y: f32, width: f32) -> bool {
    let pill = at_rest(width, 3);
    if out {
        x >= pill.x - REACH && y < pill.bottom() + REACH
    } else {
        x >= pill.x && y < pill.bottom() || x >= width - TRIGGER_WIDTH && y < TRIGGER_HEIGHT
    }
}

pub(crate) struct CaptionPeek {
    motion: Motion,
    over: bool,
    close: Option<gpui::Task<()>>,
}

impl Default for CaptionPeek {
    fn default() -> Self {
        Self {
            motion: Motion::rest(0.0),
            over: false,
            close: None,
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
                self.move_captions(true, cx);
            }
        } else if self.captions.out() && self.captions.close.is_none() {
            self.close_captions_later(window, cx);
        }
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
                let pill = at_rest(width, 3);
                let resting = window.is_window_hovered()
                    && x >= pill.x
                    && x < pill.right()
                    && y < pill.bottom();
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
    let moved = cx.listener(move |view, event: &MouseMoveEvent, window, cx| {
        let (x, y) = crate::scale::logical_point(event.position);
        let over = wants_out(view.captions.out(), x, y, width);
        if over != view.captions.over || (over && !view.captions.out()) {
            view.captions_over(over, window, cx);
        }
    });
    let left = cx.listener(|view, _: &MouseExitEvent, window, cx| {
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
    let controls = captions(platform, maximized, frame);
    let count = controls.len();
    let rest = at_rest(width, count);
    let ink = CaptionInk::of_palette(c.p);
    let corner = if maximized { 0.0 } else { WINDOW_CORNER };
    let (place, [top_left, top_right, bottom_right, bottom_left]) = grown(rest, shown, corner);
    // Sizes are rounded to device pixels, so what ends at the window's edge has to start on one, or it stops a pixel short of it.
    let from = |x: f32| on_pixel(x, dpi);
    let surface_x = from(rest.x - ROOM);
    let surface = Rect::new(surface_x, 0.0, rest.right() - surface_x, HEIGHT + ROOM);
    let place_x = from(place.x);
    let place = Rect::new(place_x - surface_x, place.y, rest.right() - place_x, place.h);
    let shaped = |this: gpui::Div| {
        this.rounded_tl(px(top_left))
            .rounded_tr(px(top_right))
            .rounded_br(px(bottom_right))
            .rounded_bl(px(bottom_left))
    };
    let shadow = |y: f32, blur: f32, strength: f32| {
        crate::primitives::controls::shadow(gpui::black().opacity(strength * shown), y, blur)
    };
    let panel = shaped(div())
        .debug_selector(|| "caption-panel".into())
        .place_at(place)
        .bg(c.p.popover_fill.opacity(1.0 / c.p.popover_fill.a.max(0.01)))
        .shadow(vec![shadow(2.0, 6.0, 0.18), shadow(8.0, 22.0, 0.30)])
        .occlude()
        .child(crate::content::web_slot::page_hole(CORNER))
        .child(
            shaped(div())
                .absolute()
                .inset_0()
                .when(c.p.dark, |this| this.bg(gpui::white().opacity(LIFT)))
                .border_1()
                .border_color(c.p.popover_border.opacity(0.6)),
        );
    let buttons = controls.into_iter().enumerate().map(|(index, control)| {
        let there = arrived(shown, count - 1 - index);
        let (first, last) = (index == 0, index + 1 == count);
        let left = rest.x + index as f32 * PITCH;
        // The panel grows a little too far; its first section goes along.
        let x = if first { place_x.min(from(left)) } else { from(left) };
        let right = if last { rest.right() } else { from(left + PITCH) };
        let section = Section {
            cell: Rect::new(x - surface_x, 0.0, right - x, HEIGHT),
            icon: left - x + (1.0 - there) * PITCH / 2.0,
            there,
            // Until the panel has its shape, a section would stick out of it.
            lit: part(shown, 0.75, 0.95),
            corners: [
                if last { top_right } else { 0.0 },
                if first { bottom_left } else { 0.0 },
            ],
            line: !first,
        };
        panel_button(control, section, ink, closes_the_browser_window(c))
    });
    drawn.push(
        deferred(
            div()
                .place_at(surface)
                .overflow_hidden()
                // Nothing to see: it keeps the surface one size while the panel grows in it.
                .bg(gpui::black().opacity(0.001))
                .child(panel)
                .children(buttons),
        )
        .beyond_window()
        .into_any_element(),
    );
    drawn
}

struct Section {
    cell: Rect,
    /// Where the icon's place starts in the cell; it slides in from the right.
    icon: f32,
    there: f32,
    lit: f32,
    /// Top right and bottom left.
    corners: [f32; 2],
    line: bool,
}

/// One section of the panel: all of it takes the press, and all of it lights up.
fn panel_button(
    control: Control,
    section: Section,
    ink: CaptionInk,
    close_with: CloseWith,
) -> gpui::Stateful<gpui::Div> {
    let name = control.selector();
    let close = control == Control::Close;
    let (hover, pressed) = if close {
        (close_hover_fill(), close_pressed_fill())
    } else {
        (ink.hover, ink.pressed)
    };
    let lit = if close {
        hsla(ardia_theme::RgbaColor::WHITE)
    } else {
        ink.icon
    };
    let [top_right, bottom_left] = section.corners;
    let place = Rect::new(section.icon, 0.0, PITCH, HEIGHT);
    let press_with = std::rc::Rc::clone(&close_with);
    let button = div()
        .id(name)
        .debug_selector(move || name.into())
        .place_at(section.cell)
        .group(name)
        .a11y_button(control.label())
        .on_a11y_action(gpui::accesskit::Action::Click, move |_, window, cx| {
            press_caption(control, &press_with, window, cx)
        })
        .occlude();
    // On a surface of its own it is not the window's frame to Windows, so the press is the app's.
    let button = button
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            ardia_telemetry::counts::count("window_buttons_pressed");
            act(control, &close_with, window, cx);
        });
    let fill = div()
        .id("fill")
        .absolute()
        .inset_0()
        .rounded_tr(px(top_right))
        .rounded_bl(px(bottom_left))
        .opacity(section.lit)
        .group_hover(name, move |style| style.bg(hover))
        .group_active(name, move |style| style.bg(pressed));
    let line = section.line.then(|| {
        div()
            .absolute()
            .left_0()
            .top_0()
            .h_full()
            .w(px(1.0))
            .bg(ink.icon.opacity(LINE * section.lit))
    });
    button.children(line).child(fill).child(
        div()
            .id("icons")
            .place_at(place)
            .opacity(section.there)
            .child(
                div()
                    .id("icon")
                    .centred_overlay()
                    .when(close, |this| {
                        this.group_hover(name, |style| style.opacity(0.0))
                            .group_active(name, |style| style.opacity(0.0))
                    })
                    .child(icon(control.glyph(), GLYPH, ink.icon)),
            )
            .when(close, |this| {
                this.child(
                    div()
                        .id("icon-lit")
                        .centred_overlay()
                        .opacity(0.0)
                        .group_hover(name, |style| style.opacity(1.0))
                        .group_active(name, |style| style.opacity(1.0))
                        .child(icon(control.glyph(), GLYPH, lit)),
                )
            }),
    )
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
        let pill = at_rest(width, 3);
        assert!(wants_out(true, pill.x + 5.0, pill.bottom() + 10.0, width));
        assert!(!wants_out(true, pill.x - 60.0, 10.0, width));
        assert!(!wants_out(true, 1500.0, 200.0, width));
    }

    #[test]
    fn it_grows_out_of_the_right_edge_and_ends_flush_in_the_corner() {
        let rest = at_rest(1536.0, 3);
        let (hidden, _) = grown(rest, 0.0, 8.0);
        assert!(hidden.w.abs() < 1e-3, "nothing of it is there");
        assert!(hidden.y > 0.0 && hidden.bottom() < HEIGHT, "it starts as a drop beside the icons");
        let (there, corners) = grown(rest, 1.0, 8.0);
        assert!((there.x - rest.x).abs() < 1e-3 && (there.w - rest.w).abs() < 1e-3);
        assert_eq!((there.y, there.bottom()), (0.0, HEIGHT));
        assert_eq!(corners, [0.0, 8.0, 0.0, CORNER], "round only at the lower left and the window's own corner");
        for step in 0..=20 {
            let (on_the_way, _) = grown(rest, step as f32 / 20.0, 0.0);
            assert!((on_the_way.right() - 1536.0).abs() < 1e-3, "it never leaves the edge");
            assert!(on_the_way.w < rest.w + ROOM, "nor its surface");
        }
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
    fn the_icons_follow_from_the_edge_and_all_arrive() {
        assert!(arrived(0.45, 0) > arrived(0.45, 1) && arrived(0.45, 1) > arrived(0.45, 2));
        assert!((0..3).all(|icon| arrived(0.0, icon) == 0.0 && arrived(1.0, icon) == 1.0));
    }
}
