//! VST3 permits in-place output and cross-channel buffer reuse.
//! All host plane pointers and temporary sample slices stay in this call.
use rs_meter::{Meter, Transport};
use std::ptr;
use vst3::Steinberg::{kInvalidArgument, kResultOk, tresult};

/// Caller has checked channel counts and process precision. Each active bus
/// supplies two pointers valid for `frames` samples, possibly exactly in place.
#[expect(
    unsafe_code,
    reason = "Copy borrowed VST3 channel planes, including in-place buffers"
)]
pub(super) unsafe fn transfer<T: Copy + Default + Into<f64>>(
    meter: &mut Meter,
    transport: Transport,
    frames: usize,
    input: Option<*mut *mut T>,
    output: Option<*mut *mut T>,
) -> tresult {
    if input.is_some_and(|p| p.is_null()) || output.is_some_and(|p| p.is_null()) {
        return kInvalidArgument;
    }
    // SAFETY: A checked stereo bus points to two initialized channel pointers.
    let channels = |bus: *mut *mut T| unsafe { [bus.read(), bus.add(1).read()] };
    let src = input.map(channels);
    let dst = output.map(channels);
    if src
        .iter()
        .chain(&dst)
        .flatten()
        .any(|p| p.is_null() || !p.is_aligned())
    {
        return kInvalidArgument;
    }
    if let Some(channels) = src {
        // SAFETY: The host guarantees both input channels contain frames samples.
        // These shared borrows end before any writes, including in-place output.
        let planes = channels.map(|p| unsafe { std::slice::from_raw_parts(p, frames) });
        meter.process_planar(transport, planes);
    } else {
        meter.process(transport, std::iter::repeat_n([T::default(); 2], frames));
    }
    if let Some(dest) = dst {
        if let Some([left, right]) = src
            && dest[0] == right
            && dest[0] != left
        {
            // Left output reuses right input. Read the stereo pair before
            // writing either channel, including when both planes are swapped.
            for i in 0..frames {
                // SAFETY: All four planes span the block. Cross-channel reuse
                // aliases whole planes, so writes cannot affect later frames.
                unsafe {
                    let pair = [left.add(i).read(), right.add(i).read()];
                    dest[0].add(i).write(pair[0]);
                    dest[1].add(i).write(pair[1]);
                }
            }
            return kResultOk;
        }
        for (ch, out) in dest.into_iter().enumerate() {
            // SAFETY: The destination is writable for frames samples. Copy allows
            // overlap. All-bits-zero is silence for the two supported float types.
            unsafe {
                match src {
                    Some(input) if input[ch] != out => ptr::copy(input[ch], out, frames),
                    Some(_) => {}
                    None => ptr::write_bytes(out, 0, frames),
                }
            }
        }
    }
    kResultOk
}
