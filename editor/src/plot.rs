//! Geometry in the original 600-unit coordinates. A sweep advances by one
//! logical pixel per window, and reflows from retained columns on resize.
use gpui::{Bounds, ContentMask, Pixels, Rgba, Window, fill, point, px, quad, rgb, size};
use rs_meter::{Balance, Column, Dots, HISTORY};
use std::collections::VecDeque;

pub(super) const ORANGE: u32 = 0xff903d;
pub(super) const BLUE: u32 = 0x80d4f3;
pub(super) const FACE: u32 = 0x1b1f21;
pub(super) const INK: u32 = 0xf5f2ec;
pub(super) const PAPER: u32 = 0x141819;

pub(super) const TICKS: &[(f32, &str)] = &[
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

pub(super) fn color([r, g, b]: [f32; 3]) -> Rgba {
    Rgba {
        r: r.clamp(0., 1.),
        g: g.clamp(0., 1.),
        b: b.clamp(0., 1.),
        a: 1.,
    }
}

pub(super) struct Plot<'a> {
    window: &'a mut Window,
    bounds: Bounds<Pixels>,
    scale: f32,
    width: f32,
}

impl<'a> Plot<'a> {
    pub(super) fn paint(
        window: &'a mut Window,
        bounds: Bounds<Pixels>,
        columns: &VecDeque<Column>,
        sequence: u64,
        balance: Balance,
        compact: bool,
    ) {
        let scale = f32::from(bounds.size.height) / 600.;
        let width = f32::from(bounds.size.width);
        if width < 1. || scale <= 0. {
            return;
        }
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            let mut plot = Plot {
                window,
                bounds,
                scale,
                width,
            };
            let last = columns.back();
            let tone = last.map_or(rgb(PAPER), |c| color(c.tone));
            plot.rect(0., 0., width, 600., if compact { tone } else { rgb(PAPER) });
            if !compact {
                for &(y, _) in TICKS {
                    plot.rule(y, 0x303638, 1.);
                }
                plot.rect(0., 0., width, 19.5, rgb(0x262b2d));
                for lane in [20., 200., 400.] {
                    plot.rule(lane, 0x808687, 1.);
                }
            }
            let limit = (width as usize).clamp(1, HISTORY);
            let head = (sequence % limit as u64) as usize;
            let visible = columns.len().min(limit);
            let step = width / limit as f32;
            let begin = (head + limit - visible) % limit;
            for (i, column) in columns.iter().skip(columns.len() - visible).enumerate() {
                let x = ((begin + i) % limit) as f32 * step;
                plot.column(x, step, column);
            }
            if let Some(column) = last {
                plot.cursor(head as f32 * step, column, balance);
            }
        });
    }

    fn rule(&mut self, y: f32, color: u32, thickness: f32) {
        self.rect(0., y, self.width, thickness / self.scale, rgb(color));
    }

    fn bounds(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(self.bounds.origin + point(px(x), px(y)), size(px(w), px(h)))
    }

    fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: Rgba) {
        if width > 0. && height > 0. && y < 600. && y + height > 0. {
            let b = self.bounds(x, y * self.scale, width, height * self.scale);
            self.window.paint_quad(fill(b, color));
        }
    }

    fn circle(&mut self, x: f32, y: f32, r: f32, inside: Rgba, edge: Rgba) {
        if r <= 0. || y - r > 600. * self.scale || y + r < 0. {
            return;
        }
        self.window.paint_quad(quad(
            self.bounds(x - r, y - r, r * 2., r * 2.),
            px(r),
            inside,
            px((self.scale.sqrt() * 1.618).min(r)),
            edge,
            Default::default(),
        ));
    }

    fn column(&mut self, x: f32, step: f32, c: &Column) {
        let ink = rgb(0xd6d9d8);
        self.rect(
            x,
            c.zero.position - c.zero.width * 0.5,
            step,
            c.zero.width,
            ink,
        );
        self.rect(
            x,
            400. - c.level.position - c.level.width,
            step,
            c.level.width + 1.618 / self.scale,
            ink,
        );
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
            rgb(0x111111).alpha(c.opacity.clamp(0., 1.)),
        );
    }

    fn dots(&mut self, x: f32, d: Dots) {
        // Lift dark dots for a graphite surface while retaining their signal hue.
        let tint = color(d.color.map(|v| 0.27 + 0.73 * v));
        if d.clip > 0. {
            self.rect(x, 400.9 - d.clip, 1.9, d.clip, rgb(0xff150c));
        }
        if d.peak > 0. {
            let size = d.peak_size + 0.618;
            self.rect(x, 400. - d.peak, size, size, tint);
        }
        if d.slew > 194. {
            let height = (d.slew - 194.).sqrt() * 1.618;
            self.rect(x, 599. - height, 1.618, height, tint);
        } else {
            self.rect(x, 600. - d.slew, d.slew_size + 0.618, d.slew_size, tint);
        }
        let size = d.bass_size + (d.peak / 140.).powi(4);
        if d.bass + size < 199. {
            self.rect(x, d.bass, size, size, tint);
        }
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
            (200., bass, bass_width, 0x00ff0a, 0x00c800),
            (400., peak, peak_width, 0x0a5aff, 0x0014c8),
            (600., slew, slew_width, 0xff0a00, 0xb40000),
        ] {
            self.circle(
                x,
                (y - position) * self.scale,
                radius,
                rgb(bright).alpha(opacity),
                rgb(dark).alpha(opacity),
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
