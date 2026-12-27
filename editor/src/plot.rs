//! Paint the shared sweep inside the editor’s content mask.
use gpui::{Bounds, ContentMask, Pixels, Rgba, Window, fill, point, px, quad, size};
use rs_meter_plot::{Paper, Sweep};

pub(super) fn paint(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    sweep: &Sweep,
    compact: bool,
    paper: Paper,
) {
    let rgba = |[r, g, b, a]: [f32; 4]| Rgba { r, g, b, a };
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        sweep.paint(
            bounds.size.width.into(),
            bounds.size.height.into(),
            compact,
            paper,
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
