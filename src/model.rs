use serde::{Deserialize, Serialize};

/// 磁贴尺寸（以网格单元格计，可任意设置宽高）
///
/// 兼容旧配置：序列化时预设尺寸写成 "small"/"medium"/"wide"/"large"，
/// 其他尺寸写成 `{"w":3,"h":2}`；反序列化三种形式都接受。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TileSize {
    pub w: u32,
    pub h: u32,
}

impl TileSize {
    pub const MAX_W: u32 = 10;
    pub const MAX_H: u32 = 8;

    pub const SMALL: TileSize = TileSize { w: 1, h: 1 };
    pub const MEDIUM: TileSize = TileSize { w: 2, h: 2 };
    pub const WIDE: TileSize = TileSize { w: 4, h: 2 };
    pub const LARGE: TileSize = TileSize { w: 4, h: 4 };
    pub const ALL: [TileSize; 4] = [Self::SMALL, Self::MEDIUM, Self::WIDE, Self::LARGE];

    pub fn new(w: u32, h: u32) -> Self {
        TileSize {
            w: w.clamp(1, Self::MAX_W),
            h: h.clamp(1, Self::MAX_H),
        }
    }

    pub fn cells(self) -> (u32, u32) {
        (self.w, self.h)
    }

    /// 预设名称；自定义尺寸返回 None
    pub fn name(self) -> Option<&'static str> {
        match self {
            Self::SMALL => Some("small"),
            Self::MEDIUM => Some("medium"),
            Self::WIDE => Some("wide"),
            Self::LARGE => Some("large"),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self.name() {
            Some("small") => "小",
            Some("medium") => "中",
            Some("wide") => "宽",
            Some("large") => "大",
            _ => "自定义",
        }
    }

    /// "3×2" 形式的尺寸文本
    pub fn size_text(self) -> String {
        format!("{}×{}", self.w, self.h)
    }
}

impl Serialize for TileSize {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        if let Some(n) = self.name() {
            return s.serialize_str(n);
        }
        let mut st = s.serialize_struct("TileSize", 2)?;
        st.serialize_field("w", &self.w)?;
        st.serialize_field("h", &self.h)?;
        st.end()
    }
}

impl<'de> Deserialize<'de> for TileSize {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct SizeVisitor;
        impl<'de> serde::de::Visitor<'de> for SizeVisitor {
            type Value = TileSize;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("尺寸名称（small/medium/wide/large）、\"宽x高\" 文本或 {w,h} 对象")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<TileSize, E> {
                match v {
                    "small" => Ok(TileSize::SMALL),
                    "medium" => Ok(TileSize::MEDIUM),
                    "wide" => Ok(TileSize::WIDE),
                    "large" => Ok(TileSize::LARGE),
                    other => {
                        let lower = other.to_ascii_lowercase();
                        if let Some((a, b)) = lower.split_once('x') {
                            if let (Ok(w), Ok(h)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) {
                                return Ok(TileSize::new(w, h));
                            }
                        }
                        Err(E::unknown_variant(other, &["small", "medium", "wide", "large"]))
                    }
                }
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut m: A) -> Result<TileSize, A::Error> {
                let mut w: Option<u32> = None;
                let mut h: Option<u32> = None;
                while let Some(k) = m.next_key::<String>()? {
                    match k.as_str() {
                        "w" | "cols" | "width" => w = Some(m.next_value()?),
                        "h" | "rows" | "height" => h = Some(m.next_value()?),
                        _ => {
                            let _: serde::de::IgnoredAny = m.next_value()?;
                        }
                    }
                }
                Ok(TileSize::new(w.unwrap_or(2), h.unwrap_or(2)))
            }
        }
        d.deserialize_any(SizeVisitor)
    }
}

/// 磁贴类型
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TileKind {
    /// 程序 / 文件 / 快捷方式 / 文件夹路径
    App {
        path: String,
        #[serde(default)]
        args: String,
    },
    /// 网址
    Url { url: String },
    /// 磁贴文件夹（内部子磁贴不占主网格位置）
    Folder {
        #[serde(default)]
        children: Vec<Tile>,
    },
    /// 实时时钟
    Clock,
    /// 待办事项
    Todo,
}

impl TileKind {
    pub fn type_label(&self) -> &'static str {
        match self {
            TileKind::App { .. } => "程序/文件",
            TileKind::Url { .. } => "网址",
            TileKind::Folder { .. } => "文件夹",
            TileKind::Clock => "时钟",
            TileKind::Todo => "待办事项",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Tile {
    pub id: String,
    pub title: String,
    pub kind: TileKind,
    pub size: TileSize,
    #[serde(default)]
    pub col: u32,
    #[serde(default)]
    pub row: u32,
    /// 磁贴背景色 "#RRGGBB"，空串表示按标题自动取色
    #[serde(default)]
    pub color: String,
    /// 图标：base64 PNG（自包含，随导入导出迁移）
    #[serde(default)]
    pub icon: Option<String>,
    /// 是否用户手动选择的图标（true 时启动不再自动替换为 Shell 提取的图标）
    #[serde(default)]
    pub custom_icon: bool,
}

impl Tile {
    pub fn new_id() -> String {
        uuid::Uuid::new_v4().to_string()
    }

    pub fn new_app(path: &str, args: &str, title: String) -> Tile {
        Tile {
            id: Self::new_id(),
            title: title.clone(),
            kind: TileKind::App {
                path: path.to_string(),
                args: args.to_string(),
            },
            size: TileSize::MEDIUM,
            col: 0,
            row: 0,
            color: auto_color(&title),
            icon: None,
            custom_icon: false,
        }
    }

    pub fn new_url(url: &str, title: String) -> Tile {
        Tile {
            id: Self::new_id(),
            title: title.clone(),
            kind: TileKind::Url {
                url: url.to_string(),
            },
            size: TileSize::MEDIUM,
            col: 0,
            row: 0,
            color: auto_color(&title),
            icon: None,
            custom_icon: false,
        }
    }

    pub fn new_folder(title: &str) -> Tile {
        Tile {
            id: Self::new_id(),
            title: title.to_string(),
            kind: TileKind::Folder {
                children: Vec::new(),
            },
            size: TileSize::MEDIUM,
            col: 0,
            row: 0,
            color: auto_color(title),
            icon: None,
            custom_icon: false,
        }
    }

    pub fn new_clock() -> Tile {
        Tile {
            id: Self::new_id(),
            title: "时钟".into(),
            kind: TileKind::Clock,
            size: TileSize::MEDIUM,
            col: 0,
            row: 0,
            color: "#0078d7".into(),
            icon: None,
            custom_icon: false,
        }
    }

    pub fn new_todo() -> Tile {
        Tile {
            id: Self::new_id(),
            title: "待办事项".into(),
            kind: TileKind::Todo,
            size: TileSize::MEDIUM,
            col: 0,
            row: 0,
            color: "#008272".into(),
            icon: None,
            custom_icon: false,
        }
    }

    pub fn is_folder(&self) -> bool {
        matches!(self.kind, TileKind::Folder { .. })
    }

    /// 是否可以放进文件夹（程序 / 文件 / 快捷方式 / 网址 / 其他文件夹）
    pub fn can_be_in_folder(&self) -> bool {
        matches!(
            self.kind,
            TileKind::App { .. } | TileKind::Url { .. } | TileKind::Folder { .. }
        )
    }

    /// 文件夹的子磁贴列表；非文件夹返回 None
    pub fn children(&self) -> Option<&Vec<Tile>> {
        match &self.kind {
            TileKind::Folder { children } => Some(children),
            _ => None,
        }
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Tile>> {
        match &mut self.kind {
            TileKind::Folder { children } => Some(children),
            _ => None,
        }
    }

    /// 用于查找/匹配的副标题
    pub fn subtitle(&self) -> String {
        match &self.kind {
            TileKind::App { path, .. } => path.clone(),
            TileKind::Url { url } => url.clone(),
            TileKind::Folder { children } => format!("{} 个项目", children.len()),
            TileKind::Clock => "实时时钟".into(),
            TileKind::Todo => "待办事项".into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Dark,
    Light,
    System,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Dark => "深色",
            ThemeMode::Light => "浅色",
            ThemeMode::System => "跟随系统",
        }
    }
    pub const ALL: [ThemeMode; 3] = [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System];
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Settings {
    /// 呼出/收起面板的全局快捷键，例如 "Ctrl+Alt+Space"
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    #[serde(default = "default_theme")]
    pub theme: ThemeMode,
    /// 主色 "#RRGGBB"（用于强调按钮、焦点等）
    #[serde(default = "default_accent")]
    pub accent: String,
    /// 面板背景不透明度 0.5 ~ 1.0
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    /// 网格列数（4 ~ 10）
    #[serde(default = "default_columns")]
    pub columns: u32,
    /// 磁贴间距（像素）
    #[serde(default = "default_gap")]
    pub gap: f32,
    /// 磁贴圆角（像素）
    #[serde(default = "default_radius")]
    pub radius: f32,
    /// 失焦自动收起
    #[serde(default = "default_true")]
    pub close_on_blur: bool,
    /// 开机自启
    #[serde(default)]
    pub autostart: bool,
    /// 布局动画
    #[serde(default = "default_true")]
    pub animations: bool,
    /// 面板窗口位置（物理像素左上角）；None 表示每次居中出现
    #[serde(default)]
    pub window_pos: Option<[i32; 2]>,
    /// 面板整体缩放比例（0.5 ~ 2.5）；None 表示默认缩放（100%）
    #[serde(default)]
    pub window_scale: Option<f32>,
    /// 拖动边框/右下角自由调整后的窗口物理尺寸 [w, h]；None 表示跟随内容自动大小
    #[serde(default)]
    pub window_size: Option<[i32; 2]>,
    /// 是否置顶（记住到配置，下次启动恢复）
    #[serde(default)]
    pub pinned: bool,
    /// 打开文件夹浮层时放大子磁贴、尽量铺满弹窗空间（方便查找点击）
    #[serde(default)]
    pub folder_enlarge_tiles: bool,
}

fn default_hotkey() -> String {
    "Ctrl+Alt+Space".into()
}
fn default_theme() -> ThemeMode {
    ThemeMode::Dark
}
fn default_accent() -> String {
    "#2b7de9".into()
}
fn default_opacity() -> f32 {
    0.9
}
fn default_columns() -> u32 {
    6
}
fn default_gap() -> f32 {
    8.0
}
fn default_radius() -> f32 {
    6.0
}
fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            hotkey: default_hotkey(),
            theme: ThemeMode::Dark,
            accent: default_accent(),
            opacity: default_opacity(),
            columns: default_columns(),
            gap: default_gap(),
            radius: default_radius(),
            close_on_blur: true,
            autostart: false,
            animations: true,
            window_pos: None,
            window_scale: None,
            window_size: None,
            pinned: false,
            folder_enlarge_tiles: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TodoItem {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub created_at: i64,
}

impl TodoItem {
    pub fn new(text: &str) -> TodoItem {
        TodoItem {
            id: Tile::new_id(),
            text: text.to_string(),
            done: false,
            created_at: chrono::Local::now().timestamp(),
        }
    }
}

pub const DATA_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AppData {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub tiles: Vec<Tile>,
    #[serde(default)]
    pub todos: Vec<TodoItem>,
}

fn default_version() -> u32 {
    DATA_VERSION
}

impl Default for AppData {
    fn default() -> Self {
        AppData {
            version: DATA_VERSION,
            settings: Settings::default(),
            tiles: Vec::new(),
            todos: Vec::new(),
        }
    }
}

impl AppData {
    pub fn tile(&self, id: &str) -> Option<&Tile> {
        self.tiles.iter().find(|t| t.id == id)
    }
    pub fn tile_mut(&mut self, id: &str) -> Option<&mut Tile> {
        self.tiles.iter_mut().find(|t| t.id == id)
    }

    /// 在整棵磁贴树（含嵌套文件夹）中按 id 查找磁贴
    pub fn find_any(&self, id: &str) -> Option<&Tile> {
        fn walk<'a>(tiles: &'a [Tile], id: &str) -> Option<&'a Tile> {
            for t in tiles {
                if t.id == id {
                    return Some(t);
                }
                if let Some(ch) = t.children() {
                    if let Some(found) = walk(ch, id) {
                        return Some(found);
                    }
                }
            }
            None
        }
        walk(&self.tiles, id)
    }

    pub fn find_any_mut(&mut self, id: &str) -> Option<&mut Tile> {
        fn walk<'a>(tiles: &'a mut [Tile], id: &str) -> Option<&'a mut Tile> {
            for t in tiles {
                if t.id == id {
                    return Some(t);
                }
                if let Some(ch) = t.children_mut() {
                    if let Some(found) = walk(ch, id) {
                        return Some(found);
                    }
                }
            }
            None
        }
        walk(&mut self.tiles, id)
    }

    /// 向指定文件夹（任意层级）追加子磁贴，子磁贴的 col/row 归零；返回实际追加数量。
    /// 目标不是文件夹时返回 0。
    pub fn append_children(&mut self, folder_id: &str, tiles: Vec<Tile>) -> usize {
        let Some(f) = self.find_any_mut(folder_id) else { return 0 };
        let Some(ch) = f.children_mut() else { return 0 };
        let n = tiles.len();
        for mut t in tiles {
            t.col = 0;
            t.row = 0;
            ch.push(t);
        }
        n
    }

    /// 返回某磁贴的直接父文件夹 id；位于主面板时返回 None
    pub fn parent_of(&self, id: &str) -> Option<String> {
        fn walk(tiles: &[Tile], id: &str, parent: Option<&str>) -> Option<Option<String>> {
            for t in tiles {
                if t.id == id {
                    return Some(parent.map(|s| s.to_string()));
                }
                if let Some(ch) = t.children() {
                    if let Some(found) = walk(ch, id, Some(t.id.as_str())) {
                        return Some(found);
                    }
                }
            }
            None
        }
        walk(&self.tiles, id, None).flatten()
    }

    /// candidate_id 是否位于 ancestor_id 这个文件夹内部（任意层级）
    pub fn is_inside(&self, candidate_id: &str, ancestor_id: &str) -> bool {
        let mut cur = self.parent_of(candidate_id);
        while let Some(pid) = cur {
            if pid == ancestor_id {
                return true;
            }
            cur = self.parent_of(&pid);
        }
        false
    }

    /// 递归统计所有文件夹（含嵌套）
    pub fn folder_count(&self) -> usize {
        fn count(tiles: &[Tile]) -> usize {
            tiles
                .iter()
                .map(|t| {
                    if let Some(ch) = t.children() {
                        1 + count(ch)
                    } else {
                        0
                    }
                })
                .sum()
        }
        count(&self.tiles)
    }
}

/* ------------------------- 颜色工具 ------------------------- */

pub fn hex_to_rgb(hex: &str) -> Option<[u8; 3]> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some([r, g, b])
}

pub fn rgb_to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

pub fn mix_color(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

/// 根据磁贴标题自动取一个 Win10 风格的颜色
pub fn auto_color(seed: &str) -> String {
    const PALETTE: [&str; 16] = [
        "#0078d7", "#008272", "#107c10", "#498205", "#8764b8", "#c239b3", "#e3008c", "#d13438",
        "#ca5010", "#b7791f", "#5d5a58", "#2d7d9a", "#744da9", "#0099bc", "#7a7574", "#486e3d",
    ];
    let mut h: u32 = 2166136261;
    for b in seed.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(16777619);
    }
    PALETTE[(h as usize) % PALETTE.len()].to_string()
}

/// 可选的磁贴颜色（右键"更改颜色"调色板）
pub const COLOR_PALETTE: [&str; 16] = [
    "#0078d7", "#008272", "#107c10", "#498205", "#8764b8", "#c239b3", "#e3008c", "#d13438",
    "#ca5010", "#b7791f", "#5d5a58", "#2d7d9a", "#744da9", "#0099bc", "#7a7574", "#404040",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_serde_roundtrip_and_compat() {
        // 预设仍序列化为旧版字符串，保证旧配置/旧版本互读
        let s = serde_json::to_string(&TileSize::MEDIUM).unwrap();
        assert_eq!(s, "\"medium\"");
        assert_eq!(serde_json::from_str::<TileSize>("\"small\"").unwrap(), TileSize::SMALL);
        assert_eq!(serde_json::from_str::<TileSize>("\"wide\"").unwrap(), TileSize::WIDE);
        assert_eq!(serde_json::from_str::<TileSize>("\"large\"").unwrap(), TileSize::LARGE);

        // 自定义尺寸: {w,h} 与 "宽x高" 文本
        let custom = TileSize::new(3, 5);
        let j = serde_json::to_string(&custom).unwrap();
        assert_eq!(j, "{\"w\":3,\"h\":5}");
        assert_eq!(serde_json::from_str::<TileSize>(&j).unwrap(), custom);
        assert_eq!(serde_json::from_str::<TileSize>("\"3x5\"").unwrap(), custom);
        assert_eq!(serde_json::from_str::<TileSize>("{\"cols\":4,\"rows\":1}").unwrap(), TileSize { w: 4, h: 1 });

        // 越界值被夹到合法范围
        assert_eq!(serde_json::from_str::<TileSize>("{\"w\":0,\"h\":99}").unwrap(), TileSize { w: 1, h: TileSize::MAX_H });
        assert!(serde_json::from_str::<TileSize>("\"huge\"").is_err());
    }

    #[test]
    fn nested_folder_helpers() {
        let mut d = AppData::default();
        let mut inner = Tile::new_folder("内层");
        inner.kind = TileKind::Folder {
            children: vec![Tile::new_app(r"C://Windows//notepad.exe", "", "记事本".into())],
        };
        let mut outer = Tile::new_folder("外层");
        outer.kind = TileKind::Folder { children: vec![inner] };
        let inner_id = match &outer.kind {
            TileKind::Folder { children } => children[0].id.clone(),
            _ => unreachable!(),
        };
        let leaf_id = match &outer.kind {
            TileKind::Folder { children } => match &children[0].kind {
                TileKind::Folder { children } => children[0].id.clone(),
                _ => unreachable!(),
            },
            _ => unreachable!(),
        };
        let outer_id = outer.id.clone();
        d.tiles.push(outer);

        assert_eq!(d.parent_of(&outer_id), None);
        assert_eq!(d.parent_of(&inner_id).as_deref(), Some(outer_id.as_str()));
        assert_eq!(d.parent_of(&leaf_id).as_deref(), Some(inner_id.as_str()));
        assert!(d.is_inside(&inner_id, &outer_id));
        assert!(d.is_inside(&leaf_id, &outer_id));
        assert!(d.is_inside(&leaf_id, &inner_id));
        assert!(!d.is_inside(&outer_id, &inner_id));
        assert_eq!(d.folder_count(), 2);
        assert_eq!(d.find_any(&leaf_id).map(|t| t.title.as_str()), Some("记事本"));
        d.find_any_mut(&inner_id).unwrap().title = "改名".into();
        assert_eq!(d.find_any(&inner_id).unwrap().title, "改名");

        // 拖入文件到（嵌套）文件夹：追加子磁贴并归零 col/row；目标不是文件夹时拒绝
        let mut a = Tile::new_app(r"C:\a.lnk", "", "A".into());
        a.col = 5;
        a.row = 3;
        let mut b = Tile::new_app(r"C:\b.lnk", "", "B".into());
        b.col = 2;
        assert_eq!(d.append_children(&outer_id, vec![a.clone()]), 1);
        assert_eq!(d.append_children(&inner_id, vec![b, a]), 2);
        let inner = d.find_any(&inner_id).unwrap().children().unwrap();
        assert_eq!(inner.len(), 3);
        assert!(inner.iter().all(|t| t.col == 0 && t.row == 0));
        assert_eq!(d.append_children(&leaf_id, vec![Tile::new_app(r"C:\c.lnk", "", "C".into())]), 0);
        assert_eq!(d.append_children("不存在", vec![Tile::new_app(r"C:\d.lnk", "", "D".into())]), 0);
    }

    #[test]
    fn preset_detection() {
        assert_eq!(TileSize::new(2, 2).label(), "中");
        assert_eq!(TileSize::new(4, 2).label(), "宽");
        assert_eq!(TileSize::new(3, 2).label(), "自定义");
        assert_eq!(TileSize::new(3, 2).size_text(), "3×2");
        assert_eq!(TileSize::new(7, 1).name(), None);
    }
}
