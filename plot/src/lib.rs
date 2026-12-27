//! Shared display geometry for the GPUI editor and VCV Rack’s NanoVG panel.
//!
//! Give each view its own [`Sweep`]. On a display update, call
//! [`Sweep::drain`] to score new measurements. On repaint or resize, call
//! [`Sweep::paint`] to draw the existing columns at the current dimensions.
//! The audio callback has no drawing responsibilities.
//!
//! # Reuse a measurement at two sizes
//!
//! ```
//! use rs_meter::{Meter, Transport};
//! use rs_meter_plot::{Paper, Sweep};
//!
//! let mut meter = Meter::default();
//! let monitor = meter.monitor();
//! let mut sweep = Sweep::new(&monitor);
//! // One observation window at the default 44.1 kHz.
//! meter.process(Transport::Free, std::iter::repeat_n([0.25, -0.5], 1_882));
//! assert!(sweep.drain());
//!
//! for width in [640.0, 960.0] {
//!     let mut shapes = Vec::new();
//!     sweep.paint(width, 360.0, false, Paper::Light, |quad| shapes.push(quad));
//!     assert!(!shapes.is_empty());
//!     assert_eq!(sweep.sequence(), 1);
//! }
//! assert!(!sweep.drain());
//! ```
#![forbid(unsafe_code)]

mod sweep;
use rs_meter::{Balance, Column, Dots, HISTORY, RibbonCursor};
pub use sweep::Sweep;

/// Select the plot colors for the current display. Switching paper leaves
/// the measurements, ribbon colors, cursor positions and score untouched.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Paper {
    /// Bright marks on graphite.
    Dark,
    /// Dark marks on white.
    Light,
}

impl Paper {
    fn choose(self, dark: u32, light: u32) -> u32 {
        match self {
            Self::Dark => dark,
            Self::Light => light,
        }
    }

    // Keep the three families distinct even at low intensity. In particular,
    // the green component falls to zero on loud, slowly changing peaks.
    // Replaying those dots as black would merge them with the level beam.
    fn dot(self, [r, g, b]: [f32; 3]) -> [f32; 4] {
        let ink = match self {
            Self::Dark if b > 0. => [0.38 + 0.62 * r.min(1.), 0.61 + 0.39 * g.min(1.), 1.],
            Self::Dark if r > 0. => [0.76 + 0.24 * r, 0.43, 0.39],
            Self::Dark => [0.23, 0.66 + 0.29 * g, 0.61 - 0.31 * g],
            Self::Light if b > 0. => [0.10 + 0.42 * r.min(1.), 0.25 + 0.22 * g.min(1.), 0.94],
            Self::Light if r > 0. => [0.65 + 0.29 * r, 0.025, 0.34 - 0.17 * r],
            Self::Light => [0., 0.42 + 0.13 * g, 0.38 - 0.30 * g],
        };
        color(ink)
    }

    fn background(self, tone: Option<[f32; 3]>) -> [f32; 4] {
        // The compact background uses a lighter tint than the measured
        // ribbon so the weakest dot and cursor remain visible on it.
        if let Some(tone) = tone {
            color(tone.map(|v| match self {
                Self::Dark => 0.03 + 0.17 * v,
                Self::Light => 0.87 + 0.13 * v,
            }))
        } else {
            rgb(self.choose(0x141819, 0xffffff))
        }
    }
}

/// Scale labels paired with their vertical positions in the 600-unit plot.
/// A tick with an empty label draws a rule only.
pub const TICKS: &[(f32, &str)] = &[
    (29., "3.5 kHz"),
    (58., "1 kHz"),
    (77., "500 Hz"),
    (103.02, "200 Hz"),
    (130.02, "100 Hz"),
    (150.2, "60 Hz"),
    (164.9, "45 Hz"),
    (175.2, "35 Hz"),
    (260., "−6 dB"),
    (301.02, "−12 dB"),
    (330.02, "−18 dB"),
    (350.2, "−24 dB"),
    (364.9, "−30 dB"),
    (375.2, "−36 dB"),
    (460., "exciting"),
    (501.02, "present"),
    (530.02, "absent"),
    (550.2, ""),
    (564.9, ""),
    (575.2, ""),
];

/// A filled rectangle or a round marker, in display coordinates relative to the plot.
/// The C layout lets the Rack widget read a whole frame in one call.
#[derive(Debug, Copy, Clone, Default, PartialEq)]
#[repr(C)]
pub struct Quad {
    /// Left, top, width and height.
    pub bounds: [f32; 4],
    /// Straight RGBA components in the range 0 to 1.
    pub fill: [f32; 4],
    /// Corner radius. A marker uses half its diameter.
    pub radius: f32,
    /// Inner border width.
    pub stroke: f32,
    /// Border color in the same format as the fill.
    pub edge: [f32; 4],
}

fn color([r, g, b]: [f32; 3]) -> [f32; 4] {
    [r.clamp(0., 1.), g.clamp(0., 1.), b.clamp(0., 1.), 1.]
}

fn rgb(hex: u32) -> [f32; 4] {
    let [_, r, g, b] = hex.to_be_bytes();
    [
        f32::from(r) / 255.,
        f32::from(g) / 255.,
        f32::from(b) / 255.,
        1.,
    ]
}

fn alpha(mut color: [f32; 4], opacity: f32) -> [f32; 4] {
    color[3] = opacity;
    color
}

impl Sweep {
    /// Emit [`Quad`]s in paint order, relative to the top left of the plot.
    ///
    /// Clip the shapes to the supplied width and height in the renderer.
    /// The plot fits one column per horizontal unit up to [`HISTORY`].
    /// Compact mode tints the paper with the latest tone and omits
    /// scale rules. No shapes are emitted for non-finite dimensions, a
    /// width below 1, or a nonpositive height.
    pub fn paint(
        &self,
        width: f32,
        height: f32,
        compact: bool,
        paper: Paper,
        draw: impl FnMut(Quad),
    ) {
        let scale = height / 600.;
        if width < 1. || scale <= 0. || !width.is_finite() || !scale.is_finite() {
            return;
        }
        let mut plot = Plot {
            draw,
            scale,
            width,
            paper,
        };
        let columns = &self.columns;
        let last = columns.back();
        let tint = if compact { self.tone() } else { None };
        plot.rect(0., 0., width, 600., paper.background(tint));
        if !compact {
            let rule = paper.choose(0x303638, 0xd4dcda);
            for &(y, _) in TICKS {
                plot.rule(y, rule, 1.);
            }
            for lane in [200., 400.] {
                plot.rule(lane, rule, 2.);
            }
        }
        plot.rect(0., 0., width, 19.5, rgb(0xffffff));
        let limit = (width as usize).clamp(1, HISTORY);
        let head = (self.sequence % limit as u64) as usize;
        let visible = columns.len().min(limit);
        let step = width / limit as f32;
        let begin = (head + limit - visible) % limit;
        for (i, column) in columns.iter().skip(columns.len() - visible).enumerate() {
            let x = ((begin + i) % limit) as f32 * step;
            plot.column(x, step, column);
        }
        let x = head as f32 * step;
        if last.is_some() {
            plot.ribbon_cursor(x, self.scorer.ribbon_cursor());
        }
        plot.rule(
            if compact { 20. } else { 21. },
            0x808687,
            if compact { 1. } else { 2. },
        );
        if let Some(column) = last {
            plot.cursor(x, column, self.balance());
        }
    }
}

struct Plot<F> {
    draw: F,
    paper: Paper,
    scale: f32,
    width: f32,
}

impl<F: FnMut(Quad)> Plot<F> {
    fn rule(&mut self, y: f32, color: u32, thickness: f32) {
        self.rect(0., y, self.width, thickness / self.scale, rgb(color));
    }

    fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, fill: [f32; 4]) {
        if width > 0. && height > 0. && y < 600. && y + height > 0. {
            (self.draw)(Quad {
                bounds: [x, y * self.scale, width, height * self.scale],
                fill,
                ..Quad::default()
            });
        }
    }

    fn circle(&mut self, x: f32, y: f32, r: f32, fill: [f32; 4], edge: [f32; 4]) {
        if r <= 0. || y - r > 600. * self.scale || y + r < 0. {
            return;
        }
        (self.draw)(Quad {
            bounds: [x - r, y - r, r * 2., r * 2.],
            radius: r,
            fill,
            stroke: (self.scale.sqrt() * 1.618).min(r),
            edge,
        });
    }

    fn column(&mut self, x: f32, step: f32, c: &Column) {
        let ink = rgb(self.paper.choose(0xd6d9d8, 0x242433));
        self.rect(
            x,
            c.zero.position - c.zero.width * 0.5,
            step,
            c.zero.width,
            ink,
        );
        if c.level.position > 1. {
            self.rect(
                x,
                400. - c.level.position - c.level.width,
                step,
                c.level.width + 1.618 / self.scale,
                ink,
            );
        }
        self.rect(x, 600. - c.slew.position, step, c.slew.width, ink);
        for dot in c.dots {
            self.dots(x, dot);
        }
        self.rect(x, 0., step, 19.5, color(c.tone));
        self.rect(
            x,
            c.mark - c.opacity,
            step,
            1. + c.opacity,
            alpha(rgb(0x111111), c.opacity.clamp(0., 1.)),
        );
    }

    // Keep fine dots legible at small sizes. Expand around the measured
    // center so only the visible weight changes. Never add an absent dot.
    fn mark(&mut self, x: f32, y: f32, w: f32, h: f32, tint: [f32; 4]) {
        if w <= 0. || h <= 0. {
            return;
        }
        let width = w.max(1.5);
        let height = h.max(1.5 / self.scale);
        self.rect(
            x - (width - w) * 0.5,
            y - (height - h) * 0.5,
            width,
            height,
            tint,
        );
    }

    fn dots(&mut self, x: f32, d: Dots) {
        let tint = self.paper.dot(d.color);
        if d.clip > 0. {
            self.rect(
                x,
                400.9 - d.clip,
                1.9,
                d.clip,
                rgb(self.paper.choose(0xff150c, 0xc61724)),
            );
        }
        if d.peak > 1. {
            let size = d.peak_size + 0.618;
            self.mark(x, 400. - d.peak, size, size, tint);
        }
        self.mark(x, 600. - d.slew, d.slew_size + 0.618, d.slew_size, tint);
        let size = d.bass_size + (d.peak / 140.).powi(4);
        if d.bass + size < 199. {
            self.mark(x, d.bass, size, size, tint);
        }
    }

    fn ribbon_cursor(&mut self, x: f32, cursor: RibbonCursor) {
        // The cap follows the ribbon's height, for a maximum aspect ratio of 2.39:1.
        let width = cursor.spread.min((47.8 * self.scale).sqrt()).powi(2);
        let left = x - width * 0.5;
        let pixel = 1. / self.scale;
        let white = alpha(rgb(0xffffff), 0.618);
        self.rect(left, 0., width, 20., white);
        self.rect(left, pixel, width - 1., 0.618, white);
        self.rect(left + 1., 0., 1.618, 19., white);
        let black = rgb(0);
        for (i, opacity) in cursor.opacity.into_iter().enumerate() {
            self.rect(left, (i + 1) as f32, width, 1., alpha(black, opacity));
        }
        // Draw the outline inside the cursor using the same quads on both renderers.
        self.rect(left, 0., width, pixel, black);
        self.rect(left, 21. - pixel, width, pixel, black);
        self.rect(left, 0., 1., 21., black);
        self.rect(left + width - 1., 0., 1., 21., black);
    }

    fn cursor(&mut self, x: f32, c: &Column, balance: Balance) {
        let bass = balance.bass.min(15.) * 11.933333;
        let peak = balance.peak.min(16.) * 12.4375;
        let slew = balance.slew.min(19.) * 10.473684;
        let position = (bass + peak + slew) / 3.;
        let opacity = (balance.flash as f32 * 0.0005).clamp(0., 1.);
        let radius = balance.flash.sqrt().floor() as f32;
        let [peak_width, slew_width, bass_width] = balance.widths;
        for (y, height, w, bright, dark) in [
            (
                200.,
                bass,
                bass_width,
                0x00ff0a,
                self.paper.choose(0x36dc69, 0x007d44),
            ),
            (
                400.,
                peak,
                peak_width,
                0x0a5aff,
                self.paper.choose(0x639dff, 0x1436c0),
            ),
            (
                600.,
                slew,
                slew_width,
                0xff0a00,
                self.paper.choose(0xff625c, 0xb40000),
            ),
        ] {
            self.circle(
                x,
                (y - position) * self.scale,
                radius,
                alpha(rgb(bright), opacity),
                alpha(rgb(dark), opacity),
            );
            self.rect(x - w, y - height, w * 2., height, rgb(dark));
        }
        if let Some(score) = balance.score.filter(|score| *score <= 40.) {
            let radius = (self.scale * balance.animation * balance.progress as f32).sqrt();
            let y = score as f32 * 15. * self.scale + radius;
            let z = balance.factor.clamp(0., 1.);
            let tint = color(c.tone.map(|v| v * (1. - z) + z * z));
            self.circle(x, y, radius, tint, rgb(0x080808));
            if balance.rising {
                self.circle(x, y, radius * 0.86, tint, rgb(0xffffff));
            }
        }
    }
}

/// Convert an RGB ribbon tone to signs in zero-crossing, peak, and slew order.
/// A unique minimum gets `+1`, a unique maximum gets `-1`, and any other
/// component gets `0`. The editor uses these values beside the lane names.
pub fn directions(tone: [f32; 3]) -> [i8; 3] {
    [1, 2, 0].map(|index| {
        let v = tone[index];
        let a = tone[(index + 1) % 3];
        let b = tone[(index + 2) % 3];
        if v < a.min(b) {
            1
        } else if v > a.max(b) {
            -1
        } else {
            0
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rs_meter::{Meter, Transport};

    fn snapshot(sweep: &Sweep, width: f32, height: f32, compact: bool) -> Vec<Quad> {
        let mut frame = Vec::new();
        sweep.paint(width, height, compact, Paper::Dark, |quad| frame.push(quad));
        frame
    }

    #[test]
    fn the_level_beam_and_each_peak_must_clear_one_plot_unit() {
        let mut column = Column::default();
        column.level.position = 1.;
        column.level.width = 2.;
        column.dots[0].peak = 1.;
        column.dots[1].peak = 1.5;
        let mut shapes = Vec::new();
        Plot {
            draw: |q| shapes.push(q),
            paper: Paper::Dark,
            scale: 1.,
            width: 320.,
        }
        .column(8., 1., &column);
        let level: Vec<_> = shapes.iter().filter(|q| q.bounds[1] > 390.).collect();
        assert_eq!(level.len(), 1);
        let [x, y, w, h] = level[0].bounds;
        assert_eq!((w, h), (1.5, 1.5));
        assert!((x + w * 0.5 - 8.309).abs() < 0.0001);
        assert!((y + h * 0.5 - 398.809).abs() < 0.0001);
    }

    #[test]
    fn high_slew_uses_the_same_dot_at_the_measured_height() {
        let mut shapes = Vec::new();
        Plot {
            draw: |q| shapes.push(q),
            paper: Paper::Dark,
            scale: 0.5,
            width: 320.,
        }
        .dots(
            6.,
            Dots {
                slew: 240.,
                slew_size: 2.,
                ..Dots::default()
            },
        );
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0].bounds, [6., 179.75, 2. + 0.618, 1.5]);
    }

    #[test]
    fn dot_inks_stay_distinct_and_visible_across_signal_strengths() {
        fn luminance([r, g, b, _]: [f32; 4]) -> f32 {
            let [r, g, b] = [r, g, b].map(|v| {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        }
        for paper in [Paper::Light, Paper::Dark] {
            let backgrounds = [
                paper.background(None),
                paper.background(Some([0.; 3])),
                paper.background(Some([1.; 3])),
                rgb(paper.choose(0x303638, 0xd4dcda)),
            ];
            for i in 0..=100 {
                let v = i as f32 / 100.;
                let red = paper.dot([0.5 + v * 0.5, 0., 0.]);
                let green = paper.dot([0., v, 0.]);
                let blue = paper.dot([v, 0., 1.]);
                assert!(red[0] - red[1].max(red[2]) > 0.35);
                assert!(green[1] - green[0] > 0.35);
                assert!(blue[2] - blue[1] > 0.35);
                for dot in [red, green, blue, paper.dot([0., v, 1.])] {
                    let ink = luminance(dot) + 0.05;
                    for background in backgrounds {
                        let y = luminance(background) + 0.05;
                        assert!(
                            y.max(ink) / y.min(ink) >= 3.,
                            "{paper:?} dot {dot:?} on {background:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn ribbon_cursor_centers_the_stripes_and_caps_width_at_the_current_height() {
        for (spread, width) in [(3., 9.), (19., 23.9)] {
            let mut shapes = Vec::new();
            let cursor = RibbonCursor {
                spread,
                opacity: std::array::from_fn(|row| row as f32 / 20.),
            };
            Plot {
                draw: |q| shapes.push(q),
                paper: Paper::Dark,
                scale: 0.5,
                width: 320.,
            }
            .ribbon_cursor(80., cursor);
            let [x, y, w, h] = shapes[0].bounds;
            assert!((w - width).abs() < 0.00001);
            assert_eq!((x + w * 0.5, y, h), (80., 0., 10.));
            let stripes: Vec<_> = shapes.iter().filter(|q| q.bounds[3] == 0.5).collect();
            assert_eq!(stripes.len(), cursor.opacity.len());
            for (i, stripe) in stripes.iter().enumerate() {
                assert_eq!(stripe.bounds, [x, (i + 1) as f32 * 0.5, w, 0.5]);
                assert_eq!(stripe.fill, [0., 0., 0., cursor.opacity[i]]);
            }
        }
    }

    #[test]
    fn ribbon_border_preserves_the_extra_pixel_in_full_view() {
        let meter = Meter::default();
        let sweep = Sweep::new(&meter.monitor());
        for (compact, y, thickness) in [(false, 21., 2.), (true, 20., 1.)] {
            let shapes = snapshot(&sweep, 320., 600., compact);
            assert!(
                shapes
                    .iter()
                    .any(|q| { q.bounds == [0., y, 320., thickness] && q.fill == rgb(0x808687) })
            );
        }
    }

    #[test]
    fn reflow_and_hold_reuse_measured_geometry_until_cleared() {
        let mut meter = Meter::default();
        let monitor = meter.monitor();
        let mut sweep = Sweep::new(&monitor);
        let blank = snapshot(&sweep, 320., 264., false);
        assert!(
            blank
                .iter()
                .any(|q| q.bounds[2] == 320. && q.fill == rgb(0xffffff))
        );
        for i in 0..16 {
            meter.process(
                Transport::Free,
                (0..2200).map(|j| {
                    let x = (j as f32 * (0.03 + i as f32 * 0.01)).sin();
                    [x, -0.7 * x]
                }),
            );
        }
        assert!(sweep.drain());
        let live = snapshot(&sweep, 320., 264., false);
        assert!(live.len() > blank.len() + 100);
        assert!(live.iter().all(|q| q.bounds.iter().all(|v| v.is_finite())));
        let before = (sweep.sequence(), sweep.balance().score);
        let compact = snapshot(&sweep, 8., 180., true);
        assert_eq!(compact[0].fill, Paper::Dark.background(sweep.tone()));
        assert_eq!(compact[0].bounds, [0., 0., 8., 180.]);
        assert!(snapshot(&sweep, f32::NAN, 100., false).is_empty());
        assert!(snapshot(&sweep, 100., 0., false).is_empty());
        monitor.toggle();
        meter.process(Transport::Free, [[1.; 2]; 2200]);
        assert!(!sweep.drain());
        let mut light = Vec::new();
        sweep.paint(320., 264., false, Paper::Light, |q| light.push(q));
        assert_ne!(live[0].fill, light[0].fill);
        assert_eq!(live.len(), light.len());
        for (night, day) in live.iter().zip(light) {
            assert_eq!(
                (night.bounds, night.radius, night.stroke),
                (day.bounds, day.radius, day.stroke)
            );
            if day.bounds[1] == 0. && day.bounds[3] == 19.5 * (264. / 600.) {
                assert_eq!(night.fill, day.fill, "ribbon color");
            }
        }
        assert_eq!(snapshot(&sweep, 320., 264., false), live);
        assert_eq!((sweep.sequence(), sweep.balance().score), before);
        meter.reset();
        assert!(sweep.drain());
        assert_eq!(snapshot(&sweep, 320., 264., false), blank);
    }

    #[test]
    fn balance_indicators_require_a_unique_extreme() {
        assert_eq!(directions([1.; 3]), [0; 3]);
        assert_eq!(directions([0.2, 0.9, 0.3]), [-1, 0, 1]);
        assert_eq!(directions([0.3, 0.3, 0.1]), [0, 1, 0]);
    }
}
