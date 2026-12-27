//! One notification near the clock.
use super::wide;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_NONE, NIM_ADD,
                NIM_DELETE, NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW,
            },
            WindowsAndMessaging::*,
        },
    },
};
const REPLY: u32 = WM_APP + 1;
static CLICKED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match (message, l.0 as u32) {
        (REPLY, NIN_BALLOONUSERCLICK | WM_LBUTTONUP) => {
            CLICKED.store(true, Ordering::Relaxed);
            PostQuitMessage(0);
        }
        (REPLY, NIN_BALLOONTIMEOUT) | (WM_TIMER, _) => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, message, w, l),
    }
    LRESULT(0)
}
/// Shows it and waits, at most a minute. Returns whether it was clicked.
pub fn show(title: &str, text: &str) -> bool {
    let show = || -> windows::core::Result<()> {
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = w!("Atoll.Notice");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
            let style = WINDOW_EX_STYLE(0);
            let hwnd = CreateWindowExW(
                style, class, None, WS_POPUP, 0, 0, 0, 0, None, None, instance, None,
            )?;
            let mut data = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_ICON | NIF_INFO | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: REPLY,
                hIcon: LoadIconW(instance, PCWSTR(std::ptr::without_provenance(1)))?,
                dwInfoFlags: NIIF_NONE,
                ..Default::default()
            };
            copy(&mut data.szTip, crate::brand::NAME);
            copy(&mut data.szInfoTitle, title);
            copy(&mut data.szInfo, text);
            let _ = Shell_NotifyIconW(NIM_ADD, &data);
            SetTimer(hwnd, 1, 60_000, None);
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            Ok(())
        }
    };
    show().is_ok() && CLICKED.load(Ordering::Relaxed)
}
/// Fills a fixed field, always leaving its final zero.
fn copy(field: &mut [u16], text: &str) {
    let wide = wide(text);
    let count = (wide.len() - 1).min(field.len() - 1);
    field[..count].copy_from_slice(&wide[..count]);
}
