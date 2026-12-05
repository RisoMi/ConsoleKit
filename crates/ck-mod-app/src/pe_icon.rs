//! 应用图标抽取（Windows），对齐原版 AppMgr 的清晰度策略。
//!
//! 优先级：
//!   1) PE 资源直取——PNG 条目原样落盘；只有 DIB 条目时拼成 ICO 再解码为高清 PNG。
//!      全程不经过 SHGetFileInfoW，因此不会叠加快捷方式小箭头，也不受 32×32 限制。
//!   2) GDI 兜底——仅对非 .lnk 的真实文件（脚本 / 无图标资源的程序）用 SHGetFileInfoW。
//!      对 .lnk 一律不走 GDI：SHGetFileInfoW 会给快捷方式叠箭头（用户看到的"小箭头"根因）。
//!
//! macOS：读 .app 的 Info.plist → CFBundleIconFile → Contents/Resources/*.icns，
//! 用系统自带的 sips 转 PNG（icns 没有稳定的纯 Rust 解码器，sips 是 macOS 标配）。
//! linux 仍回落到首字母色块。

use std::path::Path;

/// 从可执行文件抽取图标并写 PNG。失败返回 None（前端回落到首字母色块）。
#[cfg(windows)]
pub fn extract_png(exe_path: &Path, out_path: &Path) -> Option<()> {
    // 1) PE 资源直取（PNG 原样 / DIB→ICO→PNG），保真 alpha、高分辨率、无箭头
    if let Some(bytes) = pe_png::extract_bytes(exe_path) {
        match bytes {
            pe_png::IconBytes::Png(png) => {
                std::fs::write(out_path, &png).ok()?;
                return Some(());
            }
            pe_png::IconBytes::Ico(ico) => {
                return ico_to_png(&ico, out_path);
            }
        }
    }
    // 2) 快捷方式本身绝不过 GDI：SHGetFileInfoW 会叠加快捷方式小箭头
    if exe_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.eq_ignore_ascii_case("lnk"))
        .unwrap_or(false)
    {
        return None;
    }
    // 3) 真文件的 GDI 兜底
    extract_via_gdi(exe_path, out_path)
}

/// 把拼装的 ICO 解码成最高分辨率 PNG 落盘。
/// image 的 ICO 解码器会按面积挑最大条目、并把 AND mask 转成 alpha。
#[cfg(windows)]
fn ico_to_png(ico: &[u8], out_path: &Path) -> Option<()> {
    use image::ImageDecoder as _;
    let decoder = image::codecs::ico::IcoDecoder::new(std::io::Cursor::new(ico)).ok()?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w > 1024 || h > 1024 {
        return None;
    }
    let img = image::DynamicImage::from_decoder(decoder).ok()?.to_rgba8();
    image::save_buffer(out_path, img.as_raw(), img.width(), img.height(), image::ColorType::Rgba8).ok()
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

    // BGRA → RGBA。⚠️ 不要把 alpha=0 无条件改成 255：那会把真正的透明区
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

#[cfg(target_os = "macos")]
pub fn extract_png(exe_path: &Path, out_path: &Path) -> Option<()> {
    mac_icon::extract(exe_path, out_path)
}

#[cfg(all(not(windows), not(target_os = "macos")))]
pub fn extract_png(_exe_path: &Path, _out_path: &Path) -> Option<()> {
    None
}

/// macOS：.app 的图标在 `Contents/Resources/*.icns`。
///
/// 不用第三方 crate：icns 容器里混着 PNG / JPEG2000 / RLE 多种编码，
/// 纯 Rust 解码要处理一堆变体；而 `sips` 是每台 macOS 都有的系统工具，
/// 一行就能转成 PNG，还能顺手把 512 以上的大图收下来。
#[cfg(target_os = "macos")]
mod mac_icon {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    pub fn extract(app: &Path, out_path: &Path) -> Option<()> {
        // 传进来的可能是 .app 本身，也可能被解析成了里面的可执行文件
        let bundle = if app.extension().and_then(|e| e.to_str()) == Some("app") {
            app.to_path_buf()
        } else {
            app.ancestors()
                .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))?
                .to_path_buf()
        };
        let res = bundle.join("Contents/Resources");
        let icns = plist_icon(&bundle).filter(|p| p.is_file()).or_else(|| first_icns(&res))?;

        // sips 直接写成目标 PNG：先按格式转，再限最长边 512（48px 位 × 3 倍屏也用不完）
        let status = Command::new("/usr/bin/sips")
            .args(["-s", "format", "png", "-Z", "512"])
            .arg(&icns)
            .arg("--out")
            .arg(out_path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok()?;
        if !status.success() {
            return None;
        }
        match std::fs::metadata(out_path) {
            Ok(m) if m.len() > 0 => Some(()),
            _ => None,
        }
    }

    /// Info.plist 里 CFBundleIconFile 指向的文件名（可能不带 .icns）
    fn plist_icon(bundle: &Path) -> Option<PathBuf> {
        let text = std::fs::read_to_string(bundle.join("Contents/Info.plist")).ok()?;
        // 二进制 plist 读成文本会是乱码，这时交给 first_icns 兜底
        let after = text.split("<key>CFBundleIconFile</key>").nth(1)?;
        let raw = after.split("<string>").nth(1)?.split("</string>").next()?.trim();
        if raw.is_empty() {
            return None;
        }
        let name = if raw.ends_with(".icns") {
            raw.to_string()
        } else {
            format!("{raw}.icns")
        };
        Some(bundle.join("Contents/Resources").join(name))
    }

    /// 兜底：Resources 里第一个 .icns（多数 app 只有一个主图标）
    fn first_icns(res: &Path) -> Option<PathBuf> {
        let mut hits: Vec<PathBuf> = std::fs::read_dir(res)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("icns"))
            .collect();
        // 名字里带 app/icon 的优先（有些 Electron 包会塞一堆 SDK 图标）
        hits.sort_by_key(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            if n.contains("appicon") || n == "app.icns" || n.contains("icon") {
                0
            } else {
                1
            }
        });
        hits.into_iter().next()
    }
}

/// Windows：纯 Rust 解析 PE 资源目录。
/// - 有 PNG 图标条目：返回原始 PNG 字节（alpha 完整），由浏览器缩放。
/// - 只有 DIB 条目：拼成 ICO，交给 image 解码器挑最大条目 + 应用 alpha mask。
///
/// 零子进程、零 DLL。
#[cfg(windows)]
mod pe_png {
    use std::path::Path;

    pub enum IconBytes {
        Png(Vec<u8>),
        Ico(Vec<u8>),
    }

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
    ///
    /// ⚠ 很多程序（Qt / Electron / 微信 4.x 的启动器）把图标组放成**命名条目**（名字是 "1"
    /// 或应用名）而不是 ID 条目，此时 `entry(..., None)` 找不到 ID 条目。
    /// 早先这里直接返回 None，于是这些程序全掉到 GDI 32×32 兜底（图标糊）或干脆没有图标。
    fn group_data(b: &[u8], secs: &[Sec], base: usize) -> Option<Vec<u8>> {
        let (_, type_sub) = entry(b, base, Some(14))?;
        let type_dir = base + (type_sub & 0x7fff_ffff) as usize;
        let named = u16le(b, type_dir + 12)? as usize;
        let mut first_named: Option<u32> = None;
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
            if first_named.is_none() {
                first_named = Some(gsub);
            }
        }
        // 没有 MAINFRAME：先用第一条命名条目（命名资源同样可能是主图标）
        if let Some(gsub) = first_named {
            if let Some(d) = leaf_data(b, secs, base, gsub) {
                return Some(d);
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

    /// 返回图标字节：优先最大 PNG；否则拼 ICO（含所有 DIB 条目）。
    pub fn extract_bytes(path: &Path) -> Option<IconBytes> {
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

        let mut best_png: Option<(u64, Vec<u8>)> = None;
        // DIB 条目：(字节, ICO 头里的宽, 高)。0 表示 256（ICO 规范）
        let mut dibs: Vec<(Vec<u8>, u8, u8)> = Vec::new();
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
                if best_png.as_ref().is_none_or(|(s, _)| score > *s) {
                    best_png = Some((score, bytes));
                }
            } else if bytes.len() > 40 {
                // BITMAPINFOHEADER: width@4, height@8（含 AND mask，故 /2）
                let w = u32le(&bytes, 4).unwrap_or(0);
                let h = u32le(&bytes, 8).unwrap_or(0) / 2;
                if w > 0 && h > 0 && w <= 256 && h <= 256 {
                    // ICO 目录里 0 表示 256
                    dibs.push((
                        bytes,
                        if w == 256 { 0 } else { w as u8 },
                        if h == 256 { 0 } else { h as u8 },
                    ));
                }
            }
        }

        if let Some((_, png)) = best_png {
            return Some(IconBytes::Png(png));
        }
        if dibs.is_empty() {
            return None;
        }
        // 拼 ICO：ICONDIR(6) + 每个条目 ICONDIRENTRY(16) + 所有 DIB 数据
        let n = dibs.len();
        if n > 255 {
            return None;
        }
        let mut ico = vec![0u8, 0, 1, 0, n as u8, 0];
        let mut cursor = 6 + n * 16;
        for (blob, w, h) in &dibs {
            ico.extend_from_slice(&[*w, *h, 0, 0]);
            ico.extend_from_slice(&1u16.to_le_bytes()); // planes
            ico.extend_from_slice(&32u16.to_le_bytes()); // bitCount
            ico.extend_from_slice(&(blob.len() as u32).to_le_bytes());
            ico.extend_from_slice(&(cursor as u32).to_le_bytes());
            cursor += blob.len();
        }
        for (blob, _, _) in &dibs {
            ico.extend_from_slice(blob);
        }
        Some(IconBytes::Ico(ico))
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// 真机验证：从系统 App 的 .icns 转出 PNG（sips 路线）
    #[test]
    fn mac_extracts_png_from_system_app() {
        let app = Path::new("/System/Applications/Calculator.app");
        if !app.exists() {
            return; // 精简系统 / CI 镜像可能没有，跳过
        }
        let out = std::env::temp_dir().join(format!("ck-mac-icon-{}.png", std::process::id()));
        let _ = std::fs::remove_file(&out);
        assert!(extract_png(app, &out).is_some(), "应能从 .app 抽到图标");
        let bytes = std::fs::read(&out).unwrap();
        assert!(bytes.len() > 1000, "PNG 不该是空壳");
        assert_eq!(&bytes[1..4], b"PNG", "应为 PNG 文件头");
        let _ = std::fs::remove_file(&out);
    }

    /// 传进去的是 .app 里的可执行文件时，也要能往上找到 bundle
    #[test]
    fn mac_resolves_bundle_from_inner_binary() {
        let bin = Path::new("/System/Applications/Calculator.app/Contents/MacOS/Calculator");
        if !bin.exists() {
            return;
        }
        let out = std::env::temp_dir().join(format!("ck-mac-icon2-{}.png", std::process::id()));
        let _ = std::fs::remove_file(&out);
        assert!(extract_png(bin, &out).is_some());
        let _ = std::fs::remove_file(&out);
    }
}
