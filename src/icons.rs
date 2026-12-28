//! 图标处理：从 Windows Shell 提取程序/文件/快捷方式图标（HICON → RGBA → PNG base64）

use base64::Engine;
use std::ffi::OsStr;
use std::io::Cursor;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// 提取路径对应图标，返回 PNG 的 base64；失败返回 None
pub fn extract_icon_png_b64(path: &str) -> Option<String> {
    unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
        use windows::Win32::UI::Shell::*;
        use windows::Win32::UI::WindowsAndMessaging::*;

        let w = wide(path);
        let mut shfi: SHFILEINFOW = std::mem::zeroed();
        let flags = SHGFI_ICON.0 | SHGFI_LARGEICON.0;
        let ok = SHGetFileInfoW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut shfi), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_FLAGS(flags));
        if ok == 0 || shfi.hIcon.is_invalid() {
            return None;
        }
        let hicon = shfi.hIcon;
        let rgba = hicon_to_rgba(hicon);
        let _ = DestroyIcon(hicon);
        let (w, h, buf) = rgba?;
        encode_png_b64(w, h, buf)
    }
}

unsafe fn hicon_to_rgba(hicon: windows::Win32::UI::WindowsAndMessaging::HICON) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    let mut info: ICONINFO = std::mem::zeroed();
    if GetIconInfo(hicon, &mut info).is_err() {
        return None;
    }
    let hbm_color = info.hbmColor;
    if hbm_color.is_invalid() {
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
        }
        return None;
    }

    let mut bmp: BITMAP = std::mem::zeroed();
    if GetObjectW(HGDIOBJ(hbm_color.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bmp as *mut _ as *mut _)) == 0 {
        let _ = DeleteObject(HGDIOBJ(hbm_color.0));
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
        }
        return None;
    }
    let w = bmp.bmWidth.max(0) as u32;
    let h = bmp.bmHeight.max(0) as u32;
    if w == 0 || h == 0 || w > 512 || h > 512 {
        let _ = DeleteObject(HGDIOBJ(hbm_color.0));
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
        }
        return None;
    }

    let hdc_screen = GetDC(None);
    let hdc = CreateCompatibleDC(hdc_screen);
    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w as i32;
    bmi.bmiHeader.biHeight = -(h as i32); // top-down
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;

    let mut buf: Vec<u8> = vec![0; (w * h * 4) as usize];
    let lines = GetDIBits(
        hdc,
        hbm_color,
        0,
        h,
        Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    let _ = DeleteDC(hdc);
    let _ = ReleaseDC(None, hdc_screen);
    let _ = DeleteObject(HGDIOBJ(hbm_color.0));
    if !info.hbmMask.is_invalid() {
        let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
    }
    if lines == 0 {
        return None;
    }

    // BGRA -> RGBA
    let mut any_alpha = false;
    for chunk in buf.chunks_exact_mut(4) {
        let b = chunk[0];
        let g = chunk[1];
        let r = chunk[2];
        let a = chunk[3];
        chunk[0] = r;
        chunk[1] = g;
        chunk[2] = b;
        if a != 0 {
            any_alpha = true;
        }
    }
    if !any_alpha {
        // 旧式无 alpha 图标：把黑色当作透明
        for chunk in buf.chunks_exact_mut(4) {
            let empty = chunk[0] == 0 && chunk[1] == 0 && chunk[2] == 0;
            chunk[3] = if empty { 0 } else { 255 };
        }
    }
    Some((w, h, buf))
}

pub fn encode_png_b64(w: u32, h: u32, rgba: Vec<u8>) -> Option<String> {
    let img = image::RgbaImage::from_raw(w, h, rgba)?;
    let mut cur = Cursor::new(Vec::<u8>::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut cur, image::ImageFormat::Png)
        .ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(cur.into_inner()))
}

/// 把用户选择的图片文件（png/ico/jpg/bmp）转成 64px 图标 base64
pub fn image_file_to_icon_b64(path: &Path) -> Option<String> {
    let img = image::open(path).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let max = 64u32;
    let img = if w > max || h > max {
        image::imageops::resize(&img, max, max, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let (w, h) = img.dimensions();
    encode_png_b64(w, h, img.into_raw())
}

/// 解码 base64 PNG 为 RGBA 像素，用于创建 egui 纹理
pub fn decode_icon_b64(b64: &str) -> Option<(u32, u32, Vec<u8>)> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((w, h, img.into_raw()))
}

/// 给配置里缺少图标的程序/文件磁贴补全图标与配色（递归处理文件夹子项）
pub fn fill_icons(data: &mut crate::model::AppData) {
    for t in data.tiles.iter_mut() {
        fill_tile(t);
    }
}

fn fill_tile(t: &mut crate::model::Tile) {
    match &mut t.kind {
        crate::model::TileKind::App { path, .. } => {
            if t.icon.is_none() {
                if let Some(ic) = extract_icon_png_b64(path) {
                    t.icon = Some(ic);
                }
            }
            if t.color.trim().is_empty() {
                if let Some(avg) = average_icon_color(path) {
                    t.color = crate::model::rgb_to_hex(crate::model::mix_color(avg, [10, 10, 10], 0.28));
                }
            }
        }
        crate::model::TileKind::Folder { children } => {
            for c in children.iter_mut() {
                fill_tile(c);
            }
        }
        _ => {}
    }
}

/// 取图标平均色（用于磁贴自动配色），跳过透明与过暗/过亮像素
pub fn average_icon_color(path: &str) -> Option<[u8; 3]> {
    unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
        use windows::Win32::UI::Shell::*;
        use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

        let w = wide(path);
        let mut shfi: SHFILEINFOW = std::mem::zeroed();
        let flags = SHGFI_ICON.0 | SHGFI_LARGEICON.0;
        let ok = SHGetFileInfoW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut shfi), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_FLAGS(flags));
        if ok == 0 || shfi.hIcon.is_invalid() {
            return None;
        }
        let hicon = shfi.hIcon;
        let rgba = hicon_to_rgba(hicon);
        let _ = DestroyIcon(hicon);
        let (_, _, buf) = rgba?;
        let mut sum = [0u64; 3];
        let mut n = 0u64;
        for chunk in buf.chunks_exact(4) {
            if chunk[3] < 160 {
                continue;
            }
            let (r, g, b) = (chunk[0] as i32, chunk[1] as i32, chunk[2] as i32);
            let mx = r.max(g).max(b);
            let mn = r.min(g).min(b);
            // 排除纯白/纯黑/浅灰背景像素
            if mx - mn < 24 {
                continue;
            }
            if mx < 40 {
                continue;
            }
            sum[0] += r as u64;
            sum[1] += g as u64;
            sum[2] += b as u64;
            n += 1;
        }
        if n < 20 {
            return None;
        }
        Some([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8])
    }
}
