//! The page as a sheet whose top right corner peels back, with the window buttons (`caption_peek.rs`) lying under it.
//!
//! The fold is a round line from the side of the window to its top edge that moves away from the corner, flat below the buttons and
//! steep at their end, so that a row of three fits it. On the page's side of it lies the back of the sheet, curling: widest in the
//! middle, nothing at the ends. Shades and shadows are drawn as shapes inside each other, from the largest to the smallest, so that no
//! seams show between them.

use std::sync::LazyLock;

use gpui::{Bounds, Hsla, Pixels, Rgba, Window, point};

use crate::scale::px;

/// How far the fold reaches when it is open: along the top edge and down the side.
pub const OPEN: [f32; 2] = [174.0, 48.0];
/// How round it is: 1 is a straight line, 2 an ellipse.
const ROUND: f32 = 2.3;
/// How wide the curl is at its widest.
const CURL: f32 = 16.0;
/// Where along the fold that is, from the side.
const WIDEST: f32 = 0.42;
/// How far the sheet's shadow falls on the page, and on what lies under it.
const SHADOW: [f32; 2] = [15.0, 9.0];
const STEPS: usize = 44;
const SHADES: usize = 16;

/// Points are measured from the corner: to the left, then down.
type At = [f32; 2];

/// The open fold at even steps from the side to the top edge, each point with the direction away from the corner.
static FOLD: LazyLock<[(At, At); STEPS + 1]> = LazyLock::new(|| {
    const FINE: usize = 600;
    let [across, down] = OPEN;
    let points: Vec<At> = (0..=FINE)
        .map(|step| {
            let turn = step as f32 / FINE as f32 * std::f32::consts::FRAC_PI_2;
            let on = |part: f32| part.max(0.0).powf(2.0 / ROUND);
            [across * on(turn.sin()), down * on(turn.cos())]
        })
        .collect();
    let mut far = vec![0.0f32];
    for pair in points.windows(2) {
        let step = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
        far.push(far[far.len() - 1] + step);
    }
    std::array::from_fn(|step| {
        let want = far[FINE] * step as f32 / STEPS as f32;
        let at = points[far.partition_point(|far| *far < want).min(FINE)];
        let steep = |at: f32, reach: f32| (at / reach).powf(ROUND - 1.0) / reach;
        let out = [steep(at[0], across), steep(at[1], down)];
        let long = out[0].hypot(out[1]);
        (at, [out[0] / long, out[1] / long])
    })
});

/// The sheet with its corner peeled back `open` of the way.
#[derive(Clone, Copy, Debug)]
pub struct Peel {
    open: f32,
}

impl Peel {
    pub fn new(shown: f32) -> Self {
        // Fast off the corner, then a soft stop.
        Self { open: 1.0 - (1.0 - shown.clamp(0.0, 1.0)).powi(3) }
    }

    pub fn is_shut(&self) -> bool {
        self.open < 0.004
    }

    /// How far a point is past the fold, on the page's side. Less than nothing is uncovered.
    pub fn past_fold(&self, at: At) -> f32 {
        if self.is_shut() {
            return at[0].max(at[1]) + 1.0;
        }
        let near = FOLD.windows(2).map(|pair| {
            let [from, to] = [0, 1].map(|end| pair[end].0.map(|part| part * self.open));
            let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
            let along = ((at[0] - from[0]) * dx + (at[1] - from[1]) * dy) / (dx * dx + dy * dy).max(1e-9);
            let along = along.clamp(0.0, 1.0);
            (at[0] - from[0] - along * dx).hypot(at[1] - from[1] - along * dy)
        });
        let near = near.fold(f32::MAX, f32::min);
        if at[1] < self.down_at(at[0]) { -near } else { near }
    }

    /// How far down the fold is, this far from the side.
    fn down_at(&self, left: f32) -> f32 {
        let left = left / (OPEN[0] * self.open);
        if left >= 1.0 {
            return 0.0;
        }
        OPEN[1] * self.open * (1.0 - left.max(0.0).powf(ROUND)).powf(1.0 / ROUND)
    }

    /// A point of the fold, 0 at the side and `STEPS` at the top, and `off` it.
    fn at(&self, step: usize, off: f32) -> At {
        let (at, out) = FOLD[step];
        [at[0] * self.open + off * out[0], at[1] * self.open + off * out[1]]
    }

    /// Nothing at the ends of the fold, 1 where the curl is widest.
    fn lean(along: f32) -> f32 {
        let lean = if along < WIDEST {
            along / WIDEST
        } else {
            (1.0 - along) / (1.0 - WIDEST)
        };
        lean.clamp(0.0, 1.0)
    }

    fn curl_at(&self, along: f32) -> f32 {
        let lean = Self::lean(along) * std::f32::consts::FRAC_PI_2;
        CURL * self.open * lean.sin().max(0.0).powf(0.9)
    }

    /// The outline between two lines along the fold.
    fn band(&self, near: impl Fn(f32) -> f32, far: impl Fn(f32) -> f32) -> Vec<At> {
        let along = |step: usize| step as f32 / STEPS as f32;
        let there = (0..=STEPS).map(|step| self.at(step, near(along(step))));
        let back = (0..=STEPS).rev().map(|step| self.at(step, far(along(step))));
        there.chain(back).collect()
    }

    /// What is uncovered between two distances from the side, rounded in the window's corner.
    pub fn uncovered(&self, from: f32, to: f32, corner: f32) -> Vec<At> {
        let to = to.min(OPEN[0] * self.open);
        if self.is_shut() || from >= to {
            return Vec::new();
        }
        let corner = corner.min(to).min(OPEN[1] * self.open);
        let mut points = Vec::new();
        if from <= 0.0 && corner > 0.0 {
            points.extend((0..=8).map(|step| {
                let turn = step as f32 / 8.0 * std::f32::consts::FRAC_PI_2;
                [corner * (1.0 - turn.cos()), corner * (1.0 - turn.sin())]
            }));
        } else {
            points.push([from, 0.0]);
        }
        points.push([to, 0.0]);
        // Closer together towards the end of the fold, where it is steep.
        points.extend((0..=24).map(|step| {
            let left = to - (to - from) * (step as f32 / 24.0).powi(2);
            [left, self.down_at(left)]
        }));
        points
    }
}

/// The back of the sheet, by how far it is from the fold (0) to its edge (1): dark where it turns, light on the bend, then flat.
pub fn sheet_shade(page: Rgba, at: f32) -> Rgba {
    const DARK: [(f32, f32); 6] =
        [(0.0, 0.05), (0.12, 0.12), (0.3, 0.3), (0.5, 0.215), (0.8, 0.165), (1.0, 0.2)];
    const LIGHT: [(f32, f32); 6] =
        [(0.0, 0.70), (0.1, 0.85), (0.24, 1.02), (0.38, 0.96), (0.7, 0.9), (1.0, 0.935)];
    let along = |stops: &[(f32, f32)]| {
        let next = stops.iter().position(|stop| stop.0 >= at).unwrap_or(stops.len() - 1);
        let (a, b) = (stops[next.max(1) - 1], stops[next.max(1)]);
        a.1 + (b.1 - a.1) * ((at - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
    };
    let light = 0.2126 * page.r + 0.7152 * page.g + 0.0722 * page.b;
    let is_light = ((light - 0.3) / 0.35).clamp(0.0, 1.0);
    let (lift, times) = (along(&DARK), along(&LIGHT));
    let mix = |c: f32| {
        let dark = c + (1.0 - c) * lift;
        (dark + (c * times - dark) * is_light).clamp(0.0, 1.0)
    };
    Rgba { r: mix(page.r), g: mix(page.g), b: mix(page.b), a: 1.0 }
}

pub fn fill(points: &[At], color: impl Into<Hsla>, bounds: Bounds<Pixels>, window: &mut Window) {
    let color = color.into();
    if points.len() < 3 || color.a <= 0.0 {
        return;
    }
    let corner = point(bounds.right(), bounds.top());
    let mut path = gpui::PathBuilder::fill();
    let mut points = points.iter().map(|[left, down]| corner + point(-px(*left), px(*down)));
    if let Some(first) = points.next() {
        path.move_to(first);
    }
    points.for_each(|next| path.line_to(next));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Black shapes inside each other that together are `strength` dark at the innermost and fade to nothing outwards.
fn shadow(
    strength: f32,
    steps: usize,
    outline: impl Fn(f32) -> Vec<At>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let mut before = 0.0;
    for step in (0..steps).rev() {
        let out = (step as f32 + 0.5) / steps as f32;
        let dark = strength * (1.0 - out) * (1.0 - out);
        let more = 1.0 - (1.0 - dark) / (1.0 - before);
        fill(&outline(out), gpui::black().opacity(more), bounds, window);
        before = dark;
    }
}

/// The sheet's shadow on the page. Drawn first.
pub fn paint_shadow(peel: Peel, bounds: Bounds<Pixels>, window: &mut Window) {
    let reach = SHADOW[0] * peel.open;
    let far = |along: f32, out: f32| {
        peel.curl_at(along) + reach * out * (Peel::lean(along) * 3.0).min(1.0)
    };
    shadow(0.55, 9, |out| peel.band(|_| 0.0, |along| far(along, out)), bounds, window);
}

/// The sheet's shadow on what lies under it, then the sheet's back. Drawn last.
pub fn paint_curl(peel: Peel, page: Rgba, bounds: Bounds<Pixels>, window: &mut Window) {
    let under = SHADOW[1] * peel.open;
    shadow(0.45, 8, |out| peel.band(|_| 0.8, |_| -under * out), bounds, window);
    for step in (0..SHADES).rev() {
        let to = (step + 1) as f32 / SHADES as f32;
        let color = sheet_shade(page, (step as f32 + 0.5) / SHADES as f32);
        // Only the largest draws the edge along the fold: drawn again and again it would lose its smoothness.
        let from = if step + 1 == SHADES { 0.0 } else { 0.8 };
        let curl = peel.band(|_| from, |along| (peel.curl_at(along) * to).max(from));
        fill(&curl, color, bounds, window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_opens_from_the_corner_both_ways_and_never_goes_back() {
        assert!(Peel::new(0.0).is_shut());
        let mut before = [0.0, 0.0];
        for step in 1..=20 {
            let peel = Peel::new(step as f32 / 20.0);
            let now = [peel.at(STEPS, 0.0)[0], peel.at(0, 0.0)[1]];
            assert!(now[0] >= before[0] && now[1] >= before[1]);
            assert!(now[0] <= OPEN[0] + 1e-2 && now[1] <= OPEN[1] + 1e-2);
            before = now;
        }
        assert!((before[0] - OPEN[0]).abs() < 0.1 && (before[1] - OPEN[1]).abs() < 0.1);
    }

    #[test]
    fn a_row_of_buttons_lies_free_when_it_is_open() {
        let open = Peel::new(1.0);
        for left in [23.5, 70.5, 117.5] {
            assert!(open.past_fold([left + 6.0, 26.0]) < -5.0, "the icon {left} from the side");
            assert!(open.past_fold([left, 60.0]) > 5.0, "the page below it");
        }
        assert!(open.past_fold([174.0, 0.0]).abs() < 0.5 && open.past_fold([0.0, 48.0]).abs() < 0.5);
        assert!(open.past_fold([190.0, 2.0]) > 10.0);
    }

    #[test]
    fn the_curl_is_nothing_at_its_ends() {
        let open = Peel::new(1.0);
        assert!(open.curl_at(0.0).abs() < 1e-3 && open.curl_at(1.0).abs() < 1e-3);
        assert!((open.curl_at(WIDEST) - CURL).abs() < 1e-3);
        assert!(Peel::new(0.2).curl_at(WIDEST) < CURL);
    }

    #[test]
    fn the_back_of_the_sheet_has_the_pages_colour() {
        let dark = Rgba { r: 0.05, g: 0.06, b: 0.08, a: 1.0 };
        let light = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        for step in 0..=10 {
            let at = step as f32 / 10.0;
            assert!(sheet_shade(dark, at).g < 0.4 && sheet_shade(light, at).g > 0.65);
        }
        assert!(sheet_shade(dark, 0.3).g > sheet_shade(dark, 0.0).g, "light on the bend");
    }
}
