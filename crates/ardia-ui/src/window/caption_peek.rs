//! Minimise, maximise and close, out of the way: they rest above the window's top right corner and slide in when the pointer
//! touches the top edge there. The same place whether the sidebar is open, hidden or peeking (ardia-browser/ardia#10579, #11541).

use std::time::{Duration, Instant};

use ardia_state::shortcuts::Platform;
use gpui::{AnyElement, Context, DispatchPhase, MouseExitEvent, MouseMoveEvent, Window, canvas, div, prelude::*};

use crate::scale::px;
use crate::window::browser_window::BrowserWindowView;
use crate::window::caption_buttons::{
    CaptionInk, Metrics, Spot, WindowFrame, captions, closes_the_browser_window,
    inked_caption_button,
};
use crate::window::chrome::Chrome;
use crate::window::layout::Rect;
use crate::window::motion::{Curve, Motion};
use crate::window::place_at::PlaceAt;

const BUTTONS: Metrics = Metrics {
    button: 40.0,
    height: 30.0,
    pitch: 40.0,
    lead: 0.0,
    glyph: 12.0,
    radius: 15.0,
};
const PAD: f32 = 4.0;
const EDGE: f32 = 8.0;
/// The part of the top edge that brings them in. Over a page it is cut one point high, so nothing of the page is lost.
const TRIGGER_WIDTH: f32 = 300.0;
const TRIGGER_CUT: f32 = 1.0;
const TRIGGER_HEIGHT: f32 = 3.0;
const REACH: f32 = 24.0;
const MOVE: Duration = Duration::from_millis(160);
const LINGER: Duration = Duration::from_millis(350);

/// Layouts whose window buttons are drawn here instead of in the sidebar or on a plate over the page.
pub fn drawn_here(platform: Platform, spot: Spot) -> bool {
    platform == Platform::Windows && matches!(spot, Spot::ArcSidebar | Spot::Bare)
}

fn at_rest(width: f32, count: usize) -> Rect {
    let wide = count as f32 * BUTTONS.pitch + 2.0 * PAD;
    Rect::new(width - EDGE - wide, EDGE, wide, BUTTONS.height + 2.0 * PAD)
}

/// Whether the pointer is where the buttons should be out.
fn wants_out(out: bool, x: f32, y: f32, width: f32) -> bool {
    if out {
        let pill = at_rest(width, 3);
        x >= pill.x - REACH && y < pill.bottom() + REACH
    } else {
        x >= width - TRIGGER_WIDTH && y < TRIGGER_HEIGHT
    }
}

fn sliding_top(rest: Rect, shown: f32) -> f32 {
    rest.y - (rest.bottom() + 2.0) * (1.0 - shown)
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
    fn slide_captions(&mut self, out: bool, cx: &mut Context<Self>) {
        let now = crate::sidebar::motion_clock::now();
        let time = if self.reduce_motion(cx) {
            Duration::ZERO
        } else {
            MOVE
        };
        let to = if out { 1.0 } else { 0.0 };
        self.captions.motion.go(to, time, Curve::EaseOut, now);
        cx.notify();
    }

    fn captions_over(&mut self, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.captions.over = over;
        if over {
            self.captions.close = None;
            if !self.captions.out() {
                self.slide_captions(true, cx);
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
                    view.slide_captions(false, cx);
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
    let rest = at_rest(width, controls.len());
    let place = Rect::new(rest.x, sliding_top(rest, shown), rest.w, rest.h);
    let ink = CaptionInk::of_palette(c.p);
    drawn.push(
        div()
            .debug_selector(|| "caption-pill".into())
            .place_at(place)
            .rounded(px(rest.h / 2.0))
            .bg(c.p.popover_fill)
            .occlude()
            .child(crate::content::web_slot::page_hole(rest.h / 2.0))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(rest.h / 2.0))
                    .border_1()
                    .border_color(c.p.popover_border),
            )
            .children(controls.into_iter().enumerate().map(|(index, control)| {
                let center = [
                    PAD + BUTTONS.button / 2.0 + index as f32 * BUTTONS.pitch,
                    PAD + BUTTONS.height / 2.0,
                ];
                inked_caption_button(control, center, ink, BUTTONS, closes_the_browser_window(c))
            }))
            .into_any_element(),
    );
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_top_edge_near_the_corner_brings_them_in() {
        let width = 1536.0;
        assert!(wants_out(false, 1535.0, 0.0, width), "a slam into the corner");
        assert!(wants_out(false, 1240.0, 1.0, width));
        assert!(!wants_out(false, 1200.0, 0.0, width), "the rest of the top edge is the page's");
        assert!(!wants_out(false, 1500.0, 12.0, width), "so are the page's own corner buttons");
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
    fn hidden_they_are_wholly_above_the_window() {
        let rest = at_rest(1536.0, 3);
        assert!(sliding_top(rest, 0.0) + rest.h < 0.0);
        assert_eq!(sliding_top(rest, 1.0), EDGE);
        assert_eq!(rest.right(), 1536.0 - EDGE);
    }
}
