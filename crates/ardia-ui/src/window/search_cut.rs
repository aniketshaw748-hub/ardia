//! From the start page to the result with nothing in between.
//!
//! When a search is sent from the start page, its box glides to where the results page has its own box while the page loads unseen
//! below. Once the page has painted, it says exactly where its box is and how it looks; ours lands on it and the cover fades. Any
//! other page opened from the start page is covered the same way, without the glide, so its first, still empty (white) frame is
//! never seen.
//!
//! The cover is drawn above the page on a surface of its own (`Deferred::beyond_window`), takes no input, and always goes: when the
//! page has painted, when the tab is left, or after [`PATIENCE`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use ardia_state::TabId;
use gpui::{AnyElement, Hsla, IntoElement, ParentElement, Rgba, Styled, deferred, div, prelude::*};
use serde_json::Value;

use crate::primitives::icons::{Icon, icon};
use crate::scale::px;
use crate::window::chrome::Chrome;
use crate::window::layout::Rect;
use crate::window::place_at::PlaceAt;

const GLIDE: Duration = Duration::from_millis(420);
/// The glide has as good as arrived (99 %) at this share of its time: the page may show from here on.
const NEARLY: f32 = 0.68;
const LAND: Duration = Duration::from_millis(110);
const FADE: Duration = Duration::from_millis(170);
const LEAVE: Duration = Duration::from_millis(140);
/// A page that has not painted by then is shown as it is.
pub const PATIENCE: Duration = Duration::from_secs(8);
/// How often the page is asked whether it has painted.
pub const ASK_EVERY: Duration = Duration::from_millis(24);
/// A results page paints its top bar first. It gets this much longer to bring results.
const FILL: Duration = Duration::from_millis(900);
/// A page this late gets the box breathing, so that the wait does not look like a hang.
const STILL: Duration = Duration::from_millis(550);
const BREATH: f32 = 1.5;
const TEXT_LEFT: f32 = 50.0;
const ICON_LEFT: f32 = 21.0;
const ICON_SIZE: f32 = 18.0;

/// A search box: where it is in the page, how round, and how it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SearchBox {
    pub place: Rect,
    pub round: f32,
    pub fill: Hsla,
    pub ink: Hsla,
    pub font: f32,
    pub text_x: f32,
    /// The middle of the line of text.
    pub text_y: f32,
}

/// What a page says about itself once it has painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FirstLook {
    pub ground: Hsla,
    pub field: Option<SearchBox>,
    /// There is more on it than a top bar.
    pub full: bool,
}

fn css_color(text: &str) -> Option<Hsla> {
    let inner = text.strip_prefix("rgba(").or_else(|| text.strip_prefix("rgb("))?;
    let mut parts = inner.trim_end_matches(')').split([',', ' ', '/']).filter(|p| !p.is_empty());
    let mut channel = || parts.next()?.parse::<f32>().ok();
    let (r, g, b) = (channel()?, channel()?, channel()?);
    let a = channel().unwrap_or(1.0);
    Some(Rgba { r: r / 255.0, g: g / 255.0, b: b / 255.0, a }.into())
}

impl FirstLook {
    /// Reads the page's answer (`first_look.js`). `None` until a web page has painted. `width` is the page's in points.
    pub fn read(answer: &Value, width: f32) -> Option<FirstLook> {
        let at = answer.get("at")?.as_str()?;
        if !answer.get("painted")?.as_bool()? || at.starts_with("about:") {
            return None;
        }
        let wide = answer.get("wide")?.as_f64()? as f32;
        let k = if wide > 0.0 { width / wide } else { 1.0 };
        let color = |from: &Value, key: &str| css_color(from.get(key)?.as_str()?);
        let white = gpui::white();
        let ground = color(answer, "page").filter(|c| c.a > 0.5).unwrap_or(white);
        let field = answer.get("box").filter(|b| b.is_object()).and_then(|b| {
            let n = |key: &str| Some(b.get(key)?.as_f64()? as f32 * k);
            let place = Rect::new(n("x")?, n("y")?, n("w")?, n("h")?);
            let fill = color(b, "fill").unwrap_or(ground);
            let readable = if fill.l > 0.5 { gpui::black() } else { white };
            Some(SearchBox {
                place,
                round: n("round")?,
                fill,
                // Some pages draw their text a second time and make the field's own see-through.
                ink: color(b, "ink").filter(|c| c.a > 0.5).unwrap_or(readable),
                font: n("font")?,
                text_x: n("text")?,
                text_y: n("line")?,
            })
        });
        let full = answer.get("full").and_then(Value::as_bool).unwrap_or(true);
        Some(FirstLook { ground, field, full })
    }
}

thread_local! {
    /// How each search engine's results looked last time, by host: where the glide goes before the page can say.
    static SEEN: RefCell<HashMap<String, FirstLook>> = RefCell::new(HashMap::new());
}

fn hex(color: u32) -> Hsla {
    gpui::rgb(color).into()
}

/// How the common engines' results looked when this was written, signed out, 1536 points wide.
fn known(host: &str, dark: bool) -> FirstLook {
    let look = |ground, x, y, w, h, fill, ink, text_x, text_y| FirstLook {
        full: true,
        ground: hex(ground),
        field: Some(SearchBox {
            place: Rect::new(x, y, w, h),
            round: h / 2.0,
            fill: hex(fill),
            ink: hex(ink),
            font: 16.0,
            text_x,
            text_y,
        }),
    };
    let host = host.trim_start_matches("www.");
    if host.starts_with("google.") {
        if dark {
            look(0x22242A, 198.0, 26.0, 861.0, 51.6, 0x363840, 0xE8EAF2, 218.8, 51.8)
        } else {
            look(0xFFFFFF, 198.0, 26.0, 861.0, 51.6, 0xFFFFFF, 0x1F1F1F, 218.8, 51.8)
        }
    } else if host == "search.brave.com" && dark {
        look(0x1C1C1D, 179.0, 24.0, 672.0, 52.0, 0x39393B, 0xFFFFFF, 203.0, 50.0)
    } else if host == "duckduckgo.com" && dark {
        look(0x181818, 153.0, 21.0, 684.0, 40.0, 0x333333, 0xFFFFFF, 167.0, 41.0)
    } else if dark {
        look(0x1C1C1C, 170.0, 24.0, 690.0, 48.0, 0x343434, 0xFFFFFF, 192.0, 48.0)
    } else {
        look(0xFFFFFF, 170.0, 24.0, 690.0, 48.0, 0xFFFFFF, 0x1F1F1F, 192.0, 48.0)
    }
}

pub fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let pair = (bytes[at] == b'%').then(|| text.get(at + 1..at + 3)).flatten();
        match (bytes[at], pair.and_then(|pair| u8::from_str_radix(pair, 16).ok())) {
            (_, Some(byte)) => {
                out.push(byte);
                at += 2;
            }
            (b'+', _) => out.push(b' '),
            (byte, _) => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The words a results page's address searches for, if `url` is one of `template`'s ("https://…/search?q=%s").
pub fn searched_words(url: &str, template: &str) -> Option<String> {
    if host_of(url) != host_of(template) {
        return None;
    }
    let query = template.split_once('?')?.1;
    let key = query.split('&').find_map(|part| {
        let (key, value) = part.split_once('=')?;
        (value.contains("%s") || value.contains("{searchTerms}")).then_some(key)
    })?;
    let words = url.split_once('?')?.1.split(['&', '#']).find_map(|part| {
        let (name, value) = part.split_once('=')?;
        (name == key).then(|| decoded(value))
    })?;
    (!words.trim().is_empty()).then_some(words)
}

#[derive(Clone)]
pub struct SearchCut {
    pub tab: TabId,
    host: String,
    /// What was searched for; `None` for any other page.
    words: Option<String>,
    from: Rect,
    /// Whether the start page's picture leaves with it.
    pub from_start_page: bool,
    started: Instant,
    bare_since: Option<Instant>,
    look: Option<(FirstLook, Instant)>,
    fading: Option<Instant>,
}

fn share(since: Instant, now: Instant, length: Duration) -> f32 {
    (now.saturating_duration_since(since).as_secs_f32() / length.as_secs_f32()).min(1.0)
}

fn glide(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(4)
}

fn soft(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::new(mix(a.x, b.x, t), mix(a.y, b.y, t), mix(a.w, b.w, t), mix(a.h, b.h, t))
}

fn mix_color(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    Rgba { r: mix(a.r, b.r, t), g: mix(a.g, b.g, t), b: mix(a.b, b.b, t), a: mix(a.a, b.a, t) }.into()
}

fn mix_box(a: SearchBox, b: SearchBox, t: f32) -> SearchBox {
    SearchBox {
        place: mix_rect(a.place, b.place, t),
        round: mix(a.round, b.round, t),
        fill: mix_color(a.fill, b.fill, t),
        ink: mix_color(a.ink, b.ink, t),
        font: mix(a.font, b.font, t),
        text_x: mix(a.text_x, b.text_x, t),
        text_y: mix(a.text_y, b.text_y, t),
    }
}

impl SearchCut {
    /// `from` is the start page's box, in the page's coordinates.
    pub fn new(tab: TabId, url: &str, words: Option<String>, from: Rect, now: Instant) -> Self {
        SearchCut {
            tab,
            host: host_of(url).to_owned(),
            words,
            from,
            from_start_page: true,
            started: now,
            bare_since: None,
            look: None,
            fading: None,
        }
    }

    /// The page has painted.
    pub fn painted(&mut self, look: FirstLook, now: Instant) {
        if self.words.is_some() && !look.full {
            let since = *self.bare_since.get_or_insert(now);
            if now.saturating_duration_since(since) < FILL {
                return;
            }
        }
        if self.look.is_none() {
            if self.words.is_some() && look.field.is_some() {
                SEEN.with_borrow_mut(|seen| seen.insert(self.host.clone(), look));
            }
            self.look = Some((look, now));
        }
    }

    pub fn has_painted(&self) -> bool {
        self.look.is_some()
    }

    fn arrived(&self, now: Instant) -> bool {
        self.words.is_none() || share(self.started, now, GLIDE) >= NEARLY
    }

    /// Moves the cut on; `false` once it is over.
    pub fn step(&mut self, now: Instant) -> bool {
        let landed = self.look.is_some_and(|(_, at)| share(at, now, LAND) >= 0.6) && self.arrived(now);
        let late = now.saturating_duration_since(self.started) >= PATIENCE;
        if self.fading.is_none() && (landed || late) {
            self.fading = Some(now);
        }
        self.fading.is_none_or(|at| share(at, now, FADE) < 1.0)
    }

    /// Any other page that has just opened in front: covered until it has painted.
    pub fn plain(tab: TabId, url: &str, now: Instant) -> Self {
        SearchCut {
            from_start_page: false,
            ..Self::new(tab, url, None, Rect::new(0.0, 0.0, 0.0, 0.0), now)
        }
    }

    fn breath(&self, now: Instant) -> f32 {
        let waited = now.saturating_duration_since(self.started);
        if self.look.is_some() || waited < STILL {
            return 0.0;
        }
        let turn = (waited - STILL).as_secs_f32() / BREATH * std::f32::consts::TAU;
        (1.0 - turn.cos()) / 2.0
    }

    /// Whether something in it moves, so that it needs the next frame.
    pub fn moving(&self, now: Instant) -> bool {
        self.fading.is_some() || self.look.is_some() || self.words.is_some()
            || share(self.started, now, LEAVE) < 1.0
    }

    fn goal(&self, dark: bool, now: Instant) -> Option<FirstLook> {
        let guess = SEEN
            .with_borrow(|seen| seen.get(&self.host).copied())
            .unwrap_or_else(|| known(&self.host, dark));
        let Some((look, at)) = self.look else { return self.words.is_some().then_some(guess) };
        if self.words.is_none() {
            return Some(look);
        }
        let t = soft(share(at, now, LAND));
        Some(FirstLook {
            full: look.full,
            ground: mix_color(guess.ground, look.ground, t),
            field: match (guess.field, look.field) {
                (Some(a), Some(b)) => Some(mix_box(a, b, t)),
                (a, b) => b.or(a),
            },
        })
    }
}

/// The cover over `page`. `mark` is the start page's picture, which leaves first.
pub fn layer(c: &Chrome, page: Rect, cut: &SearchCut, mark: AnyElement, now: Instant) -> AnyElement {
    let p = c.p;
    let own_ground = Hsla { a: 1.0, ..p.card };
    let goal = cut.goal(p.dark, now);
    let t = glide(share(cut.started, now, GLIDE));
    let leaving = 1.0 - soft(share(cut.started, now, LEAVE));
    let shown = 1.0 - cut.fading.map_or(0.0, |at| soft(share(at, now, FADE)));
    let blend = match cut.look {
        Some((_, at)) if cut.words.is_none() => soft(share(at, now, LAND)),
        _ => t,
    };
    let ground = goal.map_or(own_ground, |goal| mix_color(own_ground, goal.ground, blend));
    let start = SearchBox {
        place: cut.from,
        round: crate::omnibox::view::HERO_RADIUS,
        fill: Hsla { a: 1.0, ..p.ntp_bar },
        ink: p.command_text,
        font: crate::omnibox::view::field_font(crate::omnibox::frame::Variant::Hero),
        text_x: cut.from.x + TEXT_LEFT,
        text_y: cut.from.y + crate::omnibox::view::HERO_ROW / 2.0 - 1.0,
    };
    let field = cut.words.as_ref().map(|words| {
        let at = goal.and_then(|goal| goal.field).map_or(start, |end| mix_box(start, end, t));
        let line = at.font * 1.6;
        let place = Rect::new(at.place.x, at.place.y, at.place.w, at.place.h);
        div()
            .place_at(place)
            .rounded(px(at.round.min(place.h / 2.0)))
            .bg(mix_color(at.fill, Hsla { a: 1.0, ..at.ink }, 0.05 * cut.breath(now)))
            .border_1()
            .border_color(p.ntp_bar_border.opacity(1.0 - t))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .left(px(ICON_LEFT))
                    .top(px(start.text_y - cut.from.y - ICON_SIZE / 2.0))
                    .opacity(leaving)
                    .child(icon(Icon::Search, ICON_SIZE, p.icon)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(at.text_x - place.x))
                    .top(px(at.text_y - place.y - line / 2.0))
                    .w(px((place.w - (at.text_x - place.x) - 24.0).max(0.0)))
                    .h(px(line))
                    .line_height(px(line))
                    .text_size(px(at.font))
                    .text_color(at.ink)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(words.clone()),
            )
    });
    deferred(
        div()
            .debug_selector(|| "search-cut".into())
            .place_at(page)
            .overflow_hidden()
            .opacity(shown)
            .bg(ground)
            .when(leaving > 0.0, |this| {
                this.child(div().absolute().inset_0().opacity(leaving).child(mark))
            })
            .children(field),
    )
    .beyond_window()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const GOOGLE: &str = "https://www.google.com/search?q=%s";

    fn answer() -> Value {
        json!({"at": "https://www.google.com/search?q=a", "painted": true, "wide": 1536, "page": "rgb(34, 36, 42)",
               "box": {"x": 198, "y": 26, "w": 861, "h": 51.6, "round": 25.8, "fill": "rgb(54, 56, 64)", "ink": "rgba(0, 0, 0, 0)",
                       "font": 16, "text": 218.8, "line": 51.8}})
    }

    #[test]
    fn a_results_address_gives_its_words() {
        let words = |url| searched_words(url, GOOGLE);
        assert_eq!(words("https://www.google.com/search?q=whats+op%C3%A9ra%2B&x=1").as_deref(), Some("whats opéra+"));
        assert_eq!(words("https://www.google.com/maps"), None);
        assert_eq!(words("https://example.com/search?q=a"), None);
        assert_eq!(decoded("100%"), "100%");
    }

    #[test]
    fn a_page_answers_once_it_has_painted() {
        let look = FirstLook::read(&answer(), 768.0).unwrap();
        let field = look.field.unwrap();
        assert_eq!(field.place, Rect::new(99.0, 13.0, 430.5, 25.8), "in points of the page as drawn");
        assert_eq!(field.ink, gpui::white(), "a field that hides its own text still gets readable ink");
        let mut early = answer();
        early["painted"] = json!(false);
        assert_eq!(FirstLook::read(&early, 768.0), None);
        let mut blank = answer();
        blank["at"] = json!("about:blank");
        assert_eq!(FirstLook::read(&blank, 768.0), None);
    }

    #[test]
    fn it_glides_waits_for_the_page_and_goes() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let url = "https://www.google.com/search?q=a";
        let from = Rect::new(440.0, 370.0, 650.0, 230.0);
        let mut cut = SearchCut::new(TabId::new("t"), url, Some("a".into()), from, start);
        assert!(cut.step(ms(100)) && cut.moving(ms(100)));
        assert!(cut.step(ms(2000)) && cut.breath(ms(1300)) > 0.9, "a slow page gets the box breathing");
        let mut bar = answer();
        bar["full"] = json!(false);
        cut.painted(FirstLook::read(&bar, 1536.0).unwrap(), ms(1900));
        assert!(!cut.has_painted(), "a top bar alone is no result");
        cut.painted(FirstLook::read(&answer(), 1536.0).unwrap(), ms(2000));
        assert!(cut.step(ms(2010)) && cut.moving(ms(2010)));
        assert!(cut.step(ms(2080)) && cut.fading.is_some());
        assert!(!cut.step(ms(2080) + FADE));
        let mut fast = SearchCut::new(TabId::new("t"), url, Some("a".into()), from, start);
        fast.painted(FirstLook::read(&answer(), 1536.0).unwrap(), ms(40));
        fast.step(ms(200));
        assert!(fast.fading.is_none(), "a page that is there at once still lets the glide arrive");
        fast.step(ms(300));
        assert!(fast.fading.is_some());
        let mut never = SearchCut::new(TabId::new("t"), url, None, from, start);
        never.step(start + PATIENCE);
        assert!(!never.step(start + PATIENCE + FADE), "it never stays");
    }
}
