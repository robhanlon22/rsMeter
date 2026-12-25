//! Standard AU `ClassInfo` envelope with a versioned, little-endian payload.
use crate::{BUSY, MANUFACTURER, Plugin, SUBTYPE, Status, TYPE};
use objc2_audio_toolbox::kAudioUnitErr_InvalidPropertyValue as INVALID;
use objc2_core_foundation::{CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use std::sync::atomic::Ordering::Relaxed;

type Preset = CFDictionary<CFString, CFType>;

pub(super) fn save(unit: &Plugin) -> Result<*mut Preset, i32> {
    let name = unit.preset_name.try_borrow().map_err(|_| BUSY)?;
    let mut data = unit.session.state().to_vec();
    data.push(u8::from(unit.bypass.load(Relaxed)));
    let dict = Preset::from_slices(
        &[
            &CFString::from_str("version"),
            &CFString::from_str("type"),
            &CFString::from_str("subtype"),
            &CFString::from_str("manufacturer"),
            &CFString::from_str("name"),
            &CFString::from_str("data"),
        ],
        &[
            &CFNumber::new_i32(0),
            &CFNumber::new_i32(TYPE.cast_signed()),
            &CFNumber::new_i32(SUBTYPE.cast_signed()),
            &CFNumber::new_i32(MANUFACTURER.cast_signed()),
            &CFString::from_str(&name),
            &CFData::from_bytes(&data),
        ],
    );
    // Transfer the +1 reference to the host.
    Ok(CFRetained::into_raw(dict).as_ptr())
}

/// Restore a host-provided AU preset.
///
/// # Safety
/// A dictionary must follow the AU property-list contract. Its keys are
/// strings and its values are live Core Foundation objects.
pub(super) unsafe fn load(unit: &Plugin, obj: &CFType) -> Status {
    let dict = obj.downcast_ref::<CFDictionary>().ok_or(INVALID)?;
    // SAFETY: AU property-list dictionaries have string keys and CFType values.
    // Types of individual values are checked below before use.
    let dict: &Preset = unsafe { dict.cast_unchecked() };
    let (name, data) = decode(dict).ok_or(INVALID)?;
    let (bypass, size) = data.split_last().ok_or(INVALID)?;
    let mut current = unit.preset_name.try_borrow_mut().map_err(|_| BUSY)?;
    unit.session.restore(size).ok_or(INVALID)?;
    unit.bypass.store(*bypass == 1, Relaxed);
    *current = name;
    Ok(())
}

fn decode(dict: &Preset) -> Option<(String, Vec<u8>)> {
    let integer = |name| {
        dict.get(&CFString::from_str(name))?
            .downcast_ref::<CFNumber>()?
            .as_i32()
    };
    if integer("version")? != 0
        || integer("type")? != TYPE.cast_signed()
        || integer("subtype")? != SUBTYPE.cast_signed()
        || integer("manufacturer")? != MANUFACTURER.cast_signed()
    {
        return None;
    }
    let name = match dict.get(&CFString::from_str("name")) {
        Some(value) => value.downcast_ref::<CFString>()?.to_string(),
        None => rs_meter::PROGRAM.to_owned(),
    };
    let props = dict.get(&CFString::from_str("data"))?;
    let data = props.downcast_ref::<CFData>()?;
    if usize::try_from(data.length()).ok()? != rs_meter_editor::STATE_SIZE + 1 {
        return None;
    }
    let data = data.to_vec();
    if *data.last()? > 1 {
        return None;
    }
    Some((name, data))
}
