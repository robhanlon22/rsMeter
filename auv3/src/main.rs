//! macOS Audio Unit app extension entry point.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "Enter NSExtensionMain with a native argv")]
fn main() {
    use std::{
        ffi::{CString, c_char},
        os::unix::ffi::OsStrExt,
        ptr,
    };
    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {
        fn NSExtensionMain(argc: i32, argv: *mut *mut c_char) -> i32;
    }

    rs_meter_auv3::register();
    let strings: Vec<_> = std::env::args_os()
        .map(|arg| CString::new(arg.as_bytes()).expect("process arguments cannot contain NUL"))
        .collect();
    let mut arguments: Vec<_> = strings.iter().map(|s| s.as_ptr().cast_mut()).collect();
    arguments.push(ptr::null_mut());
    // SAFETY: The extension runtime receives the process arguments as an argc and
    // null-terminated argv. The arguments and backing storage live until exit.
    let code = unsafe { NSExtensionMain(strings.len() as i32, arguments.as_mut_ptr()) };
    std::process::exit(code);
}

#[cfg(not(target_os = "macos"))]
fn main() {}
