//! Jade ring for the macOS app.
use airwindows_packaging::macos::{Artwork, Icon};
use std::io;

pub(super) const ICON: Icon = Icon {
    dark_background: 0x163133,
    draw,
};

fn draw(art: &mut Artwork<'_>) -> io::Result<()> {
    // The seam is on the centerline. At 120° the side meets the outer
    // ellipse at exactly the left extent of the half-size opening.
    let point = |y: f32, scale: f32, angle: i16| {
        let (sin, cos) = f32::from(angle).to_radians().sin_cos();
        (32. + 19.5 * scale * cos, y + 15. * scale * sin)
    };
    art.face(
        0x103c40,
        &[
            (12.5, 40.),
            (12.5, 24.),
            (32., 13.),
            (51.5, 24.),
            (51.5, 40.),
        ],
    )?;
    art.face(0x24978b, &[(32., 16.), (43., 16.), (43., 32.), (32., 32.)])?;
    let mut floor = vec![(22.25, 36.), (32., 32.)];
    floor.extend((0..=120).map(|angle| point(40., 1., angle)));
    art.face(0x86cfb7, &floor)?;
    let mut side = vec![(12.5, 24.), (22.25, 36.)];
    side.extend((120..=180).map(|angle| point(40., 1., angle)));
    art.face(0x096364, &side)?;

    let ellipse = |scale| {
        (0..360)
            .map(|angle| point(24., scale, angle))
            .collect::<Vec<_>>()
    };
    art.rim(&ellipse(1.), &ellipse(0.5))
}

#[test]
fn the_opening_meets_the_center_seam() -> io::Result<()> {
    ICON.check_alignment()
}
