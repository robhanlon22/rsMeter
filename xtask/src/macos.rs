//! Host identities, entitlements stem and versions belong to this product.
use airwindows_packaging::macos::Desktop;
use rs_meter::{AU_MANUFACTURER, AU_SUBTYPE, AU_VERSION, AUV3_SUBTYPE, NAME, VENDOR};

mod icon;

pub(super) const PRODUCT: Desktop<'static> = Desktop {
    name: NAME,
    icon: icon::ICON,
    vendor: VENDOR,
    identifier: "com.github.robhanlon22.rsMeter",
    version: env!("CARGO_PKG_VERSION"),
    build: env!("CARGO_PKG_VERSION_MAJOR"),
    manufacturer: AU_MANUFACTURER,
    au_subtype: AU_SUBTYPE,
    auv3_subtype: AUV3_SUBTYPE,
    au_version: AU_VERSION,
    factory: "rsMeterFactory",
    controller: "RSMeterViewController",
    microphone: "rsMeter analyzes your selected audio input when you choose Start input.",
};

#[cfg(test)]
mod tests {
    use super::PRODUCT;

    #[test]
    fn bundle_and_audio_component_versions_match_the_release() {
        let number = env!("CARGO_PKG_VERSION_MAJOR")
            .parse::<u16>()
            .expect("AU major");
        assert_eq!(PRODUCT.build, number.to_string());
        assert_eq!(PRODUCT.version, format!("{number}.0.0"));
        assert_eq!(PRODUCT.au_version, u32::from(number) << 16);
    }
}
