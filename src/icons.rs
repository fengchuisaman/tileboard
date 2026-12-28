//! 图标处理：从 Windows Shell 提取程序/文件/快捷方式图标（HICON → RGBA → PNG base64）

use base64::Engine;
use std::ffi::OsStr;
use std::io::Cursor;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// 识别 UWP / 商店应用的 AUMID：
/// 支持 `shell:AppsFolder\<AUMID>`、`shell:AppsFolder/<AUMID>` 以及裸 AUMID（形如 `包族名!AppId`）
pub fn uwp_aumid(path: &str) -> Option<String> {
    let t = path.trim().trim_matches('"');
    if t.is_empty() {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    for prefix in ["shell:appsfolder\\", "shell:appsfolder/"] {
        if lower.starts_with(prefix) {
            let rest = t[prefix.len()..].trim().trim_matches('"');
            if rest.is_empty() {
                return None;
            }
            return Some(rest.to_string());
        }
    }
    // 裸 AUMID：包含 '!'，且不是文件路径
    if t.contains('!') && !t.contains('\\') && !t.contains('/') && !lower.ends_with(".exe") {
        return Some(t.to_string());
    }
    None
}

/// 提取路径对应图标，返回 PNG 的 base64；失败返回 None。
/// 程序/文件/快捷方式走 Shell 图标；UWP 商店应用通过 AppsFolder 的 IShellItemImageFactory 提取高清图标。
pub fn extract_icon_png_b64(path: &str) -> Option<String> {
    let (w, h, buf) = extract_rgba(path)?;
    encode_png_b64(w, h, buf)
}

/// 提取图标像素（RGBA）。
/// 优先通过 Shell 的 IShellItemImageFactory 取高清图标（最高 256px，对 .exe / .lnk / .url / 任意文件及 UWP 都有效）；
/// 取不到或分辨率过低时回退到 SHGetFileInfo 的 HICON（约 32~48px，放大后容易发虚）。
fn extract_rgba(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    if let Some(aumid) = uwp_aumid(path) {
        let names = [format!("shell:AppsFolder\\{aumid}"), aumid];
        if let Some(rgba) = shell_image_rgba(&names) {
            return Some(rgba);
        }
        return shell_icon_rgba(path);
    }
    if let Some(rgba) = shell_image_rgba(&[path.to_string()]) {
        if rgba.0.max(rgba.1) >= 64 {
            return Some(rgba);
        }
    }
    shell_icon_rgba(path)
}

/// 普通程序 / 文件 / 快捷方式回退方案：SHGetFileInfo 取 HICON
fn shell_icon_rgba(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
        use windows::Win32::UI::Shell::*;
        use windows::Win32::UI::WindowsAndMessaging::*;

        let w = wide(path);
        let mut shfi: SHFILEINFOW = std::mem::zeroed();
        let flags = SHGFI_ICON.0 | SHGFI_LARGEICON.0;
        let ok = SHGetFileInfoW(
            PCWSTR(w.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_FLAGS(flags),
        );
        if ok == 0 || shfi.hIcon.is_invalid() {
            return None;
        }
        let hicon = shfi.hIcon;
        let rgba = hicon_to_rgba(hicon);
        let _ = DestroyIcon(hicon);
        rgba
    }
}

/// 通过 IShellItemImageFactory 取 Shell 高清图标（请求 256px，按图标实际资源返回）
fn shell_image_rgba(names: &[String]) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::SIZE;
        use windows::Win32::Graphics::Gdi::{DeleteObject, HGDIOBJ};
        use windows::Win32::System::Com::{CoInitializeEx, IBindCtx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
        use windows::Win32::UI::Shell::{
            IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
        };

        // Shell 扩展可能需要 COM（已初始化时忽略返回码）
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);

        let mut factory: Option<IShellItemImageFactory> = None;
        for name in names {
            let w = wide(name);
            if let Ok(f) = SHCreateItemFromParsingName::<PCWSTR, Option<&IBindCtx>, IShellItemImageFactory>(
                PCWSTR(w.as_ptr()),
                None,
            ) {
                factory = Some(f);
                break;
            }
        }
        let factory = factory?;
        let hbm = factory
            .GetImage(SIZE { cx: 256, cy: 256 }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
            .ok()?;
        let rgba = hbitmap_to_rgba(hbm, true);
        let _ = DeleteObject(HGDIOBJ(hbm.0));
        rgba
    }
}

/// HBITMAP（32bpp）→ RGBA
unsafe fn hbitmap_to_rgba(hbm: windows::Win32::Graphics::Gdi::HBITMAP, premul_ok: bool) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::Graphics::Gdi::*;

    let mut bmp: BITMAP = std::mem::zeroed();
    if GetObjectW(
        HGDIOBJ(hbm.0),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bmp as *mut _ as *mut _),
    ) == 0
    {
        return None;
    }
    let w = bmp.bmWidth.max(0) as u32;
    let h = bmp.bmHeight.max(0) as u32;
    if w == 0 || h == 0 || w > 1024 || h > 1024 {
        return None;
    }
    let hdc_screen = GetDC(None);
    let hdc = CreateCompatibleDC(hdc_screen);
    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w as i32;
    bmi.bmiHeader.biHeight = -(h as i32);
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;
    let mut buf: Vec<u8> = vec![0; (w * h * 4) as usize];
    let lines = GetDIBits(
        hdc,
        hbm,
        0,
        h,
        Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    let _ = DeleteDC(hdc);
    let _ = ReleaseDC(None, hdc_screen);
    if lines == 0 {
        return None;
    }
    bgra_to_rgba(&mut buf, premul_ok);
    Some((w, h, buf))
}

/// 把 BGRA 原地转成 RGBA，并处理 alpha（全 0 时按黑色透明处理；premul_ok 时自动反预乘）
fn bgra_to_rgba(buf: &mut [u8], premul_ok: bool) {
    let mut any_alpha = false;
    let mut any_straight = false;
    for chunk in buf.chunks_exact(4) {
        let a = chunk[3];
        if a != 0 {
            any_alpha = true;
        }
        if chunk[0] > a || chunk[1] > a || chunk[2] > a {
            any_straight = true;
        }
    }
    let unpremul = premul_ok && any_alpha && !any_straight;
    for chunk in buf.chunks_exact_mut(4) {
        let b = chunk[0];
        let g = chunk[1];
        let r = chunk[2];
        let mut a = chunk[3];
        if !any_alpha {
            // 旧式无 alpha 图标：把黑色当作透明
            let empty = r == 0 && g == 0 && b == 0;
            a = if empty { 0 } else { 255 };
            chunk[0] = r;
            chunk[1] = g;
            chunk[2] = b;
            chunk[3] = a;
            continue;
        }
        if unpremul && a > 0 && a < 255 {
            chunk[0] = ((b as u32 * 255) / a as u32).min(255) as u8;
            chunk[1] = ((g as u32 * 255) / a as u32).min(255) as u8;
            chunk[2] = ((r as u32 * 255) / a as u32).min(255) as u8;
        } else {
            chunk[0] = r;
            chunk[1] = g;
            chunk[2] = b;
        }
        chunk[3] = a;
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
    let rgba = hbitmap_to_rgba(hbm_color, false);
    let _ = DeleteObject(HGDIOBJ(hbm_color.0));
    if !info.hbmMask.is_invalid() {
        let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
    }
    rgba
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
    let max = 128u32;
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

/// 快捷方式路径失效（文件被移动 / 改名）时，按同名文件在桌面与开始菜单中找回，
/// 仅用于重新提取图标（不修改磁贴保存的路径）。
fn find_shortcut_elsewhere(path: &str) -> Option<String> {
    let p = Path::new(path);
    let name = p.file_name()?.to_str()?.to_lowercase();
    let ext = p.extension()?.to_str()?.to_lowercase();
    if ext != "lnk" && ext != "url" {
        return None;
    }
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let up = std::path::PathBuf::from(profile);
        roots.push(up.join("Desktop"));
        roots.push(up.join("OneDrive").join("Desktop"));
    }
    if let Ok(public) = std::env::var("PUBLIC") {
        roots.push(std::path::PathBuf::from(public).join("Desktop"));
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        roots.push(std::path::PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(pd) = std::env::var("ProgramData") {
        roots.push(std::path::PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    fn scan(dir: &Path, name: &str, depth: usize) -> Option<std::path::PathBuf> {
        let rd = std::fs::read_dir(dir).ok()?;
        let mut dirs = Vec::new();
        for e in rd.flatten() {
            let fp = e.path();
            let fname = e.file_name().to_string_lossy().to_lowercase();
            if fp.is_file() {
                if fname == name {
                    return Some(fp);
                }
            } else if fp.is_dir() && depth < 4 {
                dirs.push(fp);
            }
        }
        for d in dirs {
            if let Some(found) = scan(&d, name, depth + 1) {
                return Some(found);
            }
        }
        None
    }
    for r in roots {
        if r.is_dir() {
            if let Some(f) = scan(&r, &name, 0) {
                return Some(f.to_string_lossy().to_string());
            }
        }
    }
    None
}

/// 按磁贴保存的路径重新提取高清图标：UWP 直接走 AppsFolder；
/// 文件路径存在直接提取；快捷方式被移动过则按同名文件在桌面 / 开始菜单找回后提取。
pub fn refresh_icon_for_path(path: &str) -> Option<String> {
    if uwp_aumid(path).is_some() {
        return extract_icon_png_b64(path);
    }
    let src = if Path::new(path).exists() {
        path.to_string()
    } else {
        find_shortcut_elsewhere(path)?
    };
    extract_icon_png_b64(&src)
}

/// 升级配置里已有的低分辨率图标（旧版用 HICON 提取的 32~48px 图标放大后发虚）：
/// 对未手动更换过图标（custom_icon=false）且边长不超过 48px 的程序磁贴，重新提取 Shell 高清图标。
/// 返回升级的图标数量。
pub fn upgrade_lowres_icons(data: &mut crate::model::AppData) -> usize {
    fn walk(tiles: &mut [crate::model::Tile]) -> usize {
        let mut n = 0;
        for t in tiles {
            match &mut t.kind {
                crate::model::TileKind::App { path, .. } => {
                    if t.custom_icon {
                        continue;
                    }
                    let Some(old) = t.icon.as_deref() else { continue };
                    let old_dim = decode_icon_b64(old).map(|(w, h, _)| w.max(h)).unwrap_or(0);
                    if old_dim == 0 || old_dim > 48 {
                        continue;
                    }
                    if let Some(new_icon) = refresh_icon_for_path(path) {
                        let new_dim = decode_icon_b64(&new_icon).map(|(w, h, _)| w.max(h)).unwrap_or(0);
                        if new_dim > old_dim {
                            t.icon = Some(new_icon);
                            n += 1;
                        }
                    }
                }
                crate::model::TileKind::Folder { children } => n += walk(children),
                _ => {}
            }
        }
        n
    }
    walk(&mut data.tiles)
}

/// 取图标平均色（用于磁贴自动配色），跳过透明与过暗/过亮像素
pub fn average_icon_color(path: &str) -> Option<[u8; 3]> {
    let (_, _, buf) = extract_rgba(path)?;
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
