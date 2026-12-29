//! Downloads over HTTPS, and the check that a file is the one the catalogue promised.
use super::{ptr, wide};
use crate::{brand, catalog::Package, i18n::t};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{
    core::PCWSTR,
    Win32::{
        Networking::WinHttp::*,
        Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE},
    },
};

struct Session(*mut core::ffi::c_void);
impl Drop for Session {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}
#[derive(Debug, PartialEq)]
pub enum Failure {
    Cancelled,
    Message(String),
}
fn offline() -> Failure {
    Failure::Message(
        t(
            "Non riesco a scaricare. Controlla la connessione e riprova.",
            "The download failed. Check the connection and try again.",
        )
        .into(),
    )
}
fn wrong() -> Failure {
    Failure::Message(
        t(
            "Il file scaricato non corrisponde a quello pubblicato. Non è stato usato.",
            "The downloaded file is not the published one. It was not used.",
        )
        .into(),
    )
}
/// Plain HTTP is accepted only from this same PC, for tests.
fn split(url: &str) -> Option<(bool, String, u16, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let secure = scheme.eq_ignore_ascii_case("https");
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, port.parse().ok()?),
        None => (host, if secure { 443 } else { 80 }),
    };
    if name.is_empty() || !secure && !(scheme == "http" && name == "127.0.0.1") {
        return None;
    }
    Some((secure, name.into(), port, format!("/{path}")))
}
/// Reads an address, or a file if the catalogue is on disk. Stops past `limit` bytes.
pub fn get(
    address: &str,
    limit: u64,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<Vec<u8>, Failure> {
    if !address.contains("://") {
        let size = std::fs::metadata(address).map_err(|_| offline())?.len();
        if size > limit {
            return Err(wrong());
        }
        return std::fs::read(address).map_err(|_| offline());
    }
    let (secure, host, port, path) = split(address).ok_or_else(offline)?;
    let agent = wide(format!("{}/{}", brand::NAME, brand::VERSION));
    let (host, path) = (wide(host), wide(path));
    unsafe {
        let open = |handle: *mut core::ffi::c_void| {
            if handle.is_null() {
                Err(offline())
            } else {
                Ok(Session(handle))
            }
        };
        let session = open(WinHttpOpen(
            ptr(&agent),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 20_000);
        let connection = open(WinHttpConnect(session.0, ptr(&host), port, 0))?;
        let flags = if secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        // A redirect from HTTPS to HTTP is refused by default.
        let request = open(WinHttpOpenRequest(
            connection.0,
            windows::core::w!("GET"),
            ptr(&path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        ))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|_| offline())?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|_| offline())?;
        let (mut status, mut length) = (0u32, 4u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast()),
            &mut length,
            std::ptr::null_mut(),
        )
        .map_err(|_| offline())?;
        if status != 200 {
            return Err(offline());
        }
        let mut data = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            let mut read = 0;
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut read,
            )
            .map_err(|_| offline())?;
            if read == 0 {
                return Ok(data);
            }
            data.extend_from_slice(&chunk[..read as usize]);
            if data.len() as u64 > limit {
                return Err(wrong());
            }
            progress(data.len() as u64);
        }
    }
}
fn sha256(data: &[u8]) -> Option<String> {
    let mut hash = [0u8; 32];
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) };
    status
        .is_ok()
        .then(|| hash.iter().map(|b| format!("{b:02x}")).collect())
}
/// Downloads a package and returns it only if size and SHA-256 match the catalogue.
/// Whether the data are exactly what the catalogue promised.
pub fn matches(data: &[u8], package: &Package) -> bool {
    let same = || sha256(data).is_some_and(|hash| hash.eq_ignore_ascii_case(&package.sha256));
    data.len() as u64 == package.size && same()
}
pub fn package(
    base: &str,
    package: &Package,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<Vec<u8>, Failure> {
    let address = crate::catalog::resolve(base, &package.url);
    let total = package.size;
    let data = get(&address, total, cancel, &mut |done| {
        progress(done as f32 / total as f32)
    })?;
    if !matches(&data, package) {
        return Err(wrong());
    }
    Ok(data)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_secure_addresses_leave_the_pc() {
        assert_eq!(
            split("https://a.b/c?d").unwrap(),
            (true, "a.b".into(), 443, "/c?d".into())
        );
        assert!(split("http://a.b/c").is_none() && split("ftp://a.b/").is_none());
        assert_eq!(split("http://127.0.0.1:81/x").unwrap().2, 81);
    }
    #[test]
    fn the_hash_is_sha256() {
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(sha256(b"").unwrap(), empty);
    }
}
