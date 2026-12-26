//! Paint the shared sweep inside the editor’s content mask.
use gpui::{Bounds, ContentMask, Pixels, Rgba, Window, fill, point, px, quad, size};
use rs_meter_plot::Sweep;

pub(super) const ORANGE: u32 = 0xff903d;
pub(super) const BLUE: u32 = 0x80d4f3;
pub(super) const FACE: u32 = 0x1b1f21;
pub(super) const INK: u32 = 0xf5f2ec;

pub(super) fn color([r, g, b]: [f32; 3]) -> Rgba {
    Rgba {
        r: r.clamp(0., 1.),
        g: g.clamp(0., 1.),
        b: b.clamp(0., 1.),
        a: 1.,
    }
}

pub(super) fn paint(window: &mut Window, bounds: Bounds<Pixels>, sweep: &Sweep, compact: bool) {
    let rgba = |[r, g, b, a]: [f32; 4]| Rgba { r, g, b, a };
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        sweep.paint(
            bounds.size.width.into(),
            bounds.size.height.into(),
            compact,
            |q| {
                let [x, y, w, h] = q.bounds;
                let rect = Bounds::new(bounds.origin + point(px(x), px(y)), size(px(w), px(h)));
                window.paint_quad(if q.radius == 0. {
                    fill(rect, rgba(q.fill))
                } else {
                    quad(
                        rect,
                        px(q.radius),
                        rgba(q.fill),
                        px(q.stroke),
                        rgba(q.edge),
                        Default::default(),
                    )
                });
            },
        );
    });
}
