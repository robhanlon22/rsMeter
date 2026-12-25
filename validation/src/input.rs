//! Fixed asymmetric numeric test input for each native format.
#![forbid(unsafe_code)]
pub(crate) const N: usize = 2051;
pub(crate) const RATES: &[f64] = &[44100., 48000., 88200., 96000., 132300., 176400., 192000.];

pub(crate) fn samples() -> [[f64; N]; 2] {
    std::array::from_fn(|ch| {
        std::array::from_fn(|i| {
            let x = ((i * (ch + 11)) % 4096) as f64 / 1536. - 1.25;
            if i == 9 { -0.0 } else { x }
        })
    })
}
