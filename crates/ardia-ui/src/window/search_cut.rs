//! Getting into a page with nothing in between: the page is generated out of what was pressed.
//!
//! While a page loads, it is covered, and rings of dithered pixels leave the thing it comes from, in the shape of that thing. Once the
//! page has painted, it grows out of the same place through the same pixels until it is all there. What starts it:
//!
//! - a search from the start page: the rings leave its bar while it glides to where the results page has its own, and stay around it;
//!   the page says exactly where its bar is and how it looks (`first_look.js`), so that ours can go away on top of it unseen;
//! - an address typed there: the bar stays, rings leave it, and the page grows out of it;
//! - a tab in front that goes to another site: the cover spreads from the pressed link over the page it leaves, at once if the page said
//!   on the press where the link goes (`departure.js`), else from the pointer when the tab has the new address;
//! - a new page in front: covered from the start, so its first, still empty (white) frame is never seen.
//!
//! Pages within a site are left alone; Chromium changes those without a gap. The cover is drawn above the page on a surface of its own
//! (`Deferred::beyond_window`), takes no input, and always goes: when the page has painted, when the tab is left, when nothing comes of
//! it, or after [`PATIENCE`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use ardia_state::TabId;
use gpui::{
    AnyElement, Bounds, Hsla, IntoElement, ParentElement, Pixels, Rgba, Styled, Window, canvas,
    deferred, div, prelude::*,
};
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
const LEAVE: Duration = Duration::from_millis(140);
/// How long the cover takes to spread from a pressed link.
const SPREAD: Duration = Duration::from_millis(300);
/// How long the start page's box with an address takes to become a bar.
const FALL: Duration = Duration::from_millis(240);
/// How long the page takes to grow out of what it comes from.
const REVEAL: Duration = Duration::from_millis(680);
/// Without motion, the cover only fades.
const FADE: Duration = Duration::from_millis(170);
/// A results page paints its top bar first. It gets this much longer to bring results.
const FILL: Duration = Duration::from_millis(900);
/// A page that has not painted by then is shown as it is.
pub const PATIENCE: Duration = Duration::from_secs(8);
/// How often the page is asked whether it has painted.
pub const ASK_EVERY: Duration = Duration::from_millis(24);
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

pub(crate) fn css_color(text: &str) -> Option<Hsla> {
    let inner = text.strip_prefix("rgba(").or_else(|| text.strip_prefix("rgb("))?;
    let mut parts = inner.trim_end_matches(')').split([',', ' ', '/']).filter(|p| !p.is_empty());
    let mut channel = || parts.next()?.parse::<f32>().ok();
    let (r, g, b) = (channel()?, channel()?, channel()?);
    let a = channel().unwrap_or(1.0);
    Some(Rgba { r: r / 255.0, g: g / 255.0, b: b / 255.0, a }.into())
}

/// Points of the page as drawn for one of its own pixels.
fn point_size(answer: &Value, width: f32) -> Option<f32> {
    let wide = answer.get("wide")?.as_f64()? as f32;
    Some(if wide > 0.0 { width / wide } else { 1.0 })
}

/// Where the pressed link is, by `departure.js`'s answer, with a little air around it. `width` is the page's in points.
pub fn link_place(answer: &Value, width: f32) -> Option<Rect> {
    let k = point_size(answer, width)?;
    let at = answer.get("at")?.as_array()?;
    let n = |i: usize| Some(at.get(i)?.as_f64()? as f32 * k);
    let (x, y, w, h) = (n(0)?, n(1)?, n(2)?, n(3)?);
    // A link as big as a picture wall gives no shape to come out of.
    (w < width * 0.9 && h < 420.0).then(|| Rect::new(x - 12.0, y - 8.0, w + 24.0, h + 16.0))
}

/// The document an answer comes from.
pub fn born(answer: &Value) -> Option<f64> {
    answer.get("born")?.as_f64()
}

impl FirstLook {
    /// Reads the page's answer (`first_look.js`). `None` until a web page has painted. `width` is the page's in points.
    pub fn read(answer: &Value, width: f32) -> Option<FirstLook> {
        let at = answer.get("at")?.as_str()?;
        if !answer.get("painted")?.as_bool()? || at.starts_with("about:") {
            return None;
        }
        let k = point_size(answer, width)?;
        let color = |from: &Value, key: &str| css_color(from.get(key)?.as_str()?);
        let white = gpui::white();
        let ground = color(answer, "page").filter(|c| c.a > 0.5).unwrap_or(white);
        let field = answer.get("box").filter(|b| b.is_object()).and_then(|b| {
            let n = |key: &str| Some(b.get(key)?.as_f64()? as f32 * k);
            let fill = color(b, "fill").unwrap_or(ground);
            let readable = if fill.l > 0.5 { gpui::black() } else { white };
            Some(SearchBox {
                place: Rect::new(n("x")?, n("y")?, n("w")?, n("h")?),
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
    /// How each site looked last time: where the glide goes, and what colour the cover has, before the page can say.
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

/// Whether two addresses belong to different sites, as far as their last two names say.
pub fn other_site(from: &str, to: &str) -> bool {
    let site = |url| {
        let host: &str = host_of(url).split(':').next().unwrap_or_default();
        let mut names: Vec<&str> = host.rsplit('.').take(2).collect();
        names.reverse();
        names.join(".")
    };
    let web = |url: &str| url.starts_with("http://") || url.starts_with("https://");
    web(from) && web(to) && site(from) != site(to)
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

#[derive(Clone, Debug, PartialEq)]
enum From {
    /// The start page's box, with the words searched for.
    Search { bar: Rect, words: String },
    /// The start page's box, with an address.
    Address { bar: Rect, text: String },
    /// A link in the page that the same tab leaves, whose document this is.
    Link { at: Rect, leaves: Option<f64> },
    /// Nothing to come from.
    Nowhere,
}

#[derive(Clone)]
pub struct SearchCut {
    pub tab: TabId,
    host: String,
    from: From,
    /// No motion, only a cover that fades.
    calm: bool,
    started: Instant,
    drawn: u8,
    bare_since: Option<Instant>,
    look: Option<(FirstLook, Instant)>,
    out: Option<Instant>,
}

fn share(since: Instant, now: Instant, length: Duration) -> f32 {
    (now.saturating_duration_since(since).as_secs_f32() / length.as_secs_f32()).min(1.0)
}

fn glide(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(4)
}

fn soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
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
    fn with(tab: TabId, host: &str, from: From, now: Instant) -> Self {
        SearchCut {
            tab,
            host: host.to_owned(),
            from,
            calm: false,
            started: now,
            drawn: 0,
            bare_since: None,
            look: None,
            out: None,
        }
    }

    /// From the start page: `bar` is its box in the page's coordinates, `words` what `url` searches for, if it is a search.
    pub fn new(tab: TabId, url: &str, words: Option<String>, bar: Rect, now: Instant) -> Self {
        let from = match words {
            Some(words) => From::Search { bar, words },
            None => {
                let text = url.split_once("://").map_or(url, |(_, rest)| rest);
                From::Address { bar, text: text.trim_end_matches('/').to_owned() }
            }
        };
        Self::with(tab, host_of(url), from, now)
    }

    /// From the link at `at` in the page, for a tab that goes to `url`. `leaves` is when the document it leaves was made, which
    /// tells it from the one that follows; `None` if that one is there already.
    pub fn link(tab: TabId, url: &str, at: Rect, leaves: Option<f64>, now: Instant) -> Self {
        Self::with(tab, host_of(url), From::Link { at, leaves }, now)
    }

    /// Any other page that has just opened in front.
    pub fn plain(tab: TabId, url: &str, now: Instant) -> Self {
        Self::with(tab, host_of(url), From::Nowhere, now)
    }

    pub fn calm(mut self, calm: bool) -> Self {
        self.calm = calm;
        self
    }

    /// Whether the start page's picture leaves with it.
    pub fn from_start_page(&self) -> bool {
        matches!(self.from, From::Search { .. } | From::Address { .. })
    }

    /// The document it leaves in the same tab.
    pub fn leaves(&self) -> Option<f64> {
        match self.from {
            From::Link { leaves, .. } => leaves,
            _ => None,
        }
    }

    fn searches(&self) -> bool {
        matches!(self.from, From::Search { .. })
    }

    /// Results pages and other pages of a site are remembered apart: only the first have a box to go to.
    fn key(&self) -> String {
        if self.searches() { self.host.clone() } else { format!("site {}", self.host) }
    }

    fn seen(&self) -> Option<FirstLook> {
        SEEN.with_borrow(|seen| seen.get(&self.key()).copied())
    }

    /// The page has painted.
    pub fn painted(&mut self, look: FirstLook, now: Instant) {
        if self.searches() && !look.full {
            let since = *self.bare_since.get_or_insert(now);
            if now.saturating_duration_since(since) < FILL {
                return;
            }
        }
        if self.look.is_none() {
            if !self.searches() || look.field.is_some() {
                SEEN.with_borrow_mut(|seen| seen.insert(self.key(), look));
            }
            self.look = Some((look, now));
        }
    }

    pub fn has_painted(&self) -> bool {
        self.look.is_some()
    }

    /// Nothing came of it (a download, a stop): the page below is still the one that was left.
    pub fn cancel(&mut self, now: Instant) {
        self.out.get_or_insert(now);
    }

    fn ready(&self, now: Instant) -> bool {
        let covered = match self.from {
            _ if self.calm => true,
            From::Search { .. } => share(self.started, now, GLIDE) >= NEARLY,
            From::Address { .. } => share(self.started, now, FALL) >= 0.8,
            From::Link { .. } => share(self.started, now, SPREAD) >= 0.9,
            From::Nowhere => true,
        };
        let landed = self.look.is_some_and(|(_, at)| !self.searches() || share(at, now, LAND) >= 0.6);
        covered && landed
    }

    /// Whether something runs that needs every frame. The rings alone are slow enough for half of them.
    pub fn hurries(&self, now: Instant) -> bool {
        self.out.is_some() || self.drawn < 2 || share(self.started, now, GLIDE) < 1.0
    }

    fn leaving(&self) -> Duration {
        if self.calm { FADE } else { REVEAL }
    }

    /// Moves the cut on; `false` once it is over.
    pub fn step(&mut self, now: Instant) -> bool {
        // Making the surface takes longer than a frame. The move starts once it is there, so that it does not jump.
        if self.drawn < 2 {
            self.drawn += 1;
            self.started = now;
        }
        let late = now.saturating_duration_since(self.started) >= PATIENCE;
        if self.out.is_none() && (self.ready(now) || late) {
            self.out = Some(now);
        }
        self.out.is_none_or(|at| share(at, now, self.leaving()) < 1.0)
    }

    /// The box over a search: from the start page's to the results page's, `t` of the way.
    fn field(&self, start: SearchBox, dark: bool, now: Instant) -> SearchBox {
        let guess = self.seen().unwrap_or_else(|| known(&self.host, dark)).field;
        let end = match (guess, self.look) {
            (Some(guess), Some((FirstLook { field: Some(own), .. }, at))) => {
                mix_box(guess, own, soft(share(at, now, LAND)))
            }
            (guess, look) => guess.or(look.and_then(|(look, _)| look.field)).unwrap_or(start),
        };
        mix_box(start, end, glide(share(self.started, now, GLIDE)))
    }

    /// The cover's colour: the site's, as far as it is known.
    fn ground(&self, own: Hsla, dark: bool, now: Instant) -> Hsla {
        let t = glide(share(self.started, now, GLIDE));
        if !self.searches() {
            return self.seen().filter(|_| self.look.is_none()).map_or(own, |seen| mix_color(own, seen.ground, t));
        }
        let guess = self.seen().unwrap_or_else(|| known(&self.host, dark)).ground;
        let end = match self.look {
            Some((look, at)) => mix_color(guess, look.ground, soft(share(at, now, LAND))),
            None => guess,
        };
        mix_color(own, end, t)
    }
}

// The pixels -----------------------------------------------------------------------------------------------------------------------------

/// A pixel of the cover, in pixels of the screen.
const CELL: f32 = 8.0;
/// Distances are from the outline of what the page comes from, in halves of the page's diagonal.
const RING_EVERY: f32 = 0.36;
const RING_SPEED: f32 = 0.56;
/// Where a ring has calmed down.
const RING_END: f32 = 1.35;
const EDGE: f32 = 0.2;
/// The rings' heights are worked out for this many distances, up to the farthest a corner can be.
const STEPS: usize = 2048;
const REACH: f32 = 2.05;

/// The order in which the pixels of an 8 by 8 tile come (Bayer's), as thresholds between 0 and 1.
fn threshold(x: usize, y: usize) -> f32 {
    let (mut value, mut weight) = (0, 16);
    for bit in 0..3 {
        let (x, y) = ((x >> bit) & 1, (y >> bit) & 1);
        value += weight * (((x ^ y) << 1) | y);
        weight /= 4;
    }
    (value as f32 + 0.5) / 64.0
}

/// The bar the rings have the shape of: its middle, half its size and its corners, in pixels of the page on the screen.
#[derive(Clone, Copy)]
struct Outline {
    middle: [f32; 2],
    half: [f32; 2],
    round: f32,
}

impl Outline {
    fn of(bar: Rect, round: f32, scale: f32) -> Self {
        let half = [bar.w / 2.0 * scale, bar.h / 2.0 * scale];
        Outline {
            middle: [bar.x * scale + half[0], bar.y * scale + half[1]],
            half,
            round: (round * scale).min(half[0]).min(half[1]),
        }
    }

    /// How far a point is from the outline: below 0 inside.
    fn distance(&self, x: f32, y: f32) -> f32 {
        let dx = (x - self.middle[0]).abs() - self.half[0] + self.round;
        let dy = (y - self.middle[1]).abs() - self.half[1] + self.round;
        let (ox, oy) = (dx.max(0.0), dy.max(0.0));
        (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - self.round
    }
}

/// How the field stands at one moment.
#[derive(Clone, Copy)]
struct Field {
    /// What it comes from, in points of the page, and how round that is.
    bar: Rect,
    round: f32,
    /// Seconds since the rings started.
    age: f32,
    /// How far the cover has spread over the page that is left, 0 to 1; `None` once it is everywhere.
    spread: Option<f32>,
    /// How far the page has grown out, 0 to 1.
    out: f32,
    ground: Hsla,
    ink: Hsla,
}

/// The fronts of a moment, worked out once for all its pixels.
struct Fronts {
    /// The water's height by distance, looked up instead of worked out for every pixel.
    heights: Vec<f32>,
    spread: Option<f32>,
    out: Option<f32>,
}

/// A front that runs out from the outline: how much of the pixel at `distance` it has taken.
fn taken(front: f32, distance: f32) -> f32 {
    (front - distance) / EDGE
}

impl Field {
    /// The height of the water at `distance` from the outline: thin fronts with long tails, calmer as they go out.
    fn ring(fronts: &[f32], distance: f32) -> f32 {
        let mut height: f32 = 0.0;
        for &front in fronts {
            let behind = front - distance;
            let shape = if behind > 0.0 {
                (-behind / (0.035 + 0.1 * front)).exp()
            } else {
                (-(behind / 0.01).powi(2)).exp()
            };
            let calm = (1.15 - 0.85 * front).clamp(0.0, 1.0);
            height = height.max(shape * calm * soft(front / RING_SPEED / 0.12));
        }
        height.min(1.0)
    }

    /// `far` is the distance of the farthest corner.
    fn fronts(&self, far: f32) -> Fronts {
        let newest = (self.age / RING_EVERY).floor().max(0.0) as usize;
        let rings: Vec<f32> = (newest.saturating_sub(8)..=newest)
            .map(|ring| (self.age - ring as f32 * RING_EVERY) * RING_SPEED)
            .filter(|front| *front > 0.0 && *front < RING_END)
            .collect();
        let past = far + 1.2 * EDGE;
        Fronts {
            heights: (0..=STEPS).map(|n| Self::ring(&rings, n as f32 / STEPS as f32 * REACH)).collect(),
            spread: self.spread.map(|t| glide(t * 0.75) / glide(0.75) * past),
            out: (self.out > 0.0).then(|| (1.0 - (1.0 - self.out).powi(2)) * past),
        }
    }

    /// How a pixel is painted: `None` where the page shows, else how much ink it has, in 24ths.
    fn pixel(&self, fronts: &Fronts, distance: f32, order: f32) -> Option<u8> {
        let outside = distance.max(0.0);
        if let Some(reach) = fronts.spread {
            let come = taken(reach, outside);
            if come <= order {
                return None;
            }
            let edge = (1.0 - (come - 0.6).abs() / 0.7).max(0.0);
            if edge * 0.7 > 1.0 - order {
                return Some(((0.08 + 0.3 * edge) * 24.0 / 0.52) as u8);
            }
        }
        let mut ink: f32 = 0.0;
        if distance > -0.004 {
            let height = fronts.heights[((outside / REACH * STEPS as f32) as usize).min(STEPS)];
            if height * 0.78 > order {
                ink = (0.08 + 0.3 * height) * (1.0 - soft(self.out * 2.0));
            }
        }
        if let Some(front) = fronts.out {
            let gone = taken(front, outside);
            if gone > order {
                return None;
            }
            let edge = (1.0 - (gone - 0.3).abs() / 0.62).max(0.0).powf(1.4);
            if edge * 0.8 > 1.0 - order {
                ink = ink.max(0.10 + 0.42 * edge);
            }
        }
        Some((ink / 0.52 * 24.0).round().min(24.0) as u8)
    }

    /// Paints the field over `bounds`: runs of equal pixels in a row become one.
    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let scale = window.scale_factor();
        let device = |value: Pixels| (f32::from(value) * scale).round();
        let (left, top) = (device(bounds.left()), device(bounds.top()));
        let (wide, high) = (device(bounds.right()) - left, device(bounds.bottom()) - top);
        if wide < CELL || high < CELL {
            return;
        }
        let half = (wide * wide + high * high).sqrt() / 2.0;
        let bar = Outline::of(self.bar, self.round, scale * crate::scale::current());
        let far = [[0.0, 0.0], [wide, 0.0], [0.0, high], [wide, high]]
            .iter()
            .map(|[x, y]| bar.distance(*x, *y) / half)
            .fold(0.0, f32::max);
        let shades: Vec<Hsla> =
            (0..=24).map(|n| mix_color(self.ground, self.ink, n as f32 / 24.0 * 0.52)).collect();
        let fronts = self.fronts(far);
        let whole = self.spread.is_none() && self.out <= 0.0;
        let mut quad = |x0: f32, x1: f32, y: f32, tall: f32, color: Hsla| {
            let at = |v: f32| gpui::px(v / scale);
            let (x1, y1) = (x1.min(wide), (y + tall).min(high));
            window.paint_quad(gpui::fill(
                Bounds::from_corners(
                    gpui::point(at(left + x0), at(top + y)),
                    gpui::point(at(left + x1), at(top + y1)),
                ),
                color,
            ));
        };
        if whole {
            quad(0.0, wide, 0.0, high, self.ground);
        }
        let (columns, rows) = ((wide / CELL).ceil() as usize, (high / CELL).ceil() as usize);
        let orders: Vec<f32> = (0..64).map(|n| threshold(n % 8, n / 8)).collect();
        for row in 0..rows {
            let y = row as f32 * CELL;
            let mut run: Option<(usize, u8)> = None;
            for column in 0..=columns {
                let shade = (column < columns)
                    .then(|| {
                        let x = (column as f32 + 0.5) * CELL;
                        let distance = bar.distance(x, y + CELL / 2.0) / half;
                        self.pixel(&fronts, distance, orders[(row % 8) * 8 + column % 8])
                    })
                    .flatten()
                    // The whole ground is painted at once while all of it shows.
                    .filter(|shade| !whole || *shade > 0);
                if run.map(|(_, shade)| shade) != shade {
                    if let Some((from, was)) = run {
                        quad(from as f32 * CELL, column as f32 * CELL, y, CELL, shades[was as usize]);
                    }
                    run = shade.map(|shade| (column, shade));
                }
            }
        }
    }
}

/// The start page's box, before anything moves.
fn start_box(c: &Chrome, bar: Rect) -> SearchBox {
    SearchBox {
        place: bar,
        round: crate::omnibox::view::HERO_RADIUS,
        fill: Hsla { a: 1.0, ..c.p.ntp_bar },
        ink: c.p.command_text,
        font: crate::omnibox::view::field_font(crate::omnibox::frame::Variant::Hero),
        text_x: bar.x + TEXT_LEFT,
        text_y: bar.y + crate::omnibox::view::HERO_ROW / 2.0 - 1.0,
    }
}

fn boxed(c: &Chrome, at: SearchBox, text: &str, icon_y: f32, icon_left: f32, rim: f32) -> gpui::Div {
    let line = at.font * 1.6;
    div()
        .place_at(at.place)
        .rounded(px(at.round.min(at.place.h / 2.0)))
        .bg(at.fill)
        .border_1()
        .border_color(c.p.ntp_bar_border.opacity(rim))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left(px(ICON_LEFT))
                .top(px(icon_y - ICON_SIZE / 2.0))
                .opacity(icon_left)
                .child(icon(Icon::Search, ICON_SIZE, c.p.icon)),
        )
        .child(
            div()
                .absolute()
                .left(px(at.text_x - at.place.x))
                .top(px(at.text_y - at.place.y - line / 2.0))
                .w(px((at.place.w - (at.text_x - at.place.x) - 24.0).max(0.0)))
                .h(px(line))
                .line_height(px(line))
                .text_size(px(at.font))
                .text_color(at.ink)
                .whitespace_nowrap()
                .overflow_hidden()
                .child(text.to_owned()),
        )
}

/// The cover over `page`. `mark` is the start page's picture, which leaves first.
pub fn layer(c: &Chrome, page: Rect, cut: &SearchCut, mark: AnyElement, now: Instant) -> AnyElement {
    let own = Hsla { a: 1.0, ..c.p.card };
    let ground = cut.ground(own, c.p.dark, now);
    let out = cut.out.map_or(0.0, |at| share(at, now, cut.leaving()));
    let leaving = 1.0 - soft(share(cut.started, now, LEAVE));
    let age = now.saturating_duration_since(cut.started).as_secs_f32();
    // What the page comes from, as it is now, and how it is drawn, if it is still there.
    let (bar, round, shape) = match &cut.from {
        From::Search { bar, words } => {
            let start = start_box(c, *bar);
            let t = glide(share(cut.started, now, GLIDE));
            let at = cut.field(start, c.p.dark, now);
            // Exactly on the page's own by now: it can stay until the page around it is there.
            let stays = 1.0 - soft((out - 0.45) / 0.3);
            let drawn = boxed(c, at, words, start.text_y - bar.y, leaving, 1.0 - t).opacity(stays);
            (at.place, at.round, Some(drawn))
        }
        From::Address { bar, text } => {
            let start = start_box(c, *bar);
            let t = soft(share(cut.started, now, FALL));
            let tall = crate::omnibox::view::HERO_ROW;
            let slim = Rect::new(bar.x, bar.y + (bar.h - tall) / 2.0, bar.w, tall);
            let mut at = start;
            at.place = mix_rect(start.place, slim, t);
            at.round = mix(start.round, tall / 2.0, t);
            at.text_y += at.place.y - start.place.y;
            // The page grows out of the bar: the bar goes into it first.
            let drawn = boxed(c, at, text, start.text_y - bar.y, leaving, 1.0).opacity(1.0 - soft(out / 0.25));
            (at.place, at.round, Some(drawn))
        }
        From::Link { at, .. } => (*at, 14.0, None),
        From::Nowhere => {
            let (w, h) = (crate::ntp::bar_width(page.w), crate::omnibox::view::HERO_ROW);
            (Rect::new((page.w - w) / 2.0, (page.h - h) / 2.0, w, h), h / 2.0, None)
        }
    };
    let spread = matches!(cut.from, From::Link { .. })
        .then(|| share(cut.started, now, SPREAD))
        .filter(|spread| *spread < 1.0);
    let field = Field {
        bar,
        round,
        // The cover comes over a page first.
        age: age - if spread.is_some() || matches!(cut.from, From::Link { .. }) { 0.12 } else { 0.0 },
        spread,
        out,
        ground,
        ink: if ground.l > 0.5 { hex(0x4A5A86) } else { hex(0xB0BEE2) },
    };
    let shape = shape.filter(|_| !cut.calm || cut.searches());
    let pixels = if cut.calm {
        div().absolute().inset_0().bg(ground).opacity(1.0 - soft(out)).into_any_element()
    } else {
        canvas(|_, _, _| {}, move |bounds, (), window, _| field.paint(bounds, window))
            .absolute()
            .inset_0()
            .into_any_element()
    };
    deferred(
        div()
            .debug_selector(|| "page-comes".into())
            .place_at(page)
            .overflow_hidden()
            // Nothing to see: it keeps the surface one size while the pixels come and go.
            .bg(gpui::black().opacity(0.002))
            .child(pixels)
            .when(leaving > 0.0 && cut.from_start_page(), |this| {
                this.child(div().absolute().inset_0().opacity(leaving).child(mark))
            })
            .children(shape),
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
        json!({"at": "https://www.google.com/search?q=a", "born": 7.5, "painted": true, "wide": 1536, "page": "rgb(34, 36, 42)",
               "box": {"x": 198, "y": 26, "w": 861, "h": 51.6, "round": 25.8, "fill": "rgb(54, 56, 64)", "ink": "rgba(0, 0, 0, 0)",
                       "font": 16, "text": 218.8, "line": 51.8}})
    }

    fn after(start: Instant) -> impl Fn(u64) -> Instant {
        move |ms| start + Duration::from_millis(ms)
    }

    /// The first two drawings only make the surface.
    fn made(mut cut: SearchCut, at: Instant) -> SearchCut {
        assert!(cut.step(at) && cut.step(at));
        cut
    }

    fn field(age: f32, out: f32) -> Field {
        let bar = Rect::new(100.0, 20.0, 400.0, 50.0);
        Field { bar, round: 25.0, age, spread: None, out, ground: gpui::black(), ink: gpui::white() }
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
    fn a_search_glides_waits_for_results_and_goes() {
        let start = Instant::now();
        let ms = after(start);
        let new = || {
            let bar = Rect::new(440.0, 370.0, 650.0, 230.0);
            made(SearchCut::new(TabId::new("t"), "https://www.google.com/search?q=a", Some("a".into()), bar, start), start)
        };
        let mut cut = new();
        assert!(cut.step(ms(2000)) && cut.out.is_none(), "it waits for a slow page");
        let mut bar = answer();
        bar["full"] = json!(false);
        cut.painted(FirstLook::read(&bar, 1536.0).unwrap(), ms(2000));
        assert!(!cut.has_painted(), "a top bar alone is no result");
        cut.painted(FirstLook::read(&answer(), 1536.0).unwrap(), ms(2100));
        assert!(cut.step(ms(2180)) && cut.out.is_some());
        assert!(!cut.step(ms(2180) + REVEAL));
        let mut fast = new();
        fast.painted(FirstLook::read(&answer(), 1536.0).unwrap(), ms(40));
        fast.step(ms(200));
        assert!(fast.out.is_none(), "a page that is there at once still lets the glide arrive");
        fast.step(ms(300));
        assert!(fast.out.is_some());
    }

    #[test]
    fn sites_are_told_apart_by_their_last_two_names() {
        assert!(other_site("https://www.google.com/search?q=a", "https://geeksforgeeks.org/x"));
        assert!(!other_site("https://mail.google.com/", "https://www.google.com/"));
        assert!(!other_site("", "https://a.org/") && !other_site("https://a.org/", "ardia://settings"));
    }

    #[test]
    fn a_pressed_link_says_where_it_is() {
        let answer = json!({"wide": 768, "at": [100, 50, 200, 20]});
        assert_eq!(link_place(&answer, 1536.0), Some(Rect::new(188.0, 92.0, 424.0, 56.0)));
        assert_eq!(link_place(&json!({"wide": 768, "at": null}), 1536.0), None);
        assert_eq!(link_place(&json!({"wide": 768, "at": [0, 0, 760, 20]}), 1536.0), None);
    }

    #[test]
    fn it_never_stays() {
        let start = Instant::now();
        let ms = after(start);
        let link = SearchCut::link(TabId::new("t"), "https://a.org/x", Rect::new(10.0, 10.0, 90.0, 20.0), Some(1.0), start);
        let mut stopped = made(link, start);
        assert_eq!(stopped.leaves(), Some(1.0));
        stopped.cancel(ms(500));
        assert!(!stopped.step(ms(500) + REVEAL));
        let mut never = made(SearchCut::plain(TabId::new("t"), "https://a.org/", start), start);
        never.step(start + PATIENCE);
        assert!(!never.step(start + PATIENCE + REVEAL));
        let mut calm = made(SearchCut::plain(TabId::new("t"), "https://a.org/", start).calm(true), start);
        calm.cancel(ms(10));
        assert!(!calm.step(ms(10) + FADE));
    }

    #[test]
    fn every_order_comes_once_in_a_tile() {
        let mut all: Vec<i32> = (0..64).map(|n| (threshold(n % 8, n / 8) * 64.0 - 0.5).round() as i32).collect();
        all.sort_unstable();
        assert_eq!(all, (0..64).collect::<Vec<_>>());
    }

    #[test]
    fn the_rings_have_the_shape_of_the_bar() {
        let bar = Outline::of(Rect::new(100.0, 20.0, 400.0, 50.0), 25.0, 1.0);
        assert_eq!(bar.distance(300.0, 20.0), 0.0, "on its upper edge");
        assert_eq!(bar.distance(300.0, 100.0), 30.0);
        assert_eq!(bar.distance(540.0, 45.0), 40.0, "as far beside its round end");
        assert!(bar.distance(300.0, 45.0) < 0.0, "inside");
        let square = Outline::of(Rect::new(0.0, 0.0, 40.0, 10.0), 99.0, 2.0);
        assert_eq!(square.round, 10.0, "no rounder than it is high");
    }

    #[test]
    fn the_page_grows_out_of_the_bar_and_all_of_it_comes() {
        let far = 1.6;
        let shows = |field: Field, distance: f32| field.pixel(&field.fronts(far), distance, 0.5).is_none();
        assert!(!shows(field(2.0, 0.0), -0.1), "covered while it loads");
        assert!(shows(field(2.0, 0.3), -0.1) && shows(field(2.0, 0.3), 0.05), "the bar first");
        assert!(!shows(field(2.0, 0.3), far));
        let last = field(2.0, 1.0);
        for n in 0..64 {
            let order = threshold(n % 8, n / 8);
            assert!(last.pixel(&last.fronts(far), far, order).is_none(), "nothing is left in the corners");
        }
    }

    #[test]
    fn a_cover_from_a_link_reaches_every_corner() {
        let at = |spread: f32| Field { spread: Some(spread), ..field(0.0, 0.0) };
        for n in 0..64 {
            let order = threshold(n % 8, n / 8);
            assert!(at(1.0).pixel(&at(1.0).fronts(1.6), 1.6, order).is_some());
        }
        assert!(at(0.0).pixel(&at(0.0).fronts(1.6), 0.5, 0.01).is_none(), "nothing is covered before it starts");
    }
}
