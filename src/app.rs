//! 应用核心：状态、事件处理、数据操作

use crate::icons;
use crate::layout;
use crate::model::*;
use crate::platform::{self, AppEvent, EventBus, HotkeyManager, Tray};
use crate::store;
use crate::ui;
use eframe::egui::{self, pos2, vec2, Rect, Vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const CELL: f32 = 56.0;
pub const TOP_H: f32 = 52.0;
pub const PAD_X: f32 = 18.0;
pub const BOTTOM_PAD: f32 = 16.0;
/// 面板整体缩放范围（拖动窗口边框调整）
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 2.5;

/// 窗口边框可拖拽调整大小的区域
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeResizeZone {
    N,
    S,
    E,
    W,
    NE,
    NW,
    SE,
    SW,
}

impl EdgeResizeZone {
    pub fn has_w(self) -> bool {
        matches!(self, Self::W | Self::NW | Self::SW)
    }
    pub fn has_e(self) -> bool {
        matches!(self, Self::E | Self::NE | Self::SE)
    }
    pub fn has_n(self) -> bool {
        matches!(self, Self::N | Self::NE | Self::NW)
    }
    pub fn has_s(self) -> bool {
        matches!(self, Self::S | Self::SE | Self::SW)
    }
    pub fn cursor(self) -> egui::CursorIcon {
        match self {
            Self::N | Self::S => egui::CursorIcon::ResizeVertical,
            Self::E | Self::W => egui::CursorIcon::ResizeHorizontal,
            Self::NE | Self::SW => egui::CursorIcon::ResizeNeSw,
            Self::NW | Self::SE => egui::CursorIcon::ResizeNwSe,
        }
    }
}

/// 拖动窗口边框调整大小的状态
#[derive(Clone, Debug)]
pub struct WindowResizeState {
    pub zone: EdgeResizeZone,
    /// 开始时的窗口物理矩形 (x, y, w, h)
    pub start_rect: (i32, i32, i32, i32),
    /// 开始时的鼠标屏幕物理坐标
    pub start_cursor: (i32, i32),
    pub start_scale: f32,
    pub start_scale_opt: Option<f32>,
    pub start_size_opt: Option<[i32; 2]>,
    pub start_pos: Option<[i32; 2]>,
    pub moved: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LaunchArgs {
    pub force_show: bool,
    pub force_hidden: bool,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum PanelMode {
    Tiles,
    Settings,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DragSource {
    Main,
    Folder(String),
}

#[derive(Clone, Debug)]
pub struct DragState {
    pub source: DragSource,
    pub id: String,
    /// 抓取点相对磁贴左上角的偏移
    pub grab: Vec2,
    /// 当前跟随指针的矩形（窗口坐标）
    pub tile_rect: Rect,
    pub target: Option<(u32, u32)>,
    pub hover_folder: Option<String>,
    /// 悬停在上面的可合并磁贴（拖到另一个磁贴上 → 合并为文件夹）
    pub hover_merge: Option<String>,
    pub hover_outside_folder: bool,
}

/// 两个磁贴合并成文件夹时的爆发特效
#[derive(Clone, Debug)]
pub struct MergeFx {
    /// 合并位置（原目标磁贴的矩形，窗口坐标）
    pub rect: Rect,
    /// 开始时间（秒）
    pub start: f64,
}

/// 拖拽缩放手柄时的状态
#[derive(Clone, Debug)]
pub struct ResizeState {
    pub id: String,
    pub col: u32,
    pub row: u32,
    /// 磁贴网格左上角（窗口坐标）
    pub origin: egui::Pos2,
    /// 开始缩放时的原始尺寸
    pub start: TileSize,
    /// 当前吸附到的预览尺寸
    pub preview: TileSize,
    pub moved: bool,
}

pub struct RenameDialog {
    pub container: Option<String>,
    pub tile_id: String,
    pub buffer: String,
    pub focus: bool,
}

pub struct UrlDialog {
    pub title: String,
    pub url: String,
    pub focus: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct UwpApp {
    pub name: String,
    pub app_id: String,
}

/// 添加商店应用（UWP）选择框
pub struct UwpPicker {
    pub apps: Vec<UwpApp>,
    pub loading: bool,
    pub error: Option<String>,
    pub query: String,
    pub focus: bool,
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum ImportMode {
    Overwrite,
    Merge,
}

pub struct PendingImport {
    pub data: AppData,
    pub mode: ImportMode,
    pub include_settings: bool,
}

pub struct Geo {
    pub cols: u32,
    pub gap: f32,
    pub pitch: f32,
    pub panel_w: f32,
    pub grid_top: f32,
    pub rows: u32,
    pub content_h: f32,
}

pub struct TileApp {
    pub data: AppData,
    pub data_dir: PathBuf,
    pub data_dir_custom: bool,
    pub bus: EventBus,
    pub hotkey: Option<HotkeyManager>,
    pub tray: Option<Tray>,
    pub visible: bool,
    pub mode: PanelMode,
    pub search: String,
    pub search_sel: usize,
    pub icon_cache: HashMap<u64, egui::TextureHandle>,
    pub anim: HashMap<String, Rect>,
    pub drag: Option<DragState>,
    pub resizing: Option<ResizeState>,
    pub open_folder: Option<String>,
    /// 嵌套文件夹的「返回」栈：进入子文件夹时把上级文件夹 id 压栈
    pub folder_back: Vec<String>,
    /// 文件夹浮层当前页码（从 0 开始；列数与缩略图一致，展示不下时分页）
    pub folder_page: usize,
    /// 文件夹浮层空白处拖动翻页的起始指针位置
    pub folder_swipe: Option<egui::Pos2>,
    /// 商店应用（UWP）选择框
    pub uwp_picker: Option<UwpPicker>,
    /// 后台读取开始菜单 UWP 应用列表的接收端
    pub uwp_rx: Option<std::sync::mpsc::Receiver<Result<Vec<(String, String)>, String>>>,
    pub todo_open: bool,
    pub todo_input: String,
    pub todo_focus: bool,
    pub todo_drag: Option<usize>,
    pub todo_rows: Vec<Rect>,
    pub rename_dialog: Option<RenameDialog>,
    pub url_dialog: Option<UrlDialog>,
    pub pending_import: Option<PendingImport>,
    pub recording: bool,
    pub rec_error: Option<String>,
    pub toast: Option<(String, f64)>,
    pub undo_stack: Vec<(String, AppData)>,
    pub dirty: bool,
    pub dialog_active: bool,
    pub last_size: (f32, f32),
    pub animating: bool,
    pub pending_show: bool,
    pub focus_granted: bool,
    pub shown_at: f64,
    pub frames: u32,
    pub need_initial_hide: bool,
    /// 最近一次已知的窗口物理像素位置，用于检测用户拖动窗口
    pub last_window_pos: Option<(i32, i32)>,
    /// 最近一次主动应用到窗口上的目标物理矩形 (x, y, w, h)
    pub last_applied_rect: Option<(i32, i32, i32, i32)>,
    /// 当前已应用的面板缩放（与 egui zoom factor 一致）
    pub ui_zoom: f32,
    /// 是否置顶（写入配置，下次启动恢复）
    pub temp_pinned: bool,
    /// 置顶状态兜底校验时间（保证保持最上层）
    pub pin_check_at: f64,
    /// 正在拖动窗口边框调整大小
    pub win_resize: Option<WindowResizeState>,
    /// 正在从外部拖文件到面板上（OLE 悬停中）
    pub file_drag_active: bool,
    /// 磁贴合并（拖到另一磁贴上）成功瞬间的爆发动画
    pub merge_fx: Option<MergeFx>,
    /// 失焦后延迟收起的截止时间
    pub blur_hide_at: Option<f64>,
    /// 需要将面板保持/切到前台的截止时间（托盘菜单、再次启动、热键呼出后）
    pub refocus_until: f64,
    pub refocus_next: f64,
}

impl TileApp {
    pub fn new(cc: &eframe::CreationContext<'_>, args: &LaunchArgs) -> Self {
        let ctx = cc.egui_ctx.clone();
        ui::setup_fonts(&ctx);

        let boot = store::load_bootstrap();
        let (mut dir, mut custom) = store::resolve_data_dir(&boot);
        let mut startup_toast: Option<String> = None;
        match store::ensure_dir_writable(&dir) {
            Ok(d) => dir = d,
            Err(e) => {
                startup_toast = Some(e);
                dir = store::appdata_dir().join("Data");
                custom = false;
                let _ = store::ensure_dir_writable(&dir);
            }
        }
        if !custom && dir != store::default_data_dir() {
            startup_toast = Some("默认数据目录不可写，已改用 %APPDATA%\\TileBoard\\Data".into());
        }

        let (mut data, _existed) = store::load_data(&dir);
        // 旧版用 HICON 提取的图标只有 32~48px，放大后发虚；启动时自动升级为 Shell 高清图标
        let upgraded_icons = icons::upgrade_lowres_icons(&mut data);
        data.settings.columns = data.settings.columns.clamp(4, 10);
        data.settings.gap = data.settings.gap.clamp(2.0, 20.0);
        data.settings.opacity = data.settings.opacity.clamp(0.5, 1.0);
        layout::normalize_tiles(&mut data.tiles, data.settings.columns);

        // 同步开机自启注册表与配置一致
        if data.settings.autostart {
            let _ = store::set_autostart(true);
        }

        let bus = EventBus::new();
        let _ = bus.ctx.set(ctx.clone());

        // 全局热键注册
        let mut hotkey = match platform::register_hotkey(&data.settings.hotkey) {
            Ok(h) => Some(h),
            Err(e) => {
                let def = Settings::default().hotkey;
                if data.settings.hotkey != def {
                    if let Ok(h) = platform::register_hotkey(&def) {
                        data.settings.hotkey = def;
                        Some(h)
                    } else {
                        startup_toast = Some(e);
                        None
                    }
                } else {
                    startup_toast = Some(e);
                    None
                }
            }
        };
        if hotkey.is_none() {
            if let Ok(h) = platform::register_hotkey(&Settings::default().hotkey) {
                data.settings.hotkey = Settings::default().hotkey;
                hotkey = Some(h);
            }
        }

        let tray = platform::build_tray(data.settings.autostart);
        platform::spawn_event_threads(bus.clone());
        platform::spawn_show_listener(&bus);

        // 正常双击启动始终显示面板（即使已有配置）；只有显式 --hidden（开机自启）才隐藏到托盘
        let show_initial = !args.force_hidden;

        let pinned = data.settings.pinned;
        platform::set_pinned(pinned);
        let mut app = TileApp {
            data,
            data_dir: dir,
            data_dir_custom: custom,
            bus,
            hotkey,
            tray,
            visible: false,
            mode: PanelMode::Tiles,
            search: String::new(),
            search_sel: 0,
            icon_cache: HashMap::new(),
            anim: HashMap::new(),
            drag: None,
            resizing: None,
            open_folder: None,
            folder_back: Vec::new(),
            folder_page: 0,
            folder_swipe: None,
            uwp_picker: None,
            uwp_rx: None,
            todo_open: false,
            todo_input: String::new(),
            todo_focus: false,
            todo_drag: None,
            todo_rows: Vec::new(),
            rename_dialog: None,
            url_dialog: None,
            pending_import: None,
            recording: false,
            rec_error: None,
            toast: startup_toast.map(|m| (m, platform::now_secs() + 6.0)),
            undo_stack: Vec::new(),
            dirty: false,
            dialog_active: false,
            last_size: (0.0, 0.0),
            animating: false,
            pending_show: false,
            focus_granted: false,
            shown_at: 0.0,
            frames: 0,
            need_initial_hide: !show_initial,
            last_window_pos: None,
            last_applied_rect: None,
            ui_zoom: 1.0,
            temp_pinned: pinned,
            pin_check_at: 0.0,
            win_resize: None,
            file_drag_active: false,
            merge_fx: None,
            blur_hide_at: None,
            refocus_until: 0.0,
            refocus_next: 0.0,
        };
        if show_initial {
            app.visible = true;
            app.mode = PanelMode::Tiles;
            app.pending_show = true;
        }
        if upgraded_icons > 0 {
            app.save_now();
        }
        app
    }

    /// 当前目标缩放比例（面板整体等比缩放，写入配置；设置页固定 100%，避免放大后超出屏幕）
    pub fn target_zoom(&self) -> f32 {
        if self.mode == PanelMode::Settings {
            return 1.0;
        }
        self.data.settings.window_scale.unwrap_or(1.0).clamp(MIN_ZOOM, MAX_ZOOM)
    }

    /// 自然窗口物理尺寸：按当前布局内容与缩放计算出的最小尺寸
    pub fn natural_window_px(&self, ctx: &egui::Context) -> (i32, i32) {
        let (w, h) = self.desired_window_size();
        let z = self.target_zoom();
        let native = ctx.native_pixels_per_point().unwrap_or(1.0);
        let pw = (w * native * z).round().max(160.0) as i32;
        let ph = (h * native * z).round().max(120.0) as i32;
        (pw, ph)
    }

    /// 实际窗口物理尺寸：若在磁贴页用边框自由调整过大小，则用保存的尺寸（不小于自然尺寸）
    pub fn window_size_px(&self, ctx: &egui::Context) -> (i32, i32) {
        let (min_w, min_h) = self.natural_window_px(ctx);
        if self.mode == PanelMode::Tiles {
            if let Some([sw, sh]) = self.data.settings.window_size {
                return (sw.max(min_w), sh.max(min_h));
            }
        }
        (min_w, min_h)
    }

    /// 首次显示/重新显示时：用 Win32 直接摆放并显示窗口（不改变 winit 的可见状态，隐藏时热键才能唤醒重绘）
    fn apply_pending_show(&mut self, ctx: &egui::Context) {
        if !self.pending_show {
            return;
        }
        self.pending_show = false;
        let (w, h) = self.desired_window_size();
        let z = self.target_zoom();
        if (self.ui_zoom - z).abs() > 0.001 {
            self.ui_zoom = z;
            ctx.set_zoom_factor(z);
        }
        let (pw, ph) = self.window_size_px(ctx);
        let (x, y) = self.placement_px(pw, ph);
        self.last_size = (w, h);
        self.last_window_pos = Some((x, y));
        self.last_applied_rect = Some((x, y, pw, ph));
        platform::window_show_at(x, y, pw, ph);
        self.anim.clear();
        self.focus_granted = false;
        self.shown_at = platform::now_secs();
        ctx.request_repaint();
    }

    /// 计算窗口物理像素位置：用户拖动过则沿用保存的位置（夹在可见范围内），否则居中
    fn placement_px(&self, pw: i32, ph: i32) -> (i32, i32) {
        let (mw_px, mh_px) = {
            let s = platform::screen_size_physical();
            if s.0 > 0 && s.1 > 0 {
                s
            } else {
                (1920, 1080)
            }
        };
        if let Some([sx, sy]) = self.data.settings.window_pos {
            // 至少保留 120px 宽、40px 高在屏幕内，避免窗口被拖出后找不回来
            let min_x = -(pw - 120).max(0);
            let max_x = (mw_px - 120).max(0);
            let min_y = 0;
            let max_y = (mh_px - 40).max(0);
            (sx.clamp(min_x, max_x), sy.clamp(min_y, max_y))
        } else {
            let x = ((mw_px - pw) as f32 * 0.5).max(0.0).round() as i32;
            let y = ((mh_px - ph) as f32 * 0.42).max(0.0).round() as i32;
            (x, y)
        }
    }

    /// 每帧同步窗口缩放与物理尺寸/位置（全部走 Win32 物理像素，避免 egui 缩放生效延迟）
    pub fn sync_window_geometry(&mut self, ctx: &egui::Context) {
        // 正在拖动边框自由调整窗口大小时，由 handle_window_frame 直接控制窗口矩形
        if self.win_resize.is_some() {
            return;
        }
        let (w, h) = self.desired_window_size();
        let z = self.target_zoom();
        if (self.ui_zoom - z).abs() > 0.001 {
            self.ui_zoom = z;
            ctx.set_zoom_factor(z);
            ctx.request_repaint();
        }
        let (pw, ph) = self.window_size_px(ctx);
        let (x, y) = self.placement_px(pw, ph);
        let target = (x, y, pw, ph);
        if self.last_applied_rect == Some(target) {
            return;
        }
        self.last_applied_rect = Some(target);
        self.last_size = (w, h);
        self.last_window_pos = Some((x, y));
        if let Some(cur) = platform::window_rect_physical() {
            if cur == target {
                return;
            }
        }
        platform::set_window_rect(x, y, pw, ph);
    }

    /// 用户拖动窗口后记录新位置并持久化
    fn poll_window_moved(&mut self) {
        if !self.visible
            || self.pending_show
            || self.win_resize.is_some()
            || platform::now_secs() - self.shown_at < 0.25
        {
            return;
        }
        let Some((x, y, _, _)) = platform::window_rect_physical() else { return };
        let moved = match self.last_window_pos {
            Some((lx, ly)) => (x - lx).abs() > 2 || (y - ly).abs() > 2,
            None => false,
        };
        if moved {
            self.last_window_pos = Some((x, y));
            self.data.settings.window_pos = Some([x, y]);
            self.mark_dirty();
        }
    }

    /// 按当前可用的逻辑宽度计算能容纳的列数（4~10）。
    /// 窗口被手动拉宽后用它自动增加列数，避免右侧大片空白却放不下磁贴。
    pub fn fit_columns_for_width(avail_w: f32, gap: f32) -> u32 {
        let gap = gap.clamp(2.0, 20.0);
        let fit = ((avail_w - PAD_X * 2.0 + gap) / (CELL + gap)).floor() as i64;
        fit.clamp(4, 10) as u32
    }

    pub fn geo(&self) -> Geo {
        let cols = self.data.settings.columns.clamp(4, 10);
        let gap = self.data.settings.gap.clamp(2.0, 20.0);
        let pitch = CELL + gap;
        let panel_w = PAD_X * 2.0 + cols as f32 * CELL + (cols as f32 - 1.0) * gap;
        let rows = layout::total_rows(&self.data.tiles).max(2);
        let content_h = rows as f32 * CELL + (rows as f32 - 1.0) * gap;
        Geo {
            cols,
            gap,
            pitch,
            panel_w,
            grid_top: TOP_H,
            rows,
            content_h,
        }
    }

    pub fn tile_rect(geo: &Geo, col: u32, row: u32, size: TileSize) -> Rect {
        let (w, h) = size.cells();
        let w = w.clamp(1, geo.cols).min(geo.cols.saturating_sub(col).max(1));
        let h = h.max(1);
        let x = PAD_X + col as f32 * geo.pitch;
        let y = geo.grid_top + row as f32 * geo.pitch;
        let tw = w as f32 * CELL + (w as f32 - 1.0) * geo.gap;
        let th = h as f32 * CELL + (h as f32 - 1.0) * geo.gap;
        Rect::from_min_size(pos2(x, y), vec2(tw, th))
    }

    pub fn overlay_active(&self) -> bool {
        self.open_folder.is_some()
            || self.todo_open
            || self.rename_dialog.is_some()
            || self.url_dialog.is_some()
            || self.pending_import.is_some()
            || self.uwp_picker.is_some()
    }

    pub fn desired_window_size(&self) -> (f32, f32) {
        let geo = self.geo();
        if self.mode == PanelMode::Settings {
            return (620.0, 700.0);
        }
        let w = geo.panel_w;
        let h = TOP_H + geo.content_h + BOTTOM_PAD;
        (w, h)
    }

    /* ============================ 面板显隐 ============================ */

    pub fn show_panel(&mut self, ctx: &egui::Context) {
        self.visible = true;
        self.mode = PanelMode::Tiles;
        self.pending_show = true;
        self.file_drag_active = false;
        self.blur_hide_at = None;
        self.refocus_until = platform::now_secs() + 1.2;
        self.refocus_next = 0.0;
        ctx.request_repaint();
    }

    pub fn open_settings(&mut self, ctx: &egui::Context) {
        self.visible = true;
        self.mode = PanelMode::Settings;
        self.pending_show = true;
        ctx.request_repaint();
    }

    pub fn hide_panel(&mut self, ctx: &egui::Context) {
        if !self.visible {
            return;
        }
        self.file_drag_active = false;
        self.blur_hide_at = None;
        self.refocus_until = 0.0;
        if self.recording {
            self.cancel_recording(ctx);
        }
        self.visible = false;
        self.pending_show = false;
        self.mode = PanelMode::Tiles;
        self.search.clear();
        self.search_sel = 0;
        self.drag = None;
        self.resizing = None;
        self.win_resize = None;
        self.merge_fx = None;
        self.open_folder = None;
        self.folder_back.clear();
        self.folder_page = 0;
        self.folder_swipe = None;
        self.uwp_picker = None;
        self.uwp_rx = None;
        self.todo_open = false;
        self.todo_drag = None;
        self.rename_dialog = None;
        self.url_dialog = None;
        self.pending_import = None;
        self.save_now();
        platform::window_hide();
    }

    pub fn toggle_panel(&mut self, ctx: &egui::Context) {
        if self.visible {
            self.hide_panel(ctx);
        } else {
            self.show_panel(ctx);
        }
    }

    /* ============================ 持久化 ============================ */

    /// 打开系统文件对话框：临时取消置顶并标记 dialog_active，关闭后恢复置顶与焦点
    pub fn with_file_dialog<T>(&mut self, ctx: &egui::Context, f: impl FnOnce(&platform::ParentWindow) -> T) -> T {
        self.dialog_active = true;
        let parent = platform::parent_window();
        let out = f(&parent);
        self.dialog_active = false;
        platform::window_refocus();
        ctx.request_repaint();
        out
    }

    pub fn save_now(&mut self) {
        if let Err(e) = store::save_data(&self.data_dir, &self.data) {
            self.toast(&format!("保存失败: {e}"));
        }
        self.dirty = false;
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn toast(&mut self, msg: &str) {
        self.toast = Some((msg.to_string(), platform::now_secs() + 2.6));
    }

    pub fn push_undo(&mut self, label: &str) {
        self.undo_stack.push((label.to_string(), self.data.clone()));
        if self.undo_stack.len() > 8 {
            self.undo_stack.remove(0);
        }
    }

    pub fn undo(&mut self, ctx: &egui::Context) {
        if let Some((label, snap)) = self.undo_stack.pop() {
            // 置顶属于全局设置，撤销磁贴操作时保持当前置顶状态不被快照覆盖
            let keep_pin = self.temp_pinned;
            self.data = snap;
            self.data.settings.pinned = keep_pin;
            layout::normalize_tiles(&mut self.data.tiles, self.data.settings.columns);
            self.temp_pinned = keep_pin;
            platform::set_pinned(keep_pin);
            self.save_now();
            self.toast(&format!("已撤销：{label}"));
            ctx.request_repaint();
        } else {
            self.toast("没有可撤销的操作");
        }
    }

    /* ============================ 磁贴操作 ============================ */

    /// 在指定容器（父文件夹 id；None=主面板）下查找直接子磁贴，支持任意层级嵌套
    pub fn find_tile_mut<'a>(data: &'a mut AppData, container: Option<&str>, id: &str) -> Option<&'a mut Tile> {
        if let Some(fid) = container {
            let f = data.find_any_mut(fid)?;
            return f.children_mut()?.iter_mut().find(|c| c.id == id);
        }
        data.tiles.iter_mut().find(|t| t.id == id)
    }

    pub fn find_tile<'a>(data: &'a AppData, container: Option<&str>, id: &str) -> Option<&'a Tile> {
        if let Some(fid) = container {
            let f = data.find_any(fid)?;
            return f.children()?.iter().find(|c| c.id == id);
        }
        data.tiles.iter().find(|t| t.id == id)
    }

    /// 把磁贴从它当前所在位置（主面板或任意层级的父文件夹）摘除并返回
    pub fn detach_tile(&mut self, id: &str) -> Option<Tile> {
        if let Some(pos) = self.data.tiles.iter().position(|t| t.id == id) {
            return Some(self.data.tiles.remove(pos));
        }
        let pid = self.data.parent_of(id)?;
        let parent = self.data.find_any_mut(&pid)?;
        let ch = parent.children_mut()?;
        let pos = ch.iter().position(|c| c.id == id)?;
        Some(ch.remove(pos))
    }

    pub fn add_tile(&mut self, mut tile: Tile, at: Option<(u32, u32)>) -> String {
        let cols = self.data.settings.columns.clamp(4, 10);
        let id = tile.id.clone();
        let (w, _) = tile.size.cells();
        let w = w.min(cols);
        let (tc, tr) = match at {
            Some((c, r)) => (c.min(cols - w), r),
            None => layout::first_free_slot(&self.data.tiles, cols, tile.size),
        };
        tile.col = tc;
        tile.row = tr;
        self.data.tiles.push(tile);
        let pos = layout::layout_after_move(&self.data.tiles, cols, Some((&id, tc, tr)));
        for t in self.data.tiles.iter_mut() {
            if let Some((c, r)) = pos.get(&t.id) {
                t.col = *c;
                t.row = *r;
            }
        }
        self.mark_dirty();
        id
    }

    /// 由文件 / 快捷方式路径构造一个 App 磁贴（标题去后缀、提取高清图标、自动取图标平均色）
    pub fn build_path_tile(path: &Path) -> Tile {
        // 统一成反斜杠路径（某些拖放来源会给出正斜杠，Shell 图标提取 / ShellExecute 更稳妥）
        let p = path.to_string_lossy().replace('/', "\\");
        let raw_stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "新磁贴".into());
        let cleaned = raw_stem
            .trim_end_matches(" - 快捷方式")
            .trim_end_matches(" - Shortcut")
            .trim_end_matches(" 快捷方式")
            .trim_end_matches(" Shortcut")
            .trim();
        let title = if cleaned.is_empty() { raw_stem } else { cleaned.to_string() };
        let mut tile = Tile::new_app(&p, "", title);
        if let Some(icon) = icons::extract_icon_png_b64(&p) {
            tile.icon = Some(icon);
        }
        if let Some(avg) = icons::average_icon_color(&p) {
            // 稍微压暗图标平均色，保证白字可读
            let dark = mix_color(avg, [10, 10, 10], 0.28);
            tile.color = rgb_to_hex(dark);
        }
        tile
    }

    /// 添加程序/文件磁贴（提取图标、自动配色）
    pub fn add_path_tile(&mut self, path: &Path, at: Option<(u32, u32)>) -> Option<String> {
        let tile = Self::build_path_tile(path);
        Some(self.add_tile(tile, at))
    }

    /// 把一批拖入的文件 / 快捷方式作为子磁贴加入指定文件夹（支持嵌套与浮层里的任意层级文件夹）
    /// 返回实际加入的数量
    pub fn add_paths_to_folder(&mut self, folder_id: &str, paths: &[std::path::PathBuf]) -> usize {
        let is_folder = self.data.find_any(folder_id).map(|t| t.is_folder()).unwrap_or(false);
        if !is_folder || paths.is_empty() {
            return 0;
        }
        let tiles: Vec<Tile> = paths.iter().map(|p| Self::build_path_tile(p)).collect();
        let n = self.data.append_children(folder_id, tiles);
        if n > 0 {
            self.mark_dirty();
        }
        n
    }

    /// 拖入文件时指针所在的文件夹（仅主面板顶层文件夹）：返回 (id, 标题, 磁贴矩形)
    pub fn folder_at_pointer(&self, geo: &Geo, p: egui::Pos2) -> Option<(String, String, Rect)> {
        self.data
            .tiles
            .iter()
            .find(|t| t.is_folder() && Self::tile_rect(geo, t.col, t.row, t.size).contains(p))
            .map(|t| (t.id.clone(), t.title.clone(), Self::tile_rect(geo, t.col, t.row, t.size)))
    }

    pub fn add_folder_tile(&mut self) -> String {
        let existing = self.data.folder_count();
        let name = if existing == 0 {
            "新建文件夹".to_string()
        } else {
            format!("新建文件夹 {}", existing + 1)
        };
        let tile = Tile::new_folder(&name);
        let id = self.add_tile(tile, None);
        self.rename_dialog = Some(RenameDialog {
            container: None,
            tile_id: id.clone(),
            buffer: name,
            focus: true,
        });
        id
    }

    /// 在当前文件夹里新建子文件夹（嵌套），并弹出重命名
    pub fn add_subfolder_tile(&mut self, ctx: &egui::Context, parent_id: &str) -> Option<String> {
        let existing = self.data.folder_count();
        let name = if existing == 0 {
            "新建文件夹".to_string()
        } else {
            format!("新建文件夹 {}", existing + 1)
        };
        let mut tile = Tile::new_folder(&name);
        tile.size = TileSize::SMALL;
        let id = tile.id.clone();
        self.push_undo("新建子文件夹");
        let Some(p) = self.data.find_any_mut(parent_id) else { return None };
        let Some(ch) = p.children_mut() else { return None };
        ch.push(tile);
        self.rename_dialog = Some(RenameDialog {
            container: Some(parent_id.to_string()),
            tile_id: id.clone(),
            buffer: name,
            focus: true,
        });
        self.mark_dirty();
        ctx.request_repaint();
        Some(id)
    }

    pub fn add_clock_tile(&mut self) -> String {
        let t = Tile::new_clock();
        self.add_tile(t, None)
    }

    pub fn add_todo_tile(&mut self) -> String {
        let t = Tile::new_todo();
        self.add_tile(t, None)
    }

    pub fn launch_tile(&mut self, ctx: &egui::Context, container: Option<&str>, id: &str) {
        let tile = match Self::find_tile(&self.data, container, id) {
            Some(t) => t.clone(),
            None => return,
        };
        match &tile.kind {
            TileKind::App { path, args } => match platform::shell_open(path, args) {
                Ok(()) => self.hide_panel(ctx),
                Err(e) => self.toast(&format!("启动「{}」失败: {e}", tile.title)),
            },
            TileKind::Url { url } => match platform::shell_open(url, "") {
                Ok(()) => self.hide_panel(ctx),
                Err(e) => self.toast(&format!("打开网址失败: {e}")),
            },
            TileKind::Folder { .. } => {
                // 主面板 / 搜索打开文件夹：清空返回栈；浮层内点击子文件夹：把当前文件夹压栈
                if let Some(pid) = container {
                    if self.open_folder.is_some() {
                        self.folder_back.push(pid.to_string());
                    } else {
                        self.folder_back.clear();
                    }
                } else {
                    self.folder_back.clear();
                }
                self.open_folder = Some(tile.id.clone());
                self.folder_page = 0;
                self.folder_swipe = None;
            }
            TileKind::Clock => {}
            TileKind::Todo => {
                self.todo_open = true;
                self.todo_focus = true;
            }
        }
    }

    pub fn delete_tile(&mut self, container: Option<&str>, id: &str) {
        let label = Self::find_tile(&self.data, container, id)
            .map(|t| t.title.clone())
            .unwrap_or_default();
        let was_top = self.data.tiles.iter().any(|t| t.id == id);
        self.push_undo("取消固定");
        let _ = self.detach_tile(id);
        if was_top {
            layout::normalize_tiles(&mut self.data.tiles, self.data.settings.columns);
        }
        self.mark_dirty();
        self.toast(&format!("已取消固定「{label}」，Ctrl+Z 可撤销"));
    }

    pub fn set_tile_size(&mut self, id: &str, size: TileSize) {
        let (col, row) = match self.data.tiles.iter().find(|t| t.id == id) {
            Some(t) => (t.col, t.row),
            None => return,
        };
        let cols = self.data.settings.columns.clamp(4, 10);
        let size = TileSize::new(size.w.min(cols), size.h);
        if let Some(t) = self.data.tiles.iter_mut().find(|t| t.id == id) {
            if t.size == size {
                return;
            }
            t.size = size;
        } else {
            return;
        }
        let pos = layout::layout_after_move(&self.data.tiles, cols, Some((id, col, row)));
        for t in self.data.tiles.iter_mut() {
            if let Some((c, r)) = pos.get(&t.id) {
                t.col = *c;
                t.row = *r;
            }
        }
        // 放下后平滑过渡
        self.mark_dirty();
    }

    /// 拖拽手柄缩放结束后提交：写入新尺寸并从当前位置重新排布（碰撞的磁贴自动让位）
    pub fn commit_resize(&mut self, id: &str, size: TileSize, col: u32, row: u32) {
        let cols = self.data.settings.columns.clamp(4, 10);
        let size = TileSize::new(size.w.min(cols), size.h);
        let Some(t) = self.data.tiles.iter_mut().find(|t| t.id == id) else { return };
        if t.size == size {
            return;
        }
        t.size = size;
        t.col = col.min(cols.saturating_sub(size.w));
        t.row = row;
        let pos = layout::layout_after_move(&self.data.tiles, cols, Some((id, col, row)));
        for t in self.data.tiles.iter_mut() {
            if let Some((c, r)) = pos.get(&t.id) {
                t.col = *c;
                t.row = *r;
            }
        }
        self.mark_dirty();
    }

    pub fn cancel_resize(&mut self) {
        self.resizing = None;
    }

    pub fn set_tile_color(&mut self, container: Option<&str>, id: &str, color: &str) {
        if let Some(t) = Self::find_tile_mut(&mut self.data, container, id) {
            t.color = color.to_string();
            self.mark_dirty();
        }
    }

    pub fn pick_icon_for_tile(&mut self, ctx: &egui::Context, container: Option<String>, id: String) {
        let f = self.with_file_dialog(ctx, |parent| {
            rfd::FileDialog::new()
                .set_parent(parent)
                .add_filter("图片", &["png", "ico", "jpg", "jpeg", "bmp"])
                .set_title("选择磁贴图标")
                .pick_file()
        });
        let Some(path) = f else { return };
        match icons::image_file_to_icon_b64(&path) {
            Some(b64) => {
                if let Some(t) = Self::find_tile_mut(&mut self.data, container.as_deref(), &id) {
                    t.icon = Some(b64);
                    t.custom_icon = true;
                    self.mark_dirty();
                }
                self.toast("图标已更换");
            }
            None => self.toast("无法读取该图片文件"),
        }
    }

    pub fn rename_apply(&mut self, container: Option<&str>, id: &str, new_title: &str) {
        let t = new_title.trim();
        if t.is_empty() {
            return;
        }
        if let Some(tile) = Self::find_tile_mut(&mut self.data, container, id) {
            tile.title = t.to_string();
            self.mark_dirty();
        }
    }

    pub fn move_tile_to_folder(&mut self, ctx: &egui::Context, tile_id: &str, folder_id: &str) {
        if tile_id == folder_id {
            return;
        }
        // 防止把文件夹放进它自己或它的子文件夹里
        if self.data.is_inside(folder_id, tile_id) {
            self.toast("不能把文件夹放进它自己里面");
            return;
        }
        let Some(tile) = self.data.find_any(tile_id).cloned() else { return };
        if !tile.can_be_in_folder() {
            self.toast("只有程序 / 文件 / 网址 / 文件夹磁贴可以放入文件夹");
            return;
        }
        let Some(folder_name) = self
            .data
            .find_any(folder_id)
            .filter(|t| t.is_folder())
            .map(|t| t.title.clone())
        else {
            return;
        };
        if self.data.parent_of(tile_id).as_deref() == Some(folder_id) {
            return;
        }
        let from_top = self.data.tiles.iter().any(|t| t.id == tile_id);
        self.push_undo("移入文件夹");
        let _ = self.detach_tile(tile_id);
        if let Some(f) = self.data.find_any_mut(folder_id) {
            if let Some(children) = f.children_mut() {
                let mut child = tile.clone();
                child.col = 0;
                child.row = 0;
                children.push(child);
            }
        }
        if from_top {
            layout::normalize_tiles(&mut self.data.tiles, self.data.settings.columns);
        }
        self.mark_dirty();
        self.toast(&format!("「{}」已移入文件夹「{}」", tile.title, folder_name));
        ctx.request_repaint();
    }

    /// 把一个磁贴拖到另一个磁贴上松手：在被拖到的磁贴原位置新建文件夹，把原来的磁贴和拖过来的磁贴一起放进去。
    /// `dropped_rect` 是松手时被拖磁贴所在的矩形（窗口坐标），用于文件夹滑入与爆发动画。
    pub fn merge_tiles_into_folder(
        &mut self,
        ctx: &egui::Context,
        dragged_id: &str,
        target_id: &str,
        dropped_rect: Rect,
    ) -> Option<String> {
        if dragged_id == target_id {
            return None;
        }
        let Some(dragged) = self.data.tiles.iter().find(|t| t.id == dragged_id).cloned() else { return None };
        let Some(target) = self.data.tiles.iter().find(|t| t.id == target_id).cloned() else { return None };
        if !dragged.can_be_in_folder() || !target.can_be_in_folder() {
            self.toast("只有程序 / 文件 / 网址 / 文件夹磁贴可以合并为文件夹");
            return None;
        }
        self.push_undo("合并为文件夹");
        let existing = self.data.folder_count();
        let name = if existing == 0 {
            "新建文件夹".to_string()
        } else {
            format!("新建文件夹 {}", existing + 1)
        };
        let mut folder = Tile::new_folder(&name);
        // 文件夹占据「被拖到的那个磁贴」的原位置和原尺寸
        folder.size = target.size;
        folder.col = target.col;
        folder.row = target.row;
        if !target.color.is_empty() {
            folder.color = target.color.clone();
        }
        let mut a = target.clone();
        let mut b = dragged.clone();
        a.col = 0;
        a.row = 0;
        b.col = 0;
        b.row = 0;
        folder.kind = TileKind::Folder { children: vec![a, b] };

        let insert_at = self
            .data
            .tiles
            .iter()
            .position(|t| t.id == target_id)
            .unwrap_or(self.data.tiles.len());
        self.data.tiles.retain(|t| t.id != dragged_id && t.id != target_id);
        let insert_at = insert_at.min(self.data.tiles.len());
        self.data.tiles.insert(insert_at, folder);
        let fid = self.data.tiles[insert_at].id.clone();
        let (fcol, frow) = (self.data.tiles[insert_at].col, self.data.tiles[insert_at].row);
        let cols = self.data.settings.columns.clamp(4, 10);
        let pos = layout::layout_after_move(&self.data.tiles, cols, Some((fid.as_str(), fcol, frow)));
        for t in self.data.tiles.iter_mut() {
            if let Some((c, r)) = pos.get(&t.id) {
                t.col = *c;
                t.row = *r;
            }
        }
        let fsize = self.data.tiles[insert_at].size;
        let (fc, fr) = (self.data.tiles[insert_at].col, self.data.tiles[insert_at].row);
        let geo = self.geo();
        let final_rect = Self::tile_rect(&geo, fc, fr, fsize);

        // 动画：文件夹从松手位置滑到目标位置；旧的磁贴动画清掉
        self.anim.remove(dragged_id);
        self.anim.remove(target_id);
        if self.data.settings.animations {
            self.anim.insert(fid.clone(), dropped_rect);
        }
        self.merge_fx = Some(MergeFx {
            rect: final_rect,
            start: platform::now_secs(),
        });
        self.mark_dirty();
        self.toast(&format!("已合并为文件夹「{name}」（Ctrl+Z 可撤销）"));
        ctx.request_repaint();
        Some(fid)
    }

    pub fn move_child_to_main(&mut self, ctx: &egui::Context, folder_id: &str, child_id: &str, at: Option<(u32, u32)>) {
        let _ = folder_id;
        let Some(child) = self.data.find_any(child_id).cloned() else { return };
        self.push_undo("移出文件夹");
        let _ = self.detach_tile(child_id);
        let name = child.title.clone();
        self.add_tile(child, at);
        self.mark_dirty();
        self.toast(&format!("「{name}」已移回主面板"));
        ctx.request_repaint();
    }

    pub fn dissolve_folder(&mut self, ctx: &egui::Context, folder_id: &str) {
        let parent_id = self.data.parent_of(folder_id);
        let insert_pos = if let Some(pid) = &parent_id {
            self.data
                .find_any(pid)
                .and_then(|p| p.children())
                .and_then(|ch| ch.iter().position(|c| c.id == folder_id))
        } else {
            self.data.tiles.iter().position(|t| t.id == folder_id)
        };
        let Some(folder) = self.data.find_any(folder_id).cloned() else { return };
        let TileKind::Folder { children } = folder.kind else { return };
        self.push_undo("解散文件夹");
        let _ = self.detach_tile(folder_id);
        let nested = parent_id.is_some();
        if let Some(pid) = &parent_id {
            if let Some(p) = self.data.find_any_mut(pid) {
                if let Some(ch) = p.children_mut() {
                    let at = insert_pos.unwrap_or(ch.len()).min(ch.len());
                    for (i, c) in children.into_iter().enumerate() {
                        ch.insert((at + i).min(ch.len()), c);
                    }
                }
            }
        } else {
            for c in children {
                self.data.tiles.push(c);
            }
            layout::normalize_tiles(&mut self.data.tiles, self.data.settings.columns);
        }
        if self.open_folder.as_deref() == Some(folder_id) {
            self.open_folder = parent_id.clone();
            self.folder_page = 0;
            self.folder_swipe = None;
            if parent_id.is_none() {
                self.folder_back.clear();
            } else if self.folder_back.last() == parent_id.as_ref() {
                self.folder_back.pop();
            }
        }
        self.mark_dirty();
        self.toast(if nested {
            "文件夹已解散，子磁贴已移到上级文件夹"
        } else {
            "文件夹已解散，子磁贴已回到主面板"
        });
        ctx.request_repaint();
    }

    pub fn auto_arrange(&mut self) {
        self.push_undo("自动整理");
        layout::compact_tiles(&mut self.data.tiles, self.data.settings.columns.clamp(4, 10));
        self.mark_dirty();
        self.toast("已自动整理");
    }

    /* ============================ 待办 ============================ */

    pub fn add_todo(&mut self, text: &str) {
        let t = text.trim();
        if t.is_empty() {
            return;
        }
        // 未完成项始终在前半部分，保持顺序
        let idx = self
            .data
            .todos
            .iter()
            .position(|x| x.done)
            .unwrap_or(self.data.todos.len());
        self.data.todos.insert(idx, TodoItem::new(t));
        self.mark_dirty();
    }

    pub fn toggle_todo(&mut self, id: &str) {
        if let Some(pos) = self.data.todos.iter().position(|t| t.id == id) {
            let mut item = self.data.todos.remove(pos);
            item.done = !item.done;
            let idx = if item.done {
                self.data.todos.len()
            } else {
                self.data
                    .todos
                    .iter()
                    .position(|t| t.done)
                    .unwrap_or(self.data.todos.len())
            };
            self.data.todos.insert(idx, item);
            self.mark_dirty();
        }
    }

    pub fn delete_todo(&mut self, id: &str) {
        self.data.todos.retain(|t| t.id != id);
        self.mark_dirty();
    }

    pub fn clear_done_todos(&mut self) {
        self.data.todos.retain(|t| !t.done);
        self.mark_dirty();
    }

    pub fn reorder_todo(&mut self, from: usize, to: usize) {
        if from >= self.data.todos.len() || to >= self.data.todos.len() || from == to {
            return;
        }
        let item = self.data.todos.remove(from);
        self.data.todos.insert(to, item);
        self.mark_dirty();
    }

    /* ============================ 快捷键 ============================ */

    pub fn start_recording(&mut self, ctx: &egui::Context) {
        if let Some(h) = self.hotkey.as_mut() {
            h.pause();
        }
        self.recording = true;
        self.rec_error = None;
        ctx.request_repaint();
    }

    pub fn cancel_recording(&mut self, ctx: &egui::Context) {
        if self.recording {
            if let Some(h) = self.hotkey.as_mut() {
                h.resume();
            }
            self.recording = false;
            self.rec_error = None;
        }
        ctx.request_repaint();
    }

    pub fn try_apply_hotkey(&mut self, spec: &str) -> Result<(), String> {
        let spec = spec.to_string();
        if let Some(h) = self.hotkey.as_mut() {
            h.try_set(&spec)?;
        } else {
            let h = platform::register_hotkey(&spec)?;
            self.hotkey = Some(h);
        }
        self.data.settings.hotkey = spec;
        self.recording = false;
        self.rec_error = None;
        self.mark_dirty();
        Ok(())
    }

    /* ============================ 开机自启 ============================ */

    pub fn set_autostart(&mut self, enabled: bool) {
        self.data.settings.autostart = enabled;
        match store::set_autostart(enabled) {
            Ok(()) => {
                if let Some(t) = &self.tray {
                    let _ = t.autostart_item.set_checked(enabled);
                }
                self.toast(if enabled { "已开启开机自启" } else { "已关闭开机自启" });
                self.mark_dirty();
            }
            Err(e) => {
                self.data.settings.autostart = !enabled;
                self.toast(&e);
            }
        }
    }

    /* ============================ 导入导出 ============================ */

    pub fn do_export(&mut self, ctx: &egui::Context) {
        let name = format!("tileboard-backup-{}.json", chrono::Local::now().format("%Y%m%d-%H%M"));
        let picked = self.with_file_dialog(ctx, |parent| {
            rfd::FileDialog::new()
                .set_parent(parent)
                .add_filter("TileBoard 数据 (JSON)", &["json"])
                .set_title("导出数据")
                .set_file_name(&name)
                .save_file()
        });
        let Some(path) = picked else { return };
        match store::export_to_path(&path, &self.data) {
            Ok(()) => self.toast(&format!("已导出到 {}", path.display())),
            Err(e) => self.toast(&format!("导出失败: {e}")),
        }
    }

    pub fn do_import_pick(&mut self, ctx: &egui::Context) {
        let picked = self.with_file_dialog(ctx, |parent| {
            rfd::FileDialog::new()
                .set_parent(parent)
                .add_filter("TileBoard 数据 (JSON)", &["json"])
                .set_title("导入数据")
                .pick_file()
        });
        let Some(path) = picked else { return };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                self.toast(&format!("读取文件失败: {e}"));
                return;
            }
        };
        match store::parse_import(&text) {
            Ok(data) => {
                self.pending_import = Some(PendingImport {
                    data,
                    mode: ImportMode::Overwrite,
                    include_settings: false,
                });
            }
            Err(e) => self.toast(&format!("导入失败: {e}")),
        }
    }

    pub fn apply_import(&mut self, ctx: &egui::Context) {
        let Some(p) = self.pending_import.take() else { return };
        let mut imported = p.data;
        imported.version = store::DATA_VERSION;
        let mut applied_settings = false;
        match p.mode {
            ImportMode::Overwrite => {
                let keep_settings = if p.include_settings {
                    imported.settings.clone()
                } else {
                    self.data.settings.clone()
                };
                imported.settings = keep_settings;
                applied_settings = p.include_settings;
                self.data.tiles = imported.tiles;
                self.data.todos = imported.todos;
            }
            ImportMode::Merge => {
                let (added_tiles, added_todos) = store::merge_data(&mut self.data, &mut imported);
                self.undo_stack.clear();
                self.save_now();
                self.toast(&format!("合并完成：新增 {added_tiles} 个磁贴、{added_todos} 条待办"));
                ctx.request_repaint();
                return;
            }
        }
        // 覆盖模式
        self.temp_pinned = self.data.settings.pinned;
        platform::set_pinned(self.temp_pinned);
        self.data.settings.columns = self.data.settings.columns.clamp(4, 10);
        self.data.settings.gap = self.data.settings.gap.clamp(2.0, 20.0);
        layout::normalize_tiles(&mut self.data.tiles, self.data.settings.columns);
        if applied_settings {
            // 快捷键
            if let Some(hk) = self.hotkey.as_mut() {
                let _ = hk.resume();
                if let Err(e) = hk.try_set(&self.data.settings.hotkey) {
                    self.toast(&format!("快捷键未应用: {e}"));
                }
            }
            let _ = store::set_autostart(self.data.settings.autostart);
            if let Some(t) = &self.tray {
                let _ = t.autostart_item.set_checked(self.data.settings.autostart);
            }
        }
        self.undo_stack.clear();
        self.open_folder = None;
        self.folder_back.clear();
        self.folder_page = 0;
        self.folder_swipe = None;
        self.anim.clear();
        self.save_now();
        self.toast(if applied_settings {
            "导入完成（含外观与快捷键设置）"
        } else {
            "导入完成（已保留本机外观与快捷键设置）"
        });
        ctx.request_repaint();
    }

    /* ============================ 数据目录 ============================ */

    pub fn change_data_dir(&mut self, ctx: &egui::Context, new_dir: PathBuf) {
        if new_dir == self.data_dir {
            return;
        }
        let new_config = new_dir.join(store::CONFIG_FILE);
        let mut boot = store::load_bootstrap();
        if new_config.exists() {
            // 新目录已有配置：加载它
            boot.data_dir = if new_dir == store::default_data_dir() { None } else { Some(new_dir.to_string_lossy().to_string()) };
            if let Err(e) = store::save_bootstrap(&boot) {
                self.toast(&e);
                return;
            }
            let (d, existed) = store::load_data(&new_dir);
            if existed {
                self.data = d;
                self.temp_pinned = self.data.settings.pinned;
                platform::set_pinned(self.temp_pinned);
                self.data.settings.columns = self.data.settings.columns.clamp(4, 10);
                layout::normalize_tiles(&mut self.data.tiles, self.data.settings.columns);
                if let Some(hk) = self.hotkey.as_mut() {
                    let _ = hk.resume();
                    let _ = hk.try_set(&self.data.settings.hotkey);
                }
            }
        } else {
            // 新目录为空：把当前数据搬过去
            let _ = std::fs::create_dir_all(&new_dir);
            if let Err(e) = store::save_data(&new_dir, &self.data) {
                self.toast(&format!("写入新数据目录失败: {e}"));
                return;
            }
            boot.data_dir = if new_dir == store::default_data_dir() { None } else { Some(new_dir.to_string_lossy().to_string()) };
            if let Err(e) = store::save_bootstrap(&boot) {
                self.toast(&e);
                return;
            }
        }
        self.data_dir_custom = boot.data_dir.is_some();
        self.data_dir = new_dir;
        self.save_now();
        self.anim.clear();
        self.toast(&format!("数据目录已切换到 {}", self.data_dir.display()));
        ctx.request_repaint();
    }

    pub fn pick_data_dir(&mut self, ctx: &egui::Context) {
        let picked = self.with_file_dialog(ctx, |parent| {
            rfd::FileDialog::new().set_parent(parent).set_title("选择数据目录").pick_folder()
        });
        if let Some(dir) = picked {
            self.change_data_dir(ctx, dir);
        }
    }

    pub fn reset_data_dir(&mut self, ctx: &egui::Context) {
        let def = store::default_data_dir();
        self.change_data_dir(ctx, def);
    }

    /* ============================ 文件批量添加 ============================ */

    pub fn add_files_dialog(&mut self, ctx: &egui::Context) {
        let picked = self.with_file_dialog(ctx, |parent| {
            rfd::FileDialog::new()
                .set_parent(parent)
                .set_title("选择程序、文件或快捷方式（可多选）")
                .add_filter("程序与快捷方式", &["exe", "lnk", "url", "bat", "cmd", "ps1", "vbs", "msc"])
                .add_filter("所有文件", &["*"])
                .pick_files()
        });
        let Some(paths) = picked else { return };
        let mut ok = 0usize;
        for (i, p) in paths.iter().enumerate() {
            if self.add_path_tile(p, None).is_some() {
                ok += 1;
            }
            let _ = i;
        }
        if ok > 0 {
            self.save_now();
            self.toast(&format!("已添加 {ok} 个磁贴"));
        }
    }

    /// 把程序/文件加入指定文件夹
    pub fn add_files_to_folder(&mut self, ctx: &egui::Context, folder_id: &str) {
        let picked = self.with_file_dialog(ctx, |parent| {
            rfd::FileDialog::new()
                .set_parent(parent)
                .set_title("选择要放进文件夹的程序或文件（可多选）")
                .add_filter("程序与快捷方式", &["exe", "lnk", "url", "bat", "cmd", "ps1", "vbs"])
                .add_filter("所有文件", &["*"])
                .pick_files()
        });
        let Some(paths) = picked else { return };
        let mut added = 0usize;
        for p in paths {
            let ps = p.to_string_lossy().to_string();
            let title = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "新磁贴".into());
            let mut tile = Tile::new_app(&ps, "", title);
            if let Some(icon) = icons::extract_icon_png_b64(&ps) {
                tile.icon = Some(icon);
            }
            if let Some(avg) = icons::average_icon_color(&ps) {
                tile.color = rgb_to_hex(mix_color(avg, [10, 10, 10], 0.28));
            }
            if let Some(f) = self.data.find_any_mut(folder_id) {
                if let Some(children) = f.children_mut() {
                    tile.col = 0;
                    tile.row = 0;
                    children.push(tile);
                    added += 1;
                }
            }
        }
        if added > 0 {
            self.save_now();
            self.toast(&format!("已向文件夹添加 {added} 个磁贴"));
        }
    }

    pub fn reorder_folder_child(&mut self, folder_id: &str, from: usize, to: usize) {
        if let Some(f) = self.data.find_any_mut(folder_id) {
            if let Some(children) = f.children_mut() {
                if from < children.len() && to < children.len() && from != to {
                    let c = children.remove(from);
                    children.insert(to, c);
                    self.mark_dirty();
                }
            }
        }
    }

    /* ============================ 置顶（记住到配置） / 边框缩放 ============================ */

    /// 重新提取磁贴图标（文件夹磁贴的缩略图来自子磁贴图标）：
    /// folder_id 为 None 刷新整个面板；Some(fid) 只刷新该文件夹及其所有子文件夹。
    /// 手动更换过图标（custom_icon）的磁贴保持不变。返回 (发生变化的数量, 尝试刷新的数量)。
    pub fn refresh_thumbnails(&mut self, ctx: &egui::Context, folder_id: Option<&str>) -> (usize, usize) {
        let (changed, total) = if let Some(fid) = folder_id {
            match self.data.find_any_mut(fid).and_then(|f| f.children_mut()) {
                Some(ch) => Self::refresh_tile_icons(ch),
                None => (0, 0),
            }
        } else {
            Self::refresh_tile_icons(&mut self.data.tiles)
        };
        if changed > 0 {
            self.mark_dirty();
            self.save_now();
        }
        if total == 0 {
            self.toast("没有可刷新的磁贴缩略图");
        } else if changed > 0 {
            self.toast(&format!("已刷新 {changed} 个缩略图"));
        } else {
            self.toast("缩略图已是最新");
        }
        ctx.request_repaint();
        (changed, total)
    }

    fn refresh_tile_icons(tiles: &mut [Tile]) -> (usize, usize) {
        let mut changed = 0usize;
        let mut total = 0usize;
        for t in tiles.iter_mut() {
            match &mut t.kind {
                TileKind::App { path, .. } => {
                    if t.custom_icon {
                        continue;
                    }
                    total += 1;
                    if let Some(new_icon) = icons::refresh_icon_for_path(path) {
                        if t.icon.as_deref() != Some(new_icon.as_str()) {
                            t.icon = Some(new_icon);
                            changed += 1;
                        }
                    }
                }
                TileKind::Folder { children } => {
                    let (c, n) = Self::refresh_tile_icons(children);
                    changed += c;
                    total += n;
                }
                _ => {}
            }
        }
        (changed, total)
    }

    /// 切换置顶（写入配置，下次启动自动恢复）
    pub fn toggle_temp_pin(&mut self, ctx: &egui::Context) {
        self.temp_pinned = !self.temp_pinned;
        platform::set_pinned(self.temp_pinned);
        self.data.settings.pinned = self.temp_pinned;
        self.mark_dirty();
        if self.temp_pinned {
            self.toast("已置顶：保持最上层，失焦也不会收起（已记住，下次启动保持）");
        } else {
            self.toast("已取消置顶");
        }
        ctx.request_repaint();
    }

    /// 打开「添加商店应用（UWP）」选择框，后台读取开始菜单应用列表
    pub fn open_uwp_picker(&mut self, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(platform::list_uwp_apps());
        });
        self.uwp_rx = Some(rx);
        self.uwp_picker = Some(UwpPicker {
            apps: Vec::new(),
            loading: true,
            error: None,
            query: String::new(),
            focus: true,
        });
        ctx.request_repaint();
    }

    /// 添加 UWP 商店应用磁贴：自动通过 AppsFolder 提取高清图标与配色
    pub fn add_uwp_tile(&mut self, name: &str, app_id: &str) -> String {
        let path = format!("shell:AppsFolder\\{app_id}");
        let mut tile = Tile::new_app(&path, "", name.to_string());
        if let Some(icon) = icons::extract_icon_png_b64(&path) {
            tile.icon = Some(icon);
        }
        if let Some(avg) = icons::average_icon_color(&path) {
            tile.color = rgb_to_hex(mix_color(avg, [10, 10, 10], 0.28));
        }
        let id = self.add_tile(tile, None);
        self.save_now();
        id
    }

    fn cancel_window_resize(&mut self, ctx: &egui::Context) {
        let Some(st) = self.win_resize.take() else { return };
        self.data.settings.window_scale = st.start_scale_opt;
        self.data.settings.window_size = st.start_size_opt;
        self.data.settings.window_pos = st.start_pos;
        self.ui_zoom = st.start_scale;
        ctx.set_zoom_factor(st.start_scale);
        self.last_applied_rect = None;
        ctx.request_repaint();
    }

    /// 双击窗口边框：恢复默认大小（清除自由尺寸并恢复 100% 缩放）
    fn reset_window_scale(&mut self, ctx: &egui::Context) {
        if self.data.settings.window_size.is_some() || self.data.settings.window_scale.is_some() {
            self.data.settings.window_size = None;
            self.data.settings.window_scale = None;
            self.ui_zoom = 1.0;
            ctx.set_zoom_factor(1.0);
            self.last_applied_rect = None;
            self.mark_dirty();
            self.toast("已恢复默认窗口大小");
            ctx.request_repaint();
        }
    }

    /// 窗口边框自由缩放：拖动任意边/角可分别调整宽度、高度（右下角可只拉高/只拉宽），对边保持不动
    pub fn handle_window_frame(&mut self, ctx: &egui::Context) {
        const BORDER: f32 = 7.0;
        // 设置页为固定布局，不参与边框缩放
        if self.mode == PanelMode::Settings {
            return;
        }

        if let Some(st) = self.win_resize.clone() {
            ctx.set_cursor_icon(st.zone.cursor());
            if platform::mouse_left_down() {
                if let Some((cx, cy)) = platform::cursor_pos_physical() {
                    let dx = (cx - st.start_cursor.0) as f32;
                    let dy = (cy - st.start_cursor.1) as f32;
                    let moved = st.moved || dx.abs() > 2.0 || dy.abs() > 2.0;
                    if moved {
                        let (min_w, min_h) = self.natural_window_px(ctx);
                        let (bx, by, bw, bh) = st.start_rect;
                        let nw = if st.zone.has_w() {
                            (bw as f32 - dx).round() as i32
                        } else if st.zone.has_e() {
                            (bw as f32 + dx).round() as i32
                        } else {
                            bw
                        }
                        .max(min_w);
                        let nh = if st.zone.has_n() {
                            (bh as f32 - dy).round() as i32
                        } else if st.zone.has_s() {
                            (bh as f32 + dy).round() as i32
                        } else {
                            bh
                        }
                        .max(min_h);
                        let nx = if st.zone.has_w() { bx + bw - nw } else { bx };
                        let ny = if st.zone.has_n() { by + bh - nh } else { by };
                        platform::set_window_rect(nx, ny, nw, nh);
                        self.last_applied_rect = Some((nx, ny, nw, nh));
                        self.last_window_pos = Some((nx, ny));
                        if let Some(s) = self.win_resize.as_mut() {
                            s.moved = true;
                        }
                        ctx.request_repaint();
                    }
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            } else {
                let st = self.win_resize.take().unwrap();
                // 双击边框（等松手事件判定）：恢复默认大小
                let dbl = ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary));
                if st.moved {
                    let mut size_msg = String::new();
                    if let Some((x, y, w, h)) = platform::window_rect_physical() {
                        self.data.settings.window_pos = Some([x, y]);
                        self.data.settings.window_size = Some([w, h]);
                        let native = ctx.native_pixels_per_point().unwrap_or(1.0);
                        let z = self.target_zoom().max(0.1);
                        let lw = (w as f32 / (native * z)).round() as i32;
                        let lh = (h as f32 / (native * z)).round() as i32;
                        size_msg = format!("{lw}×{lh}");
                    }
                    self.last_applied_rect = None;
                    self.mark_dirty();
                    self.toast(&format!("窗口大小已调整为 {size_msg}（双击边框恢复默认）"));
                } else if dbl {
                    self.reset_window_scale(ctx);
                }
                ctx.request_repaint();
            }
            return;
        }

        let full = ctx.screen_rect();
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos())) else { return };
        let Some(zone) = border_zone(full, pos, BORDER) else { return };
        ctx.set_cursor_icon(zone.cursor());

        let pressed = ctx.input(|i| i.pointer.primary_pressed());

        if pressed {
            if let (Some(rect), Some(cur)) = (platform::window_rect_physical(), platform::cursor_pos_physical()) {
                let start_scale = self.data.settings.window_scale.unwrap_or(1.0);
                self.win_resize = Some(WindowResizeState {
                    zone,
                    start_rect: rect,
                    start_cursor: cur,
                    start_scale,
                    start_scale_opt: self.data.settings.window_scale,
                    start_size_opt: self.data.settings.window_size,
                    start_pos: self.data.settings.window_pos,
                    moved: false,
                });
                self.blur_hide_at = None;
                ctx.request_repaint();
            }
        }
    }

    /* ============================ Esc ============================ */

    pub fn handle_escape(&mut self, ctx: &egui::Context) {
        if self.win_resize.is_some() {
            self.cancel_window_resize(ctx);
        } else if self.resizing.is_some() {
            self.cancel_resize();
        } else if self.recording {
            self.cancel_recording(ctx);
        } else if self.rename_dialog.is_some() {
            self.rename_dialog = None;
        } else if self.url_dialog.is_some() {
            self.url_dialog = None;
        } else if self.uwp_picker.is_some() {
            self.uwp_picker = None;
            self.uwp_rx = None;
        } else if self.pending_import.is_some() {
            self.pending_import = None;
        } else if let Some(fid) = self.open_folder.clone() {
            self.open_folder = None;
            self.folder_back.clear();
            self.folder_page = 0;
            self.folder_swipe = None;
            self.drag = None;
            let _ = fid;
        } else if self.todo_open {
            self.todo_open = false;
            self.todo_drag = None;
        } else if self.mode == PanelMode::Settings {
            self.mode = PanelMode::Tiles;
        } else if !self.search.is_empty() {
            self.search.clear();
            self.search_sel = 0;
        } else {
            self.hide_panel(ctx);
        }
    }

    /* ============================ 帧循环 ============================ */

    fn handle_hotkey_recording(&mut self, ctx: &egui::Context) {
        if !self.recording {
            return;
        }
        let mut captured: Option<(String, bool)> = None; // (spec, cancel)
        ctx.input(|i| {
            for ev in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = ev
                {
                    if *key == egui::Key::Escape && modifiers.is_none() {
                        captured = Some((String::new(), true));
                        break;
                    }
                    if let Some(name) = egui_key_name(*key) {
                        let mut parts: Vec<String> = Vec::new();
                        if modifiers.ctrl {
                            parts.push("Ctrl".into());
                        }
                        if modifiers.alt {
                            parts.push("Alt".into());
                        }
                        if modifiers.shift {
                            parts.push("Shift".into());
                        }
                        if modifiers.mac_cmd {
                            parts.push("Win".into());
                        }
                        if parts.is_empty() {
                            captured = Some((format!("!{name}"), false));
                        } else {
                            parts.push(name);
                            captured = Some((parts.join("+"), false));
                        }
                        break;
                    }
                }
            }
        });
        if let Some((spec, cancel)) = captured {
            if cancel {
                self.cancel_recording(ctx);
            } else if let Some(stripped) = spec.strip_prefix('!') {
                self.rec_error = Some(format!("需要至少一个修饰键（Ctrl / Alt / Shift / Win）+ {stripped}"));
            } else {
                match self.try_apply_hotkey(&spec) {
                    Ok(()) => {
                        let s = spec.clone();
                        self.toast(&format!("快捷键已更新为 {s}"));
                    }
                    Err(e) => {
                        self.rec_error = Some(e);
                        // 恢复旧快捷键
                        if let Some(h) = self.hotkey.as_mut() {
                            h.resume();
                        }
                    }
                }
            }
        }
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        let events = self.bus.drain();
        for ev in events {
            match ev {
                AppEvent::Toggle => self.toggle_panel(ctx),
                AppEvent::Show => {
                    self.show_panel(ctx);
                    self.mode = PanelMode::Tiles;
                }
                AppEvent::Hide => self.hide_panel(ctx),
                AppEvent::OpenSettings => self.open_settings(ctx),
                AppEvent::ToggleAutostart => {
                    let v = !self.data.settings.autostart;
                    self.set_autostart(v);
                }
                AppEvent::Quit => {
                    self.save_now();
                    platform::set_quitting();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}

/// 判断指针是否落在窗口边框的可拖拽区域内（返回对应的边/角）
fn border_zone(rect: Rect, pos: egui::Pos2, b: f32) -> Option<EdgeResizeZone> {
    if pos.x < rect.left() - 2.0 || pos.x > rect.right() + 2.0 || pos.y < rect.top() - 2.0 || pos.y > rect.bottom() + 2.0 {
        return None;
    }
    let left = pos.x - rect.left() <= b;
    let right = rect.right() - pos.x <= b;
    let top = pos.y - rect.top() <= b;
    let bottom = rect.bottom() - pos.y <= b;
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => EdgeResizeZone::NW,
        (_, true, true, _) => EdgeResizeZone::NE,
        (true, _, _, true) => EdgeResizeZone::SW,
        (_, true, _, true) => EdgeResizeZone::SE,
        (true, _, _, _) => EdgeResizeZone::W,
        (_, true, _, _) => EdgeResizeZone::E,
        (_, _, true, _) => EdgeResizeZone::N,
        (_, _, _, true) => EdgeResizeZone::S,
        _ => return None,
    })
}

fn egui_key_name(key: egui::Key) -> Option<String> {
    use egui::Key::*;
    Some(match key {
        A => "A".into(),
        B => "B".into(),
        C => "C".into(),
        D => "D".into(),
        E => "E".into(),
        F => "F".into(),
        G => "G".into(),
        H => "H".into(),
        I => "I".into(),
        J => "J".into(),
        K => "K".into(),
        L => "L".into(),
        M => "M".into(),
        N => "N".into(),
        O => "O".into(),
        P => "P".into(),
        Q => "Q".into(),
        R => "R".into(),
        S => "S".into(),
        T => "T".into(),
        U => "U".into(),
        V => "V".into(),
        W => "W".into(),
        X => "X".into(),
        Y => "Y".into(),
        Z => "Z".into(),
        Num0 => "0".into(),
        Num1 => "1".into(),
        Num2 => "2".into(),
        Num3 => "3".into(),
        Num4 => "4".into(),
        Num5 => "5".into(),
        Num6 => "6".into(),
        Num7 => "7".into(),
        Num8 => "8".into(),
        Num9 => "9".into(),
        Space => "Space".into(),
        Tab => "Tab".into(),
        Enter => "Enter".into(),
        Backspace => "Backspace".into(),
        Delete => "Delete".into(),
        Insert => "Insert".into(),
        Home => "Home".into(),
        End => "End".into(),
        PageUp => "PageUp".into(),
        PageDown => "PageDown".into(),
        ArrowUp => "Up".into(),
        ArrowDown => "Down".into(),
        ArrowLeft => "Left".into(),
        ArrowRight => "Right".into(),
        F1 => "F1".into(),
        F2 => "F2".into(),
        F3 => "F3".into(),
        F4 => "F4".into(),
        F5 => "F5".into(),
        F6 => "F6".into(),
        F7 => "F7".into(),
        F8 => "F8".into(),
        F9 => "F9".into(),
        F10 => "F10".into(),
        F11 => "F11".into(),
        F12 => "F12".into(),
        _ => return None,
    })
}

impl eframe::App for TileApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_events(ctx);
        self.frames += 1;
        // 前两帧强制推进，确保初始隐藏/首次显示的命令落地
        if self.frames <= 2 {
            ctx.request_repaint();
        }
        self.apply_pending_show(ctx);
        if self.need_initial_hide && self.frames >= 1 {
            self.need_initial_hide = false;
            if !self.visible {
                platform::window_hide();
            }
        }
        self.handle_hotkey_recording(ctx);
        self.poll_window_moved();

        // 记录是否真正获得过焦点（避免刚显示时误判为失焦）
        let focused = ctx.input(|i| i.viewport().focused);
        if focused == Some(true) {
            self.focus_granted = true;
        }

        let now = platform::now_secs();
        // 呼出后若第一次置前被系统前台锁拒绝，短时间内持续重试，确保面板真的来到前台
        if self.visible && now < self.refocus_until {
            if platform::window_is_foreground() {
                self.refocus_until = 0.0;
            } else if now >= self.refocus_next {
                self.refocus_next = now + 0.12;
                platform::refocus_main_window();
                ctx.request_repaint_after(std::time::Duration::from_millis(60));
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(40));
            }
        }

        // 置顶期间定期校验并恢复最上层（防止被其他程序/系统改掉 Z 序）
        if self.visible && self.temp_pinned && now >= self.pin_check_at {
            self.pin_check_at = now + 0.5;
            platform::ensure_pinned();
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        // 失焦自动收起（带文件拖放/按住鼠标/置顶的豁免：置顶时失焦也保持显示在最上层）
        if self.visible
            && self.focus_granted
            && self.data.settings.close_on_blur
            && !self.temp_pinned
            && !self.dialog_active
            && !self.recording
            && self.mode == PanelMode::Tiles
            && !self.overlay_active()
            && self.drag.is_none()
            && self.resizing.is_none()
            && self.win_resize.is_none()
            && now - self.shown_at > 0.25
        {
            let hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
            if focused == Some(true) && !hovering_files {
                self.file_drag_active = false;
                self.blur_hide_at = None;
            } else if hovering_files {
                // 有文件正悬停在面板上：保持显示
                self.file_drag_active = true;
                self.blur_hide_at = None;
                ctx.request_repaint();
            } else if focused == Some(false) {
                let btn_down = platform::mouse_left_down();
                if self.file_drag_active {
                    // 文件拖到一半又移出窗口：松开鼠标后稍等再按失焦处理
                    if !btn_down {
                        self.file_drag_active = false;
                        self.blur_hide_at = Some(now + 0.35);
                    }
                    ctx.request_repaint_after(std::time::Duration::from_millis(60));
                } else if btn_down {
                    // 左键还按着（可能正从资源管理器拖文件过来）：先不收起
                    self.blur_hide_at = None;
                    ctx.request_repaint_after(std::time::Duration::from_millis(80));
                } else if let Some(t) = self.blur_hide_at {
                    if now >= t {
                        self.hide_panel(ctx);
                    } else {
                        ctx.request_repaint_after(std::time::Duration::from_millis(60));
                    }
                } else {
                    self.hide_panel(ctx);
                }
            }
        }

        if !self.visible {
            // 隐藏时也定期醒来一次，兜底消费可能未被即时唤醒的事件（如托盘菜单、再次启动）
            ctx.request_repaint_after(std::time::Duration::from_millis(600));
            return;
        }

        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        ui::render(self, ctx, dt);

        // 延迟保存
        if self.dirty {
            self.save_now();
        }

        // 清理过期提示
        if let Some((_, exp)) = &self.toast {
            if platform::now_secs() > *exp {
                self.toast = None;
            }
        }

        // 动画期间持续重绘
        if self.visible {
            if self.animating
                || self.drag.is_some()
                || self.resizing.is_some()
                || self.win_resize.is_some()
                || self.recording
            {
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            } else if ui::has_live_tiles(&self.data) {
                ctx.request_repaint_after(std::time::Duration::from_millis(1000));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_columns_matches_panel_width() {
        for cols in 4..=10u32 {
            let gap = 8.0;
            let panel_w = PAD_X * 2.0 + cols as f32 * CELL + (cols as f32 - 1.0) * gap;
            assert_eq!(TileApp::fit_columns_for_width(panel_w, gap), cols);
        }
        // 例如 804px 物理宽度在 125% DPI 下 = 643.2 逻辑宽度 → 9 列
        assert_eq!(TileApp::fit_columns_for_width(804.0 / 1.25, 8.0), 9);
        // 过窄时至少 4 列，过宽时最多 10 列
        assert_eq!(TileApp::fit_columns_for_width(100.0, 8.0), 4);
        assert_eq!(TileApp::fit_columns_for_width(3000.0, 8.0), 10);
    }
}
