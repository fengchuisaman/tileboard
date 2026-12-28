pub mod grid;
pub mod overlays;
pub mod settings;
pub mod widgets;

use crate::app::{PanelMode, TileApp, BOTTOM_PAD, PAD_X, TOP_H};
use crate::model::{hex_to_rgb, AppData, Settings, ThemeMode, TileKind};
use crate::store;
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Stroke};
use std::sync::Arc;

/// 配色
#[derive(Clone)]
pub struct Palette {
    pub dark: bool,
    pub panel: Color32,
    pub card: Color32,
    pub field: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub danger: Color32,
}

impl Palette {
    pub fn build(settings: &Settings) -> Self {
        let dark = match settings.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => !store::system_is_light(),
        };
        let ar = hex_to_rgb(&settings.accent).unwrap_or([43, 125, 233]);
        let accent = Color32::from_rgb(ar[0], ar[1], ar[2]);
        let a = (settings.opacity.clamp(0.5, 1.0) * 255.0) as u8;
        if dark {
            Palette {
                dark: true,
                panel: Color32::from_rgba_unmultiplied(21, 23, 28, a),
                card: Color32::from_rgb(33, 36, 43),
                field: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                hover: Color32::from_rgba_unmultiplied(255, 255, 255, 38),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 30),
                text: Color32::from_rgb(238, 240, 243),
                dim: Color32::from_rgb(156, 162, 171),
                accent,
                accent_text: Color32::WHITE,
                danger: Color32::from_rgb(232, 92, 92),
            }
        } else {
            Palette {
                dark: false,
                panel: Color32::from_rgba_unmultiplied(242, 243, 245, a),
                card: Color32::from_rgb(252, 252, 253),
                field: Color32::from_rgba_unmultiplied(0, 0, 0, 16),
                hover: Color32::from_rgba_unmultiplied(0, 0, 0, 28),
                border: Color32::from_rgba_unmultiplied(0, 0, 0, 34),
                text: Color32::from_rgb(26, 28, 32),
                dim: Color32::from_rgb(98, 104, 112),
                accent,
                accent_text: Color32::WHITE,
                danger: Color32::from_rgb(196, 44, 44),
            }
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut v = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.override_text_color = Some(self.text);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = self.card;
        v.window_stroke = Stroke::new(1.0_f32, self.border);
        v.window_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = Color32::TRANSPARENT;
        v.widgets.noninteractive.bg_fill = self.card;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        v.widgets.inactive.bg_fill = self.field;
        v.widgets.inactive.weak_bg_fill = self.field;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.bg_fill = self.hover;
        v.widgets.hovered.weak_bg_fill = self.hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.border);
        v.widgets.active.bg_fill = self.accent;
        v.widgets.active.weak_bg_fill = self.accent;
        v.selection.bg_fill = self.accent;
        v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.item_spacing = vec2(8.0, 6.0);
            s.spacing.button_padding = vec2(10.0, 5.0);
            s.visuals.window_shadow = egui::Shadow::NONE;
            s.visuals.popup_shadow = egui::Shadow::NONE;
        });
    }
}

/// 加载系统中文字体（微软雅黑 / 黑体 / 宋体 / 等线）
pub fn setup_fonts(ctx: &egui::Context) {
    let candidates = [
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\msyh.ttf",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\Deng.ttf",
        "C:\\Windows\\Fonts\\simsun.ttc",
    ];
    let mut fonts = egui::FontDefinitions::default();
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let data = egui::FontData::from_owned(bytes);
            fonts.font_data.insert("cjk".to_string(), Arc::new(data));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push("cjk".to_string());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("cjk".to_string());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

pub fn has_live_tiles(data: &AppData) -> bool {
    data.tiles
        .iter()
        .any(|t| matches!(t.kind, TileKind::Clock | TileKind::Todo))
}

/// 每帧渲染入口
pub fn render(app: &mut TileApp, ctx: &egui::Context, dt: f32) {
    app.animating = false;

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.handle_escape(ctx);
    }
    if !app.visible {
        return;
    }

    let pal = Palette::build(&app.data.settings);
    pal.apply(ctx);

    // 同步缩放与窗口物理尺寸/位置
    app.sync_window_geometry(ctx);

    // 窗口被手动拉宽时自动扩展列数（只增不减，尽量利用右侧空白；设置页固定不变）
    if app.mode == PanelMode::Tiles && app.win_resize.is_none() {
        let avail_w = ctx.screen_rect().width();
        let fit = TileApp::fit_columns_for_width(avail_w, app.data.settings.gap);
        if fit > app.data.settings.columns {
            app.data.settings.columns = fit;
            app.mark_dirty();
            ctx.request_repaint();
        }
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::default())
        .show(ctx, |ui| {
            let full = ui.max_rect();
            let p = ui.painter().clone();
            widgets::panel_bg(&p, full, &pal);
            match app.mode {
                PanelMode::Tiles => app.draw_tiles_view(ui, &pal, ctx, dt),
                PanelMode::Settings => app.draw_settings(ui, &pal, ctx),
            }
        });

    overlays::draw(app, ctx, &pal);

    // 窗口边框缩放（放在最后：边框上的光标与拖拽优先于内部控件）
    app.handle_window_frame(ctx);

    // 保证尺寸常量被引用（防止误删）
    let _ = (pos2(0.0, 0.0), PAD_X, TOP_H, BOTTOM_PAD);
}
