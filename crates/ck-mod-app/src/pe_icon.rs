//! 应用图标抽取（Windows）。
//! 优先：解析 PE 资源里的原始 PNG（保留 alpha，参考原版 AppMgr 的处理方式）；
//! 回退：SHGetFileInfoW → GetDIBits（对没有 PNG 图标资源的老程序）。
//! macOS / linux 暂无实现，前端回落到首字母色块。

use std::path::Path;

/// 从可执行文件抽取图标并写 PNG。失败返回 None（前端回落到首字母色块）。
#[cfg(windows)]
pub fn extract_png(exe_path: &Path, out_path: &Path) -> Option<()> {
    // 1) PE 资源直取 PNG：现代 exe 的图标多为 PNG 编码，alpha 通道完整，
    //    不会出现 GetDIBits 把透明区强制填黑造成的黑底。
    if let Some(png) = pe_png::extract_png_bytes(exe_path) {
        std::fs::write(out_path, &png).ok()?;
        return Some(());
    }
    // 2) 回退到系统图标 API
    extract_via_gdi(exe_path, out_path)
}

#[cfg(windows)]
fn extract_via_gdi(exe_path: &Path, out_path: &Path) -> Option<()> {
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

    // BGRA → RGBA。⚠️ 不要把 alpha=0 无条件改成 255：那会把真正的透明区域
    // 变成黑色不透明，正是黑底根因。仅当整幅图 alpha 全为 0（说明位图没有
    // 有效 alpha 通道）时才补 255；否则保留原 alpha。
    for px in buf.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let has_alpha = buf.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    if !has_alpha {
        for px in buf.as_chunks_mut::<4>().0 {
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

/// Windows：纯 Rust 解析 PE 资源目录，取 RT_GROUP_ICON + RT_ICON 里的原始 PNG。
/// 零子进程、零 DLL；直接返回 PNG 字节（alpha 完整），由前端 <img> 缩放。
#[cfg(windows)]
mod pe_png {
    use std::path::Path;

    fn u16le(b: &[u8], o: usize) -> Option<u16> {
        Some(u16::from_le_bytes([*b.get(o)?, *b.get(o + 1)?]))
    }
    fn u32le(b: &[u8], o: usize) -> Option<u32> {
        Some(u32::from_le_bytes([
            *b.get(o)?,
            *b.get(o + 1)?,
            *b.get(o + 2)?,
            *b.get(o + 3)?,
        ]))
    }
    struct Sec {
        va: u32,
        vs: u32,
        raw: u32,
    }
    fn off(secs: &[Sec], rva: u32) -> Option<usize> {
        for s in secs {
            if rva >= s.va && rva < s.va.saturating_add(s.vs) {
                return Some((s.raw + (rva - s.va)) as usize);
            }
        }
        None
    }
    /// 资源目录里的 ID 条目（命名条目在前，NumberOfNamedEntries 之后才是 ID）
    fn entry(b: &[u8], dir_off: usize, want: Option<u32>) -> Option<(u32, u32)> {
        let named = u16le(b, dir_off + 12)? as usize;
        let count = u16le(b, dir_off + 14)? as usize;
        for i in 0..count {
            let p = dir_off + 16 + (named + i) * 8;
            let name = u32le(b, p)?;
            let sub = u32le(b, p + 4)?;
            let id = name & 0x7fff_ffff;
            if name & 0x8000_0000 == 0 && (want.is_none() || Some(id) == want) {
                return Some((id, sub));
            }
        }
        None
    }
    /// IMAGE_RESOURCE_DIR_STRING_U：长度(WORD) + UTF-16LE 字符
    fn res_name(b: &[u8], base: usize, field: u32) -> Option<String> {
        if field & 0x8000_0000 == 0 {
            return None;
        }
        let o = base + (field & 0x7fff_ffff) as usize;
        let len = u16le(b, o)? as usize;
        if len > 256 {
            return None;
        }
        let mut units = Vec::with_capacity(len);
        for i in 0..len {
            units.push(u16le(b, o + 2 + i * 2)?);
        }
        String::from_utf16(&units).ok()
    }
    /// 从「ID 目录 → 语言目录 → IMAGE_RESOURCE_DATA_ENTRY」取真实字节
    fn leaf_data(b: &[u8], secs: &[Sec], base: usize, id_sub: u32) -> Option<Vec<u8>> {
        let id_dir = base + (id_sub & 0x7fff_ffff) as usize;
        let (_, lang_sub) = entry(b, id_dir, None)?;
        let de = base + (lang_sub & 0x7fff_ffff) as usize;
        let rva = u32le(b, de)?;
        let size = u32le(b, de + 4)? as usize;
        let o = off(secs, rva)?;
        Some(b.get(o..o.saturating_add(size))?.to_vec())
    }
    /// 选 RT_GROUP_ICON：优先字符串命名的主图标组（IDR_MAINFRAME 这类），
    /// 避免把数字 ID 的文件类型关联图标（PDF / 视频等）当成 App 图标。
    fn group_data(b: &[u8], secs: &[Sec], base: usize) -> Option<Vec<u8>> {
        let (_, type_sub) = entry(b, base, Some(14))?;
        let type_dir = base + (type_sub & 0x7fff_ffff) as usize;
        let named = u16le(b, type_dir + 12)? as usize;
        for i in 0..named {
            let p = type_dir + 16 + i * 8;
            let name = u32le(b, p)?;
            let gsub = u32le(b, p + 4)?;
            if let Some(n) = res_name(b, base, name) {
                if n.to_ascii_uppercase().contains("MAINFRAME") {
                    if let Some(d) = leaf_data(b, secs, base, gsub) {
                        return Some(d);
                    }
                }
            }
        }
        let (_, id_sub) = entry(b, type_dir, None)?;
        leaf_data(b, secs, base, id_sub)
    }
    fn icon_data(b: &[u8], secs: &[Sec], base: usize, id: u32) -> Option<Vec<u8>> {
        let (_, type_sub) = entry(b, base, Some(3))?;
        let type_dir = base + (type_sub & 0x7fff_ffff) as usize;
        let (_, id_sub) = entry(b, type_dir, Some(id))?;
        leaf_data(b, secs, base, id_sub)
    }
    fn png_size(png: &[u8]) -> Option<(u32, u32)> {
        if png.len() < 24 || &png[0..8] != b"\x89PNG\r\n\x1a\n" {
            return None;
        }
        Some((
            u32::from_be_bytes([png[16], png[17], png[18], png[19]]),
            u32::from_be_bytes([png[20], png[21], png[22], png[23]]),
        ))
    }

    /// 返回原始 PNG 字节（alpha 完整）。没有 PNG 图标资源时返回 None，交给 GDI 回退。
    pub fn extract_png_bytes(path: &Path) -> Option<Vec<u8>> {
        let b = std::fs::read(path).ok()?;
        let pe = u32le(&b, 0x3c)? as usize;
        if b.get(pe..pe + 4)? != b"PE\0\0" {
            return None;
        }
        let coff = pe + 4;
        let nsec = u16le(&b, coff + 2)? as usize;
        let opt_size = u16le(&b, coff + 16)? as usize;
        let opt = coff + 20;
        let magic = u16le(&b, opt)?;
        let dd = opt + if magic == 0x20b { 112 } else { 96 };
        let rsrc_rva = u32le(&b, dd + 2 * 8)?;
        let mut secs = Vec::new();
        for i in 0..nsec {
            let s = opt + opt_size + i * 40;
            secs.push(Sec {
                va: u32le(&b, s + 12)?,
                vs: u32le(&b, s + 8)?,
                raw: u32le(&b, s + 20)?,
            });
        }
        let base = off(&secs, rsrc_rva)?;
        let group = group_data(&b, &secs, base)?;
        let count = u16le(&group, 4)? as usize;
        if count == 0 || count > 64 {
            return None;
        }

        let mut best: Option<(u64, Vec<u8>)> = None;
        for i in 0..count {
            let p = 6 + i * 14;
            if p + 14 > group.len() {
                continue;
            }
            let id = u16le(&group, p + 12)? as u32;
            let Some(bytes) = icon_data(&b, &secs, base, id) else {
                continue;
            };
            if let Some((w, h)) = png_size(&bytes) {
                // 挑面积最大的：大图通常更干净，小图常带调色板抖动
                let score = (w * h) as u64;
                if best.as_ref().is_none_or(|(s, _)| score > *s) {
                    best = Some((score, bytes));
                }
            }
        }
        best.map(|(_, png)| png)
    }
}
