//! Single-file support: the WebView2 loader DLL is embedded and delay-loaded.
use std::path::PathBuf;

const DLL: &[u8] = include_bytes!("../resources/WebView2Loader.dll");

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Extract (if needed) and load WebView2Loader.dll before any WebView2 call.
pub fn preload() -> Result<(), String> {
    use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
    let dir: PathBuf = crate::backup::data_dir().join("runtime");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("WebView2Loader.dll");
    if std::fs::read(&path).ok().as_deref() != Some(DLL) {
        let tmp = dir.join(format!("WebView2Loader.{}.tmp", std::process::id()));
        std::fs::write(&tmp, DLL).map_err(|e| e.to_string())?;
        if std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    let handle = unsafe { LoadLibraryW(wide(&path.to_string_lossy()).as_ptr()) };
    if handle.is_null() {
        return Err(format!("无法加载 {}", path.display()));
    }
    Ok(())
}

pub fn fatal(text: &str) -> ! {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide("速算通 一键接入").as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
    std::process::exit(1)
}
