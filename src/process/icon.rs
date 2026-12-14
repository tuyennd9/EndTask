//! Extracts real application icons from executable files or window handles.

use crate::process::model::AppIcon;
use crate::utils::wide;
use std::mem::size_of;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC, HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetIconInfo, HICON, ICONINFO, WM_GETICON,
};

pub fn icon_from_path(path: &Path) -> Option<AppIcon> {
    if path.as_os_str().is_empty() {
        return None;
    }
    let path_wide = wide(&path.to_string_lossy());
    let mut info = SHFILEINFOW::default();
    let result = unsafe {
        SHGetFileInfoW(
            PCWSTR(path_wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if result == 0 || info.hIcon.0.is_null() {
        return None;
    }
    let icon = hicon_to_rgba(info.hIcon);
    let _ = unsafe { DestroyIcon(info.hIcon) };
    icon
}

/// Best-effort window icon lookup, used before falling back to the executable.
pub fn icon_from_window(hwnd: HWND) -> Option<AppIcon> {
    // WM_GETICON can block on a hung window; callers only use this for
    // responsive apps. The large icon is preferred.
    let mut icon = 0usize;
    let result = unsafe {
        windows::Win32::UI::WindowsAndMessaging::SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            windows::Win32::Foundation::WPARAM(1), // ICON_BIG
            windows::Win32::Foundation::LPARAM(0),
            windows::Win32::UI::WindowsAndMessaging::SMTO_ABORTIFHUNG,
            60,
            Some(&mut icon),
        )
    };
    if result.0 == 0 {
        return None;
    }
    let hicon = HICON(icon as *mut _);
    if hicon.0.is_null() {
        return None;
    }
    hicon_to_rgba(hicon)
}

fn hicon_to_rgba(hicon: HICON) -> Option<AppIcon> {
    let mut info = ICONINFO::default();
    unsafe {
        GetIconInfo(hicon, &mut info).ok()?;
    }

    let result = (|| {
        if info.hbmColor.0.is_null() {
            return None;
        }
        let mut bitmap = BITMAP::default();
        let copied = unsafe {
            GetObjectW(
                HGDIOBJ(info.hbmColor.0),
                size_of::<BITMAP>() as i32,
                Some(&mut bitmap as *mut _ as *mut _),
            )
        };
        if copied == 0 || bitmap.bmWidth <= 0 || bitmap.bmHeight <= 0 {
            return None;
        }
        let width = bitmap.bmWidth as u32;
        let height = bitmap.bmHeight as u32;
        if width > 512 || height > 512 {
            return None;
        }

        let hdc: HDC = unsafe { CreateCompatibleDC(None) };
        if hdc.0.is_null() {
            return None;
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let lines = unsafe {
            GetDIBits(
                hdc,
                info.hbmColor,
                0,
                height,
                Some(pixels.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        };
        unsafe {
            let _ = DeleteDC(hdc);
        }
        if lines == 0 {
            return None;
        }

        let mut any_alpha = false;
        for chunk in pixels.as_chunks_mut::<4>().0 {
            if chunk[3] != 0 {
                any_alpha = true;
            }
            chunk.swap(0, 2);
        }
        if !any_alpha {
            for chunk in pixels.as_chunks_mut::<4>().0 {
                chunk[3] = 255;
            }
        }

        // Some icons contain fully transparent rows beyond the visual content;
        // trimming is unnecessary for square shell icons.
        Some(AppIcon {
            width: width as usize,
            height: height as usize,
            rgba: pixels,
        })
    })();

    unsafe {
        if !info.hbmColor.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        }
        if !info.hbmMask.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
        }
    }
    result
}
