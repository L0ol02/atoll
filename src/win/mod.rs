//! The parts that talk to Windows.
pub mod apps;
pub mod jobs;
pub mod net;
pub mod notice;
pub mod registry;
pub mod settings;
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::PathBuf};
use windows::{
    core::{Interface, GUID, HSTRING, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::Com::{CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER},
        UI::Shell::{IShellLinkW, SHGetKnownFolderPath, ShellLink, KNOWN_FOLDER_FLAG},
    },
};

/// Text as Windows wants it, ending with a zero.
pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain(Some(0)).collect()
}
pub fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}
pub fn ptr(wide: &[u16]) -> PCWSTR {
    PCWSTR(wide.as_ptr())
}
/// A kernel handle that closes itself.
pub struct Handle(pub HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}
pub fn folder(id: &GUID) -> Result<PathBuf, String> {
    unsafe {
        let path = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).map_err(|e| e.message())?;
        let result = path.to_string().map_err(|e| e.to_string());
        CoTaskMemFree(Some(path.0.cast()));
        result.map(PathBuf::from)
    }
}
pub fn shortcut(link: &std::path::Path, target: &std::path::Path) -> Result<(), String> {
    unsafe {
        let make = || -> windows::core::Result<()> {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shell.SetPath(&HSTRING::from(target))?;
            if let Some(folder) = target.parent() {
                shell.SetWorkingDirectory(&HSTRING::from(folder))?;
            }
            shell
                .cast::<IPersistFile>()?
                .Save(&HSTRING::from(link), true)
        };
        make().map_err(|e| e.message())
    }
}
