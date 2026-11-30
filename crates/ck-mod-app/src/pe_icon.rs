//! PE 图标抽取（Windows）：SHGetFileInfoW → GetDIBits → PNG。
//! macOS / linux 各有原生方案（NSWorkspace / .desktop icon），M2 先覆盖 Windows（Lei 主力环境）。

use std::path::Path;

/// 从可执行文件抽取 32×32 图标并写 PNG。失败返回 None（前端回落到首字母色块）。
#[cfg(windows)]
pub fn extract_png(exe_path: &Path, out_path: &Path) -> Option<()> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let wide: Vec<u16> = exe_path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let mut info = SHFILEINFOW::default();
        let res = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info as *mut _),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res == 0 || info.hIcon.is_invalid() {
            return None;
        }
        let hicon = info.hIcon;
        let result = hicon_to_png(hicon, out_path);
        let _ = DestroyIcon(hicon);
        result
    }
}

#[cfg(windows)]
unsafe fn hicon_to_png(
    hicon: windows::Win32::UI::WindowsAndMessaging::HICON,
    out_path: &Path,
) -> Option<()> {
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    let mut ii = ICONINFO::default();
    GetIconInfo(hicon, &mut ii).ok()?;

    let mut bmp = BITMAP::default();
    if GetObjectW(
        HGDIOBJ(ii.hbmColor.0),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bmp as *mut _ as *mut core::ffi::c_void),
    ) == 0
    {
        let _ = DeleteObject(HGDIOBJ(ii.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(ii.hbmMask.0));
        return None;
    }
    let (w, h) = (bmp.bmWidth.max(0) as u32, bmp.bmHeight.max(0) as u32);
    if w == 0 || h == 0 || w > 256 || h > 256 {
        let _ = DeleteObject(HGDIOBJ(ii.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(ii.hbmMask.0));
        return None;
    }

    // top-down 32bpp
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w as i32;
    bi.bmiHeader.biHeight = -(h as i32);
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB.0;

    let hdc = GetDC(None);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let lines = GetDIBits(
        hdc,
        ii.hbmColor,
        0,
        h,
        Some(buf.as_mut_ptr().cast()),
        &mut bi,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, hdc);
    let _ = DeleteObject(HGDIOBJ(ii.hbmColor.0));
    let _ = DeleteObject(HGDIOBJ(ii.hbmMask.0));
    if lines == 0 {
        return None;
    }

    // BGRA → RGBA；无 alpha 通道的位图补不透明
    for px in buf.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        if px[3] == 0 {
            px[3] = 255;
        }
    }

    let img = image::RgbaImage::from_raw(w, h, buf)?;
    image::save_buffer(out_path, img.as_raw(), w, h, image::ColorType::Rgba8).ok()
}

#[cfg(not(windows))]
pub fn extract_png(_exe_path: &Path, _out_path: &Path) -> Option<()> {
    None
}
