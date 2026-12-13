//! Check the built executable, since the Windows shell reads its resources.

#![cfg(windows)]

use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_AS_DATAFILE, LoadLibraryExW};
use windows::Win32::UI::WindowsAndMessaging::LoadIconW;
use windows::core::{HSTRING, PCWSTR};

#[test]
fn executable_has_the_icon_gpui_loads() {
    let exe = HSTRING::from(env!("CARGO_BIN_EXE_riftlight"));
    // SAFETY: Map only the executable's data. Windows treats the low word
    // as a resource ID. LoadIconW returns a shared icon owned by Windows.
    unsafe {
        let module = LoadLibraryExW(&exe, None, LOAD_LIBRARY_AS_DATAFILE).unwrap();
        let icon = LoadIconW(Some(module.into()), PCWSTR(std::ptr::without_provenance(1)));
        FreeLibrary(module).unwrap();
        icon.expect("gpui needs icon resource 1");
    }
}
