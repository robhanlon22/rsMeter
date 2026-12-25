//! Numeric fixtures shared by the reference checks and editor harness.
#![forbid(unsafe_code)]
pub(crate) fn samples(seed: u32, n: u32, w: u32, i: u32) -> [f64; 2] {
    let a = (f64::from(seed >> 16) - 32768.) / 32768.;
    let b = (f64::from(seed & 65535) - 32768.) / 32768.;
    let level = f64::from(1 + (w * 7) % 31) / 32.;
    let l = if (n / (2 + w % 191)) & 1 == 1 {
        1.
    } else {
        -1.
    };
    let r = if (n / (3 + w % 107)) & 1 == 1 {
        0.5
    } else {
        -0.5
    };
    match w {
        0 => [0., 0.],
        1 => [if i == 0 { -1.25 } else { 0. }, 0.25],
        2 => [-0.125, if i.is_multiple_of(8) { 0.5 } else { 0. }],
        8..12 => [a * 1.125, b],
        832..896 => {
            let fade = f64::from(895 - w) / 64.;
            [l * fade, r * fade]
        }
        896..912 => [0., 0.],
        _ => [l * level + a * 0.125, r * level + b * 0.25],
    }
}
