//! Standalone GPUI meter. Audio input is always opt-in.
#![cfg_attr(not(target_os = "linux"), forbid(unsafe_code))]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod input;
mod standalone;

fn title() -> String {
    format!("{} {}", rs_meter::NAME, env!("CARGO_PKG_VERSION_MAJOR"))
}

fn main() {
    let path = std::env::args_os().nth(1);
    if path.as_deref() == Some(std::ffi::OsStr::new("--version")) {
        println!("{}", title());
        return;
    }
    // Mesa's lavapipe can report a successful Vulkan present to a permanently
    // black X11 window. Let GPUI use hardware Vulkan or Mesa GL on X11. Respect
    // explicit driver choices. A plug-in must never change the DAW environment.
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some()
        && [
            "WAYLAND_DISPLAY",
            "VK_DRIVER_FILES",
            "VK_ICD_FILENAMES",
            "VK_LOADER_DRIVERS_SELECT",
            "VK_LOADER_DRIVERS_DISABLE",
            "GPUI_DEVICE_ID",
        ]
        .iter()
        .all(|name| std::env::var_os(name).is_none())
    {
        #[expect(
            unsafe_code,
            reason = "Linux driver selection before any threads start"
        )]
        // SAFETY: This is the standalone binary's single-threaded entry point,
        // before GPUI, audio, or any other worker thread starts.
        unsafe {
            std::env::set_var("VK_LOADER_DRIVERS_DISABLE", "lvp_icd*")
        };
    }
    standalone::run(path.map(Into::into));
}
