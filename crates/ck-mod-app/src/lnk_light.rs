//! 容错 .lnk 解析：只取「目标路径 / 工作目录 / 图标位置」三个字段。
//!
//! 为什么需要这一层：`lnk` 0.6 在解析 LinkInfo 的 VolumeID 时，把卷标
//! 硬编成 **CP1252** 解码；中文 Windows 的卷标是 GBK 的「本地磁盘」
//! （字节 `B1 BE B5 D8 B4 C5 C5 CC`），CP1252 解不出来 → 整个文件 `open()` 失败。
//! 于是这类快捷方式拿不到 target，图标链路整条断掉（.lnk 又禁止走 GDI 兜底，
//! 因为 SHGetFileInfoW 会给快捷方式叠小箭头），表现就是「这个应用没有图标」。
//!
//! 这层只做「够用」的解析：跳过 IDList、读 LinkInfo 的 LocalBasePath + CommonPathSuffix、
//! 读 StringData 里的 RELATIVE_PATH / WORKING_DIR / ICON_LOCATION，全程不对任何字段报错。
//! 不解析 ItemIDList、不看卷标 —— 那些与「图标从哪个 exe 取」无关。

use std::path::Path;

#[derive(Debug, Default)]
pub struct LnkInfo {
    /// 绝对目标路径（LocalBasePath + CommonPathSuffix，未展开环境变量）
    pub target: Option<String>,
    /// 相对路径（相对快捷方式所在目录）
    pub relative: Option<String>,
    pub working_dir: Option<String>,
    /// 图标位置，可能带 `,0` 索引
    pub icon: Option<String>,
}

const HEADER_SIZE: usize = 0x4c;
const F_IDLIST: u32 = 0x01;
const F_LINKINFO: u32 = 0x02;
const F_NAME: u32 = 0x04;
const F_RELATIVE: u32 = 0x08;
const F_WORKDIR: u32 = 0x10;
const F_ARGS: u32 = 0x20;
const F_ICON: u32 = 0x40;
const F_UNICODE: u32 = 0x80;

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

/// NUL 结尾的 UTF-16LE 字符串
fn cstr_utf16(b: &[u8], off: usize) -> Option<String> {
    let mut units = Vec::new();
    let mut i = off;
    loop {
        let u = u16le(b, i)?;
        if u == 0 {
            break;
        }
        units.push(u);
        i += 2;
        if units.len() > 4096 {
            return None;
        }
    }
    Some(String::from_utf16_lossy(&units))
}

/// NUL 结尾的 ANSI 字符串：Windows 上是系统代码页（中文机器 = GBK），其它平台按 UTF-8 尽力解
fn cstr_ansi(b: &[u8], off: usize) -> Option<String> {
    let mut end = off;
    while *b.get(end)? != 0 {
        end += 1;
        if end - off > 8192 {
            return None;
        }
    }
    Some(decode_ansi(b.get(off..end)?))
}

#[cfg(windows)]
fn decode_ansi(raw: &[u8]) -> String {
    if raw.is_ascii() {
        return String::from_utf8_lossy(raw).to_string();
    }
    use windows::Win32::Globalization::{MultiByteToWideChar, CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
    unsafe {
        let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
        let need = MultiByteToWideChar(CP_ACP, flags, raw, None);
        if need > 0 {
            let mut buf = vec![0u16; need as usize];
            let got = MultiByteToWideChar(CP_ACP, flags, raw, Some(&mut buf));
            if got > 0 {
                buf.truncate(got as usize);
                return String::from_utf16_lossy(&buf);
            }
        }
    }
    String::from_utf8_lossy(raw).to_string()
}

#[cfg(not(windows))]
fn decode_ansi(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw).to_string()
}

/// 读 LinkInfo：只关心 LocalBasePath 与 CommonPathSuffix（优先 Unicode 变体）
fn link_info_target(b: &[u8], base: usize) -> Option<String> {
    let header_size = u32le(b, base + 4)? as usize;
    let lbp = u32le(b, base + 16)? as usize;
    let cps = u32le(b, base + 24)? as usize;
    let (mut lbp_u, mut cps_u) = (0usize, 0usize);
    if header_size >= 0x24 {
        lbp_u = u32le(b, base + 28)? as usize;
        cps_u = u32le(b, base + 32)? as usize;
    }
    let base_path = if lbp_u != 0 {
        cstr_utf16(b, base.checked_add(lbp_u)?)?
    } else if lbp != 0 {
        cstr_ansi(b, base.checked_add(lbp)?)?
    } else {
        String::new()
    };
    let suffix = if cps_u != 0 {
        cstr_utf16(b, base.checked_add(cps_u)?)?
    } else if cps != 0 {
        cstr_ansi(b, base.checked_add(cps)?)?
    } else {
        String::new()
    };
    if base_path.is_empty() {
        return None;
    }
    Some(format!("{base_path}{suffix}"))
}

/// 解析 .lnk；结构不完整就返回已经拿到的部分，绝不 panic。
pub fn parse(path: &Path) -> Option<LnkInfo> {
    let b = std::fs::read(path).ok()?;
    if u32le(&b, 0)? as usize != HEADER_SIZE {
        return None;
    }
    let flags = u32le(&b, 0x14)?;
    let unicode = flags & F_UNICODE != 0;
    let mut cur = HEADER_SIZE;

    if flags & F_IDLIST != 0 {
        let n = u16le(&b, cur)? as usize;
        cur = cur.checked_add(2 + n)?;
    }

    let mut info = LnkInfo::default();
    if flags & F_LINKINFO != 0 {
        info.target = link_info_target(&b, cur);
        cur = cur.checked_add(u32le(&b, cur)? as usize)?;
    }

    for bit in [F_NAME, F_RELATIVE, F_WORKDIR, F_ARGS, F_ICON] {
        if flags & bit == 0 {
            continue;
        }
        let count = u16le(&b, cur)? as usize;
        cur += 2;
        let width = if unicode { 2 } else { 1 };
        let raw = b.get(cur..cur.checked_add(count * width)?)?;
        cur += count * width;
        let text = if unicode {
            let mut units = Vec::with_capacity(count);
            for i in 0..count {
                units.push(u16le(raw, i * 2)?);
            }
            String::from_utf16_lossy(&units)
        } else {
            decode_ansi(raw)
        };
        match bit {
            F_RELATIVE => info.relative = Some(text),
            F_WORKDIR => info.working_dir = Some(text),
            F_ICON => info.icon = Some(text),
            _ => {}
        }
    }

    // 没有绝对目标时，用「相对路径 + 快捷方式所在目录」推一个
    if info.target.is_none() {
        if let Some(rel) = info.relative.clone() {
            if let Some(parent) = path.parent() {
                let joined = parent.join(rel.replace('/', "\\"));
                if joined.is_file() {
                    info.target = Some(joined.to_string_lossy().to_string());
                }
            }
        }
    }
    Some(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 造一个最小 .lnk：LinkInfo(带 GBK 卷标) + Unicode WORKING_DIR
    fn build_fixture(target: &str, workdir: &str, unicode: bool) -> Vec<u8> {
        let mut b = vec![0u8; HEADER_SIZE];
        b[0..4].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
        // CLSID(16) 留空，flags 在 0x14
        let mut flags = F_LINKINFO | F_WORKDIR;
        if unicode {
            flags |= F_UNICODE;
        }
        b[0x14..0x18].copy_from_slice(&flags.to_le_bytes());

        // LinkInfo：hsize=0x1C，LocalBasePath 指向字符串本体
        let path_bytes = target.as_bytes();
        let vol: &[u8] = &[0xb1, 0xbe, 0xb5, 0xd8, 0xb4, 0xc5, 0xc5, 0xcc, 0]; // GBK「本地磁盘」
        let hsize = 0x1cu32;
        let vol_off = hsize; // 卷标紧跟头
        let lbp_off = vol_off + vol.len() as u32;
        let li_size = lbp_off + path_bytes.len() as u32 + 1;
        b.extend_from_slice(&li_size.to_le_bytes());
        b.extend_from_slice(&hsize.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes()); // VolumeIDAndLocalBasePath
        b.extend_from_slice(&vol_off.to_le_bytes());
        b.extend_from_slice(&lbp_off.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes()); // CommonNetworkRelativeLink
        b.extend_from_slice(&0u32.to_le_bytes()); // CommonPathSuffix
        b.extend_from_slice(vol);
        b.extend_from_slice(path_bytes);
        b.push(0);

        // StringData：WORKING_DIR
        b.push(((workdir.len()) & 0xff) as u8);
        b.push(((workdir.len() >> 8) & 0xff) as u8);
        if unicode {
            for u in workdir.encode_utf16() {
                b.extend_from_slice(&u.to_le_bytes());
            }
        } else {
            b.extend_from_slice(workdir.as_bytes());
        }
        b
    }

    #[test]
    fn parses_linkinfo_and_stringdata() {
        let dir = std::env::temp_dir().join(format!("ck-lnklight-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        for unicode in [true, false] {
            let p = dir.join(if unicode { "u.lnk" } else { "a.lnk" });
            std::fs::write(
                &p,
                build_fixture("D:\\Apps\\Weixin\\Weixin.exe", "D:\\Apps\\Weixin", unicode),
            )
            .unwrap();
            let info = parse(&p).unwrap_or_else(|| panic!("parse {p:?}"));
            assert_eq!(
                info.target.as_deref(),
                Some("D:\\Apps\\Weixin\\Weixin.exe"),
                "unicode={unicode}"
            );
            assert_eq!(info.working_dir.as_deref(), Some("D:\\Apps\\Weixin"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 真实样本：中文卷标的开始菜单快捷方式（lnk crate 在这上面会整文件失败）
    #[test]
    fn parses_real_lnk_with_gbk_volume_label() {
        let p = Path::new(
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\微信（测试版）\微信（测试版）.lnk",
        );
        if !p.exists() {
            return; // 没装这个程序的环境跳过
        }
        let info = parse(p).expect("tolerant parse");
        let target = info.target.unwrap_or_default();
        assert!(target.to_lowercase().ends_with(".exe"), "target={target}");
        assert!(std::path::Path::new(&target).exists(), "target not found: {target}");
    }
}
