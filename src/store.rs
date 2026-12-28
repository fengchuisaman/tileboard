use crate::model::AppData;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const CONFIG_FILE: &str = "config.json";
pub const DATA_VERSION: u32 = 1;

/// 引导配置：记录自定义数据目录（数据目录本身不能存自己的位置）
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Bootstrap {
    /// 自定义数据目录；None 表示默认（软件安装目录下的 Data）
    #[serde(default)]
    pub data_dir: Option<String>,
}

/// 导出文件外层结构
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExportFile {
    pub app: String,
    pub version: u32,
    pub exported_at: String,
    pub data: AppData,
}

pub fn appdata_dir() -> PathBuf {
    match std::env::var("APPDATA") {
        Ok(v) => PathBuf::from(v).join("TileBoard"),
        Err(_) => exe_dir().join("TileBoardData"),
    }
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn bootstrap_path() -> PathBuf {
    appdata_dir().join("bootstrap.json")
}

pub fn load_bootstrap() -> Bootstrap {
    let p = bootstrap_path();
    match fs::read_to_string(&p) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
        Err(_) => Bootstrap::default(),
    }
}

pub fn save_bootstrap(b: &Bootstrap) -> Result<(), String> {
    let dir = appdata_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("创建引导目录失败: {e}"))?;
    let s = serde_json::to_string_pretty(b).map_err(|e| e.to_string())?;
    fs::write(bootstrap_path(), s).map_err(|e| format!("写入引导配置失败: {e}"))
}

/// 默认数据目录：软件（exe）所在目录下的 Data 文件夹
pub fn default_data_dir() -> PathBuf {
    exe_dir().join("Data")
}

/// 解析最终数据目录：自定义优先，否则默认。返回 (目录, 是否自定义)
pub fn resolve_data_dir(boot: &Bootstrap) -> (PathBuf, bool) {
    if let Some(d) = boot.data_dir.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        (PathBuf::from(d), true)
    } else {
        (default_data_dir(), false)
    }
}

/// 确保目录可写；不可写时回退到 %APPDATA%\TileBoard\Data
pub fn ensure_dir_writable(dir: &Path) -> Result<PathBuf, String> {
    let probe = dir.join(".write_test");
    let try_write = || -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        fs::write(&probe, b"ok")?;
        let _ = fs::remove_file(&probe);
        Ok(())
    };
    match try_write() {
        Ok(()) => Ok(dir.to_path_buf()),
        Err(e) => {
            let fb = appdata_dir().join("Data");
            if fb != dir {
                if try_write_in(&fb).is_ok() {
                    return Ok(fb);
                }
            }
            Err(format!("数据目录不可写: {} ({e})", dir.display()))
        }
    }
}

fn try_write_in(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let probe = dir.join(".write_test");
    fs::write(&probe, b"ok")?;
    let _ = fs::remove_file(&probe);
    Ok(())
}

pub fn load_data(dir: &Path) -> (AppData, bool) {
    let path = dir.join(CONFIG_FILE);
    match fs::read_to_string(&path) {
        Ok(s) => match serde_json::from_str::<AppData>(&s) {
            Ok(mut d) => {
                // 兼容/修复：保证版本号
                if d.version == 0 {
                    d.version = DATA_VERSION;
                }
                (d, true)
            }
            Err(e) => {
                // 损坏文件备份，避免覆盖用户数据
                let _ = fs::rename(&path, dir.join(format!(
                    "config.corrupt-{}.json",
                    chrono::Local::now().format("%Y%m%d-%H%M%S")
                )));
                eprintln!("配置文件损坏，已备份并重置: {e}");
                (AppData::default(), false)
            }
        },
        Err(_) => (AppData::default(), false),
    }
}

/// 原子写入：先写临时文件，保留 .bak，再替换
pub fn save_data(dir: &Path, data: &AppData) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("创建数据目录失败: {e}"))?;
    let path = dir.join(CONFIG_FILE);
    let tmp = dir.join("config.json.tmp");
    let s = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    fs::write(&tmp, &s).map_err(|e| format!("写入临时文件失败: {e}"))?;
    if path.exists() {
        let _ = fs::copy(&path, dir.join("config.json.bak"));
    }
    fs::rename(&tmp, &path).map_err(|e| format!("替换配置文件失败: {e}"))?;
    Ok(())
}

/// 导出：写入带版本号与时间戳的 JSON
pub fn export_to_path(path: &Path, data: &AppData) -> Result<(), String> {
    let file = ExportFile {
        app: "TileBoard".into(),
        version: DATA_VERSION,
        exported_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        data: data.clone(),
    };
    let s = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    fs::write(path, s).map_err(|e| format!("写入导出文件失败: {e}"))
}

/// 解析导入文件：兼容外层 ExportFile 或裸 AppData
pub fn parse_import(s: &str) -> Result<AppData, String> {
    let v: serde_json::Value = serde_json::from_str(s).map_err(|e| format!("JSON 解析失败: {e}"))?;
    if v.get("data").is_some() && v.get("app").is_some() {
        let ef: ExportFile = serde_json::from_value(v).map_err(|e| format!("导入文件格式不正确: {e}"))?;
        if ef.app != "TileBoard" {
            return Err("不是 TileBoard 导出的数据文件".into());
        }
        Ok(ef.data)
    } else if v.get("tiles").is_some() {
        let d: AppData = serde_json::from_value(v).map_err(|e| format!("导入文件格式不正确: {e}"))?;
        Ok(d)
    } else {
        Err("不是有效的 TileBoard 数据文件（缺少 tiles 字段）".into())
    }
}

/// 合并导入：把 imported 的磁贴与待办追加进 base（重新分配 id 避免冲突，并规范化布局）
/// 返回 (新增磁贴数, 新增待办数)
pub fn merge_data(base: &mut AppData, imported: &mut AppData) -> (usize, usize) {
    use crate::layout;
    use crate::model::TileKind;
    let mut added_tiles = 0usize;
    fn reassign_ids(t: &mut crate::model::Tile) {
        t.id = crate::model::Tile::new_id();
        if let TileKind::Folder { children } = &mut t.kind {
            for c in children.iter_mut() {
                reassign_ids(c);
            }
        }
    }
    for mut t in imported.tiles.drain(..) {
        reassign_ids(&mut t);
        base.tiles.push(t);
        added_tiles += 1;
    }
    let mut added_todos = 0usize;
    for mut td in imported.todos.drain(..) {
        td.id = crate::model::Tile::new_id();
        base.todos.push(td);
        added_todos += 1;
    }
    layout::normalize_tiles(&mut base.tiles, base.settings.columns.clamp(4, 10));
    (added_tiles, added_todos)
}

/// 设置开机自启（写 HKCU\...\Run）
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let path = r"Software\Microsoft\Windows\CurrentVersion\Run";
        let (key, _) = hkcu.create_subkey(path).map_err(|e| format!("打开注册表失败: {e}"))?;
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            // 开机自启时只驻留托盘，不弹出面板
            let cmd = format!("\"{}\" --hidden", exe.display());
            key.set_value("TileBoard", &cmd).map_err(|e| format!("写入自启注册表失败: {e}"))?;
        } else {
            let _ = key.delete_value("TileBoard");
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Err("仅支持 Windows".into())
    }
}

pub fn is_autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run") {
            return key.get_value::<String, _>("TileBoard").is_ok();
        }
        false
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// 读取系统主题：true = 浅色
pub fn system_is_light() -> bool {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") {
            if let Ok(v) = key.get_value::<u32, _>("AppsUseLightTheme") {
                return v != 0;
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Tile, TileKind, TileSize, TodoItem};

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tileboard_test_{tag}_{}", uuid::Uuid::new_v4()));
        let _ = fs::create_dir_all(&d);
        d
    }

    fn sample() -> AppData {
        let mut d = AppData::default();
        d.settings.hotkey = "Ctrl+Alt+K".into();
        d.settings.theme = crate::model::ThemeMode::Light;
        d.tiles.push(Tile::new_url("https://example.com", "示例".into()));
        d.tiles.push(Tile {
            id: Tile::new_id(),
            title: "工具".into(),
            kind: TileKind::Folder {
                children: vec![Tile::new_app(r"C:/Windows/notepad.exe", "", "记事本".into())],
            },
            size: TileSize::MEDIUM,
            col: 2,
            row: 0,
            color: "#123456".into(),
            icon: None,
            custom_icon: false,
        });
        d.todos.push(TodoItem::new("写文档"));
        d
    }

    #[test]
    fn save_load_roundtrip_and_backup() {
        let dir = tmp_dir("roundtrip");
        let data = sample();
        save_data(&dir, &data).unwrap();
        save_data(&dir, &data).unwrap(); // 第二次应生成 .bak
        assert!(dir.join("config.json").exists());
        assert!(dir.join("config.json.bak").exists());
        let (loaded, existed) = load_data(&dir);
        assert!(existed);
        assert_eq!(loaded.settings.hotkey, "Ctrl+Alt+K");
        assert_eq!(loaded.tiles.len(), 2);
        assert_eq!(loaded.todos.len(), 1);
        match &loaded.tiles[1].kind {
            TileKind::Folder { children } => assert_eq!(children.len(), 1),
            _ => panic!("类型错误"),
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_config_is_backed_up_and_reset() {
        let dir = tmp_dir("corrupt");
        fs::write(dir.join("config.json"), b"{ not valid json").unwrap();
        let (d, existed) = load_data(&dir);
        assert!(!existed);
        assert_eq!(d.tiles.len(), 0);
        let has_backup = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().starts_with("config.corrupt-"));
        assert!(has_backup, "损坏文件应被备份");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_and_parse_roundtrip() {
        let dir = tmp_dir("export");
        let p = dir.join("backup.json");
        let data = sample();
        export_to_path(&p, &data).unwrap();
        let s = fs::read_to_string(&p).unwrap();
        let parsed = parse_import(&s).unwrap();
        assert_eq!(parsed.settings.hotkey, "Ctrl+Alt+K");
        assert_eq!(parsed.tiles.len(), 2);
        assert_eq!(parsed.todos[0].text, "写文档");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_raw_appdata_is_accepted() {
        let data = sample();
        let raw = serde_json::to_string(&data).unwrap();
        let parsed = parse_import(&raw).unwrap();
        assert_eq!(parsed.tiles.len(), 2);
    }

    #[test]
    fn parse_invalid_is_rejected() {
        assert!(parse_import("{}").is_err());
        assert!(parse_import("hello").is_err());
        assert!(parse_import(r#"{"app":"Other","version":1,"exported_at":"","data":{}}"#).is_err());
    }

    #[test]
    fn resolve_dir_prefers_custom() {
        let boot = Bootstrap { data_dir: Some("D://MyData".into()) };
        let (d, custom) = resolve_data_dir(&boot);
        assert_eq!(d, PathBuf::from("D://MyData"));
        assert!(custom);
        let (d2, custom2) = resolve_data_dir(&Bootstrap::default());
        assert!(!custom2);
        assert!(d2.ends_with("Data"));
    }

    #[test]
    fn nested_folder_roundtrip_and_unique_ids() {
        let mut d = AppData::default();
        let mut inner = Tile::new_folder("内层");
        inner.kind = TileKind::Folder {
            children: vec![Tile::new_url("https://example.com", "示例".into())],
        };
        let mut outer = Tile::new_folder("外层");
        outer.kind = TileKind::Folder { children: vec![inner] };
        d.tiles.push(outer);

        let dir = tmp_dir("nested");
        save_data(&dir, &d).unwrap();
        let (loaded, _) = load_data(&dir);
        let outer = &loaded.tiles[0];
        let inner = &outer.children().unwrap()[0];
        assert!(inner.is_folder());
        assert_eq!(inner.children().unwrap().len(), 1);
        assert_eq!(inner.children().unwrap()[0].title, "示例");

        let mut base = AppData::default();
        let mut imported = loaded.clone();
        merge_data(&mut base, &mut imported);
        let mut ids = std::collections::HashSet::new();
        fn collect(t: &Tile, ids: &mut std::collections::HashSet<String>) {
            assert!(ids.insert(t.id.clone()), "嵌套磁贴 id 应唯一");
            if let Some(ch) = t.children() {
                for c in ch {
                    collect(c, ids);
                }
            }
        }
        for t in &base.tiles {
            collect(t, &mut ids);
        }
        assert_eq!(ids.len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merge_adds_with_unique_ids() {
        let mut base = sample();
        let base_count = base.tiles.len();
        let mut imported = sample();
        let (nt, nd) = merge_data(&mut base, &mut imported);
        assert_eq!(nt, 2);
        assert_eq!(nd, 1);
        assert_eq!(base.tiles.len(), base_count + 2);
        assert_eq!(base.todos.len(), 2);
        let ids: std::collections::HashSet<&str> = base.tiles.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids.len(), base.tiles.len(), "磁贴 id 应唯一");
        // 合并后布局无重叠
        let cols = base.settings.columns;
        let mut occ = std::collections::HashSet::new();
        for t in &base.tiles {
            let (w, h) = t.size.cells();
            assert!(t.col + w <= cols);
            for x in t.col..t.col + w {
                for y in t.row..t.row + h {
                    assert!(occ.insert((x, y)), "合并后出现重叠");
                }
            }
        }
    }
}
