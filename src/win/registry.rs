//! The few registry values Atoll reads and writes, all for the current user.
use super::{ptr, text, wide};
use windows::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
    System::Registry::*,
};
pub const UNINSTALL: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
pub const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

fn check(status: WIN32_ERROR) -> Result<(), String> {
    match status {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        _ => Err(windows::core::Error::from(status.to_hresult()).message()),
    }
}
pub fn read(key: &str, name: &str) -> Option<String> {
    let (key, name) = (wide(key), wide(name));
    let mut buffer = [0u16; 2048];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            ptr(&key),
            ptr(&name),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS).then(|| text(&buffer))
}
pub fn write(key: &str, name: &str, value: &str) -> Result<(), String> {
    let (key, name, value) = (wide(key), wide(name), wide(value));
    let size = std::mem::size_of_val(&value[..]) as u32;
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            ptr(&key),
            ptr(&name),
            REG_SZ.0,
            Some(value.as_ptr().cast()),
            size,
        )
    })
}
pub fn write_number(key: &str, name: &str, value: u32) -> Result<(), String> {
    let (key, name) = (wide(key), wide(name));
    let value = &value as *const u32;
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            ptr(&key),
            ptr(&name),
            REG_DWORD.0,
            Some(value.cast()),
            4,
        )
    })
}
pub fn remove_value(key: &str, name: &str) -> Result<(), String> {
    let (key, name) = (wide(key), wide(name));
    check(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, ptr(&key), ptr(&name)) })
}
pub fn remove_key(key: &str) -> Result<(), String> {
    let key = wide(key);
    check(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, ptr(&key)) })
}
