//! 磁贴网格视图：顶部栏、磁贴绘制与交互、拖拽、搜索

use crate::app::*;
use crate::layout;
use crate::model::*;
use crate::platform;
use crate::ui::widgets::*;
use crate::ui::Palette;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, TextureId, Ui, UiBuilder,
};
use std::collections::{HashMap, HashSet};

pub enum TileCtxAction {
    Open(Option<String>, String),
    OpenLocation(Option<String>, String),
    SetSize(String, TileSize),
    Rename(Option<String>, String),
    SetColor(Option<String>, String, String),
    PickIcon(Option<String>, String),
    Delete(Option<String>, String),
    MoveOutToMain(String, String),
    DissolveFolder(String),
    ManageTodo,
}

#[derive(Clone, Copy, PartialEq)]
enum BgAction {
    AddFiles,
    AddUwp,
    NewUrl,
    NewFolder,
    NewClock,
    NewTodo,
    RefreshThumbs,
    AutoArrange,
}

impl TileApp {
    /* ============================ 主视图 ============================ */

    pub fn draw_tiles_view(&mut self, ui: &mut Ui, pal: &Palette, ctx: &egui::Context, dt: f32) {
        let full = ui.max_rect();

        // Ctrl+Z 撤销（有输入焦点时不触发）
        let ctrl_z = ctx.input(|i| i.modifiers.ctrl && !i.modifiers.alt && i.key_pressed(egui::Key::Z));
        if ctrl_z && ctx.memory(|m| m.focused().is_none()) {
            self.undo(ctx);
        }

        // 拖入文件（资源管理器 / 桌面拖进窗口：快捷方式、程序、任意文件）
        let (dropped, hovering_n) = ctx.input(|i| {
            (
                i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<std::path::PathBuf>>(),
                i.raw.hovered_files.len(),
            )
        });
        let geo0 = self.geo();
        let file_pointer = ctx.input(|i| i.pointer.hover_pos());
        // 文件夹浮层打开时由浮层接管拖入（放到当前文件夹 / 子文件夹），主面板不抢
        let file_drop_folder = if self.open_folder.is_none() {
            file_pointer.and_then(|pt| self.folder_at_pointer(&geo0, pt))
        } else {
            None
        };
        if !dropped.is_empty() && self.open_folder.is_none() {
            self.push_undo(if file_drop_folder.is_some() { "拖入添加到文件夹" } else { "拖入添加磁贴" });
            let mut added = 0usize;
            let mut into_folder: Option<String> = None;
            if let Some((fid, fname, _)) = &file_drop_folder {
                // 松手位置在文件夹磁贴上：直接加入该文件夹
                added = self.add_paths_to_folder(fid, &dropped);
                into_folder = Some(fname.clone());
            } else {
                for (i, p) in dropped.iter().enumerate() {
                    let at = if i == 0 {
                        file_pointer.and_then(|pt| {
                            if pt.y > geo0.grid_top {
                                Some(Self::cell_for_pos(&geo0, pt, 2))
                            } else {
                                None
                            }
                        })
                    } else {
                        None
                    };
                    if self.add_path_tile(p, at).is_some() {
                        added += 1;
                    }
                }
            }
            if added > 0 {
                let now = platform::now_secs();
                self.file_drag_active = false;
                self.blur_hide_at = Some(now + 1.0);
                self.refocus_until = now + 1.0;
                self.refocus_next = 0.0;
                self.save_now();
                let msg = match into_folder {
                    Some(fname) => format!("已添加 {added} 个磁贴到文件夹「{fname}」（Ctrl+Z 可撤销）"),
                    None => format!("已添加 {added} 个磁贴（Ctrl+Z 可撤销）"),
                };
                self.toast(&msg);
                platform::refocus_main_window();
                ctx.request_repaint();
            }
        }

        let geo = self.geo();
        let panel_w = full.width();
        let panel_h = full.height();

        // 顶部栏
        let bg_from_bar = self.draw_top_bar(ui, pal, ctx, &geo);
        if let Some(a) = bg_from_bar {
            self.handle_bg_action(a, ctx);
        }

        // 背景交互（空白处右键）
        let mut bg_act: Option<BgAction> = None;
        let bg_rect = Rect::from_min_max(
            pos2(8.0, geo.grid_top),
            pos2((panel_w - 8.0).max(9.0), (panel_h - 8.0).max(geo.grid_top + 1.0)),
        );
        let bg_resp = ui.interact(bg_rect, Id::new("tb_grid_bg"), Sense::click_and_drag());
        if bg_resp.drag_started() && self.drag.is_none() && self.resizing.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        #[allow(deprecated)]
        bg_resp.context_menu(|ui| {
            if ui.button("添加程序 / 文件…").clicked() {
                bg_act = Some(BgAction::AddFiles);
                ui.close_menu();
            }
            if ui.button("添加商店应用（UWP）…").clicked() {
                bg_act = Some(BgAction::AddUwp);
                ui.close_menu();
            }
            if ui.button("新建网址磁贴…").clicked() {
                bg_act = Some(BgAction::NewUrl);
                ui.close_menu();
            }
            if ui.button("新建文件夹").clicked() {
                bg_act = Some(BgAction::NewFolder);
                ui.close_menu();
            }
            if ui.button("新建时钟磁贴").clicked() {
                bg_act = Some(BgAction::NewClock);
                ui.close_menu();
            }
            if ui.button("新建待办磁贴").clicked() {
                bg_act = Some(BgAction::NewTodo);
                ui.close_menu();
            }
            if ui.button("刷新缩略图").clicked() {
                bg_act = Some(BgAction::RefreshThumbs);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("自动整理").clicked() {
                bg_act = Some(BgAction::AutoArrange);
                ui.close_menu();
            }
        });

        // 搜索视图
        if !self.search.trim().is_empty() {
            self.draw_search(ui, pal, ctx, &geo);
            if let Some(a) = bg_act {
                self.handle_bg_action(a, ctx);
            }
            return;
        }

        // 拖拽状态更新（含松手结算）
        self.update_drag(ctx, &geo);
        self.update_resize(ctx, &geo);

        let cols = geo.cols;
        let drag_main = self.drag.clone().filter(|d| d.source == DragSource::Main);

        // 拖拽预览布局
        let preview: Option<HashMap<String, (u32, u32)>> = drag_main.as_ref().and_then(|d| {
            if d.hover_folder.is_some() || d.hover_merge.is_some() {
                let rest: Vec<Tile> = self.data.tiles.iter().filter(|t| t.id != d.id).cloned().collect();
                Some(layout::layout_after_move(&rest, cols, None))
            } else {
                d.target.map(|(c, r)| {
                    let w = self
                        .data
                        .tiles
                        .iter()
                        .find(|t| t.id == d.id)
                        .map(|t| t.size.cells().0)
                        .unwrap_or(2);
                    let c = c.min(cols.saturating_sub(w));
                    layout::layout_after_move(&self.data.tiles, cols, Some((d.id.as_str(), c, r)))
                })
            }
        });

        // 目标占位框
        if let Some(d) = &drag_main {
            if d.hover_folder.is_none() && d.hover_merge.is_none() {
                if let Some((c, r)) = d.target {
                    if let Some(t) = self.data.tiles.iter().find(|t| t.id == d.id) {
                        let w = t.size.cells().0.min(cols);
                        let c = c.min(cols.saturating_sub(w));
                        let gr = Self::tile_rect(&geo, c, r, t.size);
                        let p = ui.painter();
                        p.rect_filled(gr, CornerRadius::same(self.radius_u8()), with_alpha(pal.accent, 70));
                        p.rect_stroke(gr, CornerRadius::same(self.radius_u8()), Stroke::new(1.5_f32, with_alpha(pal.accent, 200)), StrokeKind::Inside);
                    }
                }
            }
        }

        // 绘制磁贴
        let tiles = self.data.tiles.clone();
        let mut acts: Vec<TileCtxAction> = Vec::new();
        self.animating = false;
        let resizing_now = self.resizing.clone();
        let merge_target_id: Option<String> = drag_main.as_ref().and_then(|d| d.hover_merge.clone());
        let now_t = ctx.input(|i| i.time) as f32;
        let mut hover_tip: Option<(String, String, Rect)> = None;
        for tile in &tiles {
            if drag_main.as_ref().map(|d| d.id == tile.id).unwrap_or(false) {
                continue;
            }
            let is_resizing = resizing_now.as_ref().map(|r| r.id == tile.id).unwrap_or(false);
            let base_rect = if let Some(rs) = &resizing_now {
                if rs.id == tile.id {
                    Self::tile_rect(&geo, rs.col, rs.row, rs.preview)
                } else {
                    match &preview {
                        Some(pv) => match pv.get(&tile.id) {
                            Some((c, r)) => Self::tile_rect(&geo, *c, *r, tile.size),
                            None => Self::tile_rect(&geo, tile.col, tile.row, tile.size),
                        },
                        None => Self::tile_rect(&geo, tile.col, tile.row, tile.size),
                    }
                }
            } else {
                match &preview {
                    Some(pv) => match pv.get(&tile.id) {
                        Some((c, r)) => Self::tile_rect(&geo, *c, *r, tile.size),
                        None => Self::tile_rect(&geo, tile.col, tile.row, tile.size),
                    },
                    None => Self::tile_rect(&geo, tile.col, tile.row, tile.size),
                }
            };
            let rect = if is_resizing {
                base_rect
            } else {
                self.anim_rect(&tile.id, base_rect, dt)
            };
            let resp = self.tile_widget(ui, ctx, pal, tile, rect, None, false, true, &mut acts);
            if resp.as_ref().map(|r| r.hovered()).unwrap_or(false)
                && drag_main.is_none()
                && resizing_now.is_none()
                && self.drag.is_none()
                && self.resizing.is_none()
                && !tile.title.trim().is_empty()
            {
                hover_tip = Some((tile.id.clone(), tile.title.clone(), rect));
            }
            if is_resizing {
                ui.painter().rect_stroke(
                    rect.expand(1.0),
                    CornerRadius::same(self.radius_u8().saturating_add(1)),
                    Stroke::new(2.0_f32, pal.accent),
                    StrokeKind::Outside,
                );
            }
            if let Some(r) = resp {
                if is_resizing {
                    // 缩放过程中不响应磁贴本身的点击/拖动
                } else if r.drag_started() {
                    let press = ctx.input(|i| i.pointer.press_origin()).unwrap_or(rect.center());
                    if in_resize_zone(rect, press) {
                        // 从右下角开始拖拽 = 自由缩放
                        let origin = Self::tile_rect(&geo, tile.col, tile.row, tile.size).min;
                        self.resizing = Some(ResizeState {
                            id: tile.id.clone(),
                            col: tile.col,
                            row: tile.row,
                            origin,
                            start: tile.size,
                            preview: tile.size,
                            moved: false,
                        });
                        ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                    } else {
                        let pointer = ctx
                            .input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()))
                            .unwrap_or(rect.center());
                        self.drag = Some(DragState {
                            source: DragSource::Main,
                            id: tile.id.clone(),
                            grab: pointer - rect.min,
                            tile_rect: rect,
                            target: None,
                            hover_folder: None,
                            hover_merge: None,
                            hover_outside_folder: false,
                        });
                    }
                } else if r.clicked() {
                    acts.push(TileCtxAction::Open(None, tile.id.clone()));
                }
                // 右下角缩放手柄（悬停或缩放时显示）
                if !is_resizing {
                    let hovered = r.hovered();
                    let on_handle = hovered
                        && ctx
                            .input(|i| i.pointer.hover_pos())
                            .map(|p| in_resize_zone(rect, p))
                            .unwrap_or(false);
                    if on_handle {
                        ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                    }
                    let alpha = if on_handle {
                        235
                    } else if hovered {
                        130
                    } else {
                        46
                    };
                    paint_resize_grip(ui.painter(), rect, with_alpha(text_on(tile_bg(tile)), alpha));
                }
            }
            // 拖到文件夹上的高亮
            if let Some(d) = &drag_main {
                if d.hover_folder.as_deref() == Some(tile.id.as_str()) {
                    ui.painter().rect_stroke(
                        rect.expand(2.0),
                        CornerRadius::same(self.radius_u8().saturating_add(2)),
                        Stroke::new(2.5_f32, pal.accent),
                        StrokeKind::Outside,
                    );
                }
            }
            // 拖到另一磁贴上：目标磁贴呼吸高亮（准备合并为文件夹）
            if merge_target_id.as_deref() == Some(tile.id.as_str()) {
                self.animating = true;
                paint_merge_target(ui.painter(), rect, pal, now_t);
            }
        }

        // 鼠标悬浮磁贴：短暂停留后显示完整名称
        let tip_key = "tb_tile_name_hover";
        if let Some((id, title, rect)) = hover_tip {
            if hover_tip_ready(ctx, tip_key, &id, 0.22) {
                paint_name_tooltip(
                    ctx,
                    &title,
                    rect,
                    Rect::from_min_size(Pos2::ZERO, vec2(panel_w, panel_h)),
                );
            }
        } else {
            hover_tip_clear(ctx, tip_key);
        }

        // 缩放时的尺寸提示气泡
        if let Some(rs) = &self.resizing {
            if rs.moved {
                if let Some(t) = tiles.iter().find(|t| t.id == rs.id) {
                    let label = format!("{}  {}×{}", t.title, rs.preview.w, rs.preview.h);
                    let r = Self::tile_rect(&geo, rs.col, rs.row, rs.preview);
                    let layer = egui::LayerId::new(egui::Order::Tooltip, Id::new("tb_resize_badge"));
                    let p = ctx.layer_painter(layer);
                    let font = FontId::proportional(12.0);
                    let tw = text_width(&p, &label, &font) + 20.0;
                    let x = r.max.x.min(panel_w - tw - 4.0).max(4.0);
                    let br = Rect::from_min_size(pos2(x, (r.max.y + 8.0).min(panel_h - 28.0)), vec2(tw, 24.0));
                    p.rect_filled(br, CornerRadius::same(12), with_alpha(pal.accent, 238));
                    p.text(br.center(), Align2::CENTER_CENTER, label, font, pal.accent_text);
                }
            }
        }

        // 空状态引导
        if tiles.is_empty() {
            let r = Rect::from_min_max(pos2(PAD_X, geo.grid_top), pos2(panel_w - PAD_X, geo.grid_top + geo.content_h.max(120.0)));
            let c = r.center();
            ui.painter().text(
                pos2(c.x, c.y - 22.0),
                Align2::CENTER_CENTER,
                "还没有磁贴",
                FontId::proportional(15.0),
                pal.dim,
            );
            ui.painter().text(
                pos2(c.x, c.y + 6.0),
                Align2::CENTER_CENTER,
                "点击右上角「＋ 添加」，或把程序 / 文件拖进面板",
                FontId::proportional(12.0),
                with_alpha(pal.dim, 190),
            );
            ui.painter().text(
                pos2(c.x, c.y + 28.0),
                Align2::CENTER_CENTER,
                "在空白处右键也可打开菜单",
                FontId::proportional(12.0),
                with_alpha(pal.dim, 190),
            );
        }

        // 正在拖拽的磁贴（跟随指针）
        if let Some(d) = &drag_main {
            if let Some(t) = tiles.iter().find(|t| t.id == d.id) {
                let mut tmp = Vec::new();
                if let Some(mid) = &d.hover_merge {
                    // 悬停在可合并磁贴上：被拖磁贴向目标中心靠拢、缩小并半透明（呼吸感），
                    // 让目标磁贴的合并光环 / 文件夹徽章从四周透出来
                    let target_rect = tiles
                        .iter()
                        .find(|x| x.id == *mid)
                        .map(|x| Self::tile_rect(&geo, x.col, x.row, x.size))
                        .unwrap_or(d.tile_rect);
                    let k = 0.5 + 0.5 * (now_t * 6.0).sin();
                    let from = d.tile_rect.center();
                    let to = target_rect.center();
                    let center = pos2(from.x + (to.x - from.x) * 0.85, from.y + (to.y - from.y) * 0.85);
                    let size = d.tile_rect.size() * (0.72 + 0.07 * k);
                    let r = Rect::from_center_size(center, size);
                    // 吸收光晕
                    ui.painter().rect_filled(
                        r.expand(6.0),
                        CornerRadius::same(self.radius_u8().saturating_add(4)),
                        with_alpha(pal.accent, (36.0 + 34.0 * k) as u8),
                    );
                    ui.scope(|ui| {
                        ui.set_opacity(0.80 + 0.1 * k);
                        self.tile_widget(ui, ctx, pal, t, r, None, true, false, &mut tmp);
                    });
                } else {
                    self.tile_widget(ui, ctx, pal, t, d.tile_rect, None, true, false, &mut tmp);
                }
                let mut badge: Option<String> = None;
                if let Some(fid) = &d.hover_folder {
                    if let Some(fname) = self
                        .data
                        .tiles
                        .iter()
                        .find(|t| t.id == *fid)
                        .map(|t| t.title.clone())
                    {
                        badge = Some(format!("放入文件夹「{fname}」"));
                    }
                } else if d.hover_merge.is_some() {
                    badge = Some("松开鼠标：合并为文件夹".to_string());
                }
                if let Some(label) = badge {
                    let p = ui.painter();
                    let font = FontId::proportional(12.0);
                    let w = text_width(p, &label, &font) + 18.0;
                    let br = Rect::from_center_size(
                        pos2(d.tile_rect.center().x, d.tile_rect.bottom() + 18.0),
                        vec2(w, 24.0),
                    );
                    p.rect_filled(br, CornerRadius::same(12), with_alpha(pal.accent, 235));
                    p.text(br.center(), Align2::CENTER_CENTER, label, font, pal.accent_text);
                }
            }
        }

        // 合并成功后的爆发特效（扩散光圈 + 放射光线）
        if let Some(fx) = self.merge_fx.clone() {
            let age = (platform::now_secs() - fx.start) as f32;
            let dur = 0.5_f32;
            if age < dur && age >= 0.0 {
                let p = (age / dur).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - p) * (1.0 - p);
                let painter = ui.painter();
                // 两圈依次扩散的圆角光环
                for (delay, weight) in [(0.0_f32, 1.0_f32), (0.22, 0.75)] {
                    let pp = ((p - delay) / (1.0 - delay)).clamp(0.0, 1.0);
                    if p < delay {
                        continue;
                    }
                    let e = 1.0 - (1.0 - pp) * (1.0 - pp);
                    let grow = 4.0 + 30.0 * e;
                    let alpha = (235.0 * (1.0 - pp)).clamp(0.0, 255.0) as u8;
                    let rr = fx.rect.expand(grow);
                    let rad = self.radius_u8().saturating_add(2).saturating_add((grow * 0.35) as u8);
                    painter.rect_stroke(
                        rr,
                        CornerRadius::same(rad),
                        Stroke::new(3.0 * weight * (1.0 - pp) + 1.0, with_alpha(pal.accent, alpha)),
                        StrokeKind::Outside,
                    );
                }
                // 放射光线
                let c = fx.rect.center();
                let accent_a = (220.0 * (1.0 - p)).clamp(0.0, 255.0) as u8;
                let rays = 10;
                let base = fx.rect.width().min(fx.rect.height()) * 0.5;
                for i in 0..rays {
                    let ang = i as f32 / rays as f32 * std::f32::consts::TAU + 0.25;
                    let dir = vec2(ang.cos(), ang.sin());
                    let d1 = base + 10.0 + 26.0 * ease;
                    let d2 = d1 + 12.0 * (1.0 - p) + 4.0;
                    if fx.rect.contains(c + dir * base) {
                        painter.line_segment(
                            [c + dir * d1, c + dir * d2],
                            Stroke::new(2.2 * (1.0 - p) + 0.6, with_alpha(pal.accent, accent_a)),
                        );
                    }
                }
                // 中心闪光
                if p < 0.45 {
                    let a = (150.0 * (1.0 - p / 0.45)).clamp(0.0, 255.0) as u8;
                    painter.rect_filled(fx.rect, CornerRadius::same(self.radius_u8()), with_alpha(pal.accent, a));
                }
                self.animating = true;
            } else {
                self.merge_fx = None;
            }
        }

        // 拖入文件悬停时的高亮提示
        if hovering_n > 0 {
            if let Some((_, fname, fr)) = &file_drop_folder {
                // 悬停在文件夹磁贴上：只高亮该文件夹，提示会把文件放进文件夹
                ui.painter().rect_stroke(
                    fr.expand(2.0),
                    CornerRadius::same(self.radius_u8().saturating_add(2)),
                    Stroke::new(2.5_f32, with_alpha(pal.accent, 235)),
                    StrokeKind::Outside,
                );
                let msg = format!("松开鼠标：添加 {hovering_n} 个项目到文件夹「{fname}」");
                let font = FontId::proportional(13.0);
                let tw = text_width(ui.painter(), &msg, &font) + 28.0;
                let dr = Rect::from_center_size(pos2(fr.center().x, (fr.max.y + 22.0).min(panel_h - 22.0)), vec2(tw, 30.0));
                ui.painter().rect_filled(dr, CornerRadius::same(15), with_alpha(pal.accent, 242));
                ui.painter().text(dr.center(), Align2::CENTER_CENTER, msg, font, pal.accent_text);
            } else {
                let full_r = Rect::from_min_size(Pos2::ZERO, vec2(panel_w, panel_h));
                ui.painter().rect_stroke(
                    full_r.shrink(3.0),
                    CornerRadius::same(10),
                    Stroke::new(2.5_f32, with_alpha(pal.accent, 235)),
                    StrokeKind::Inside,
                );
                let msg = format!("松开鼠标：添加 {hovering_n} 个项目为磁贴");
                let font = FontId::proportional(13.0);
                let tw = text_width(ui.painter(), &msg, &font) + 28.0;
                let br = Rect::from_center_size(pos2(panel_w * 0.5, panel_h - 26.0), vec2(tw, 30.0));
                ui.painter().rect_filled(br, CornerRadius::same(15), with_alpha(pal.accent, 242));
                ui.painter().text(br.center(), Align2::CENTER_CENTER, msg, font, pal.accent_text);
            }
        }

        // 清理动画缓存
        let ids: HashSet<String> = tiles.iter().map(|t| t.id.clone()).collect();
        self.anim.retain(|k, _| ids.contains(k));

        // 执行磁贴动作
        self.apply_tile_actions(ctx, acts);

        // 未拖拽但有悬停动画时不重绘；由 update 统一处理

        if let Some(a) = bg_act {
            self.handle_bg_action(a, ctx);
        }
    }

    fn handle_bg_action(&mut self, act: BgAction, ctx: &egui::Context) {
        match act {
            BgAction::AddFiles => self.add_files_dialog(ctx),
            BgAction::AddUwp => self.open_uwp_picker(ctx),
            BgAction::NewUrl => {
                self.url_dialog = Some(UrlDialog {
                    title: String::new(),
                    url: String::new(),
                    focus: true,
                    error: None,
                });
            }
            BgAction::NewFolder => {
                self.add_folder_tile();
            }
            BgAction::NewClock => {
                self.add_clock_tile();
                self.toast("已添加时钟磁贴");
            }
            BgAction::NewTodo => {
                self.add_todo_tile();
                self.toast("已添加待办磁贴");
            }
            BgAction::RefreshThumbs => {
                self.refresh_thumbnails(ctx, None);
            }
            BgAction::AutoArrange => self.auto_arrange(),
        }
    }

    pub fn apply_tile_actions(&mut self, ctx: &egui::Context, acts: Vec<TileCtxAction>) {
        for a in acts {
            match a {
                TileCtxAction::Open(c, id) => self.launch_tile(ctx, c.as_deref(), &id),
                TileCtxAction::OpenLocation(c, id) => {
                    if let Some(t) = Self::find_tile(&self.data, c.as_deref(), &id) {
                        if let TileKind::App { path, .. } = &t.kind {
                            let p = path.clone();
                            if let Err(e) = platform::open_file_location(&p) {
                                self.toast(&e);
                            }
                        }
                    }
                }
                TileCtxAction::SetSize(id, sz) => self.set_tile_size(&id, sz),
                TileCtxAction::Rename(c, id) => {
                    let title = Self::find_tile(&self.data, c.as_deref(), &id)
                        .map(|t| t.title.clone())
                        .unwrap_or_default();
                    self.rename_dialog = Some(RenameDialog {
                        container: c,
                        tile_id: id,
                        buffer: title,
                        focus: true,
                    });
                }
                TileCtxAction::SetColor(c, id, color) => self.set_tile_color(c.as_deref(), &id, &color),
                TileCtxAction::PickIcon(c, id) => self.pick_icon_for_tile(ctx, c, id),
                TileCtxAction::Delete(c, id) => self.delete_tile(c.as_deref(), &id),
                TileCtxAction::MoveOutToMain(fid, cid) => self.move_child_to_main(ctx, &fid, &cid, None),
                TileCtxAction::DissolveFolder(fid) => self.dissolve_folder(ctx, &fid),
                TileCtxAction::ManageTodo => {
                    self.todo_open = true;
                    self.todo_focus = true;
                }
            }
        }
    }

    pub fn radius_u8(&self) -> u8 {
        self.data.settings.radius.clamp(0.0, 24.0) as u8
    }

    /* ============================ 顶部栏 ============================ */

    fn draw_top_bar(&mut self, ui: &mut Ui, pal: &Palette, ctx: &egui::Context, _geo: &Geo) -> Option<BgAction> {
        let full = ui.max_rect();
        let bar = Rect::from_min_size(full.min, vec2(full.width(), TOP_H));
        // 顶部栏按住可拖动窗口（搜索框与按钮在之后注册，会优先响应各自交互）；留出窗口边框用于缩放
        let drag_bar = Rect::from_min_max(
            pos2(full.min.x + 8.0, full.min.y + 8.0),
            pos2((full.max.x - 8.0).max(full.min.x + 9.0), bar.max.y),
        );
        window_drag_area(ui, ctx, drag_bar, Id::new("tb_topbar_drag"));
        let p = ui.painter().clone();
        let lx = PAD_X - 2.0;
        let ly = bar.center().y - 8.0;
        let logo = [
            (lx, ly, pal.accent),
            (lx + 9.0, ly, with_alpha(pal.text, 100)),
            (lx, ly + 9.0, with_alpha(pal.text, 70)),
            (lx + 9.0, ly + 9.0, with_alpha(pal.text, 40)),
        ];
        for (x, y, c) in logo {
            p.rect_filled(Rect::from_min_size(pos2(x, y), vec2(7.0, 7.0)), CornerRadius::same(2), c);
        }

        let right_w = 258.0;
        let field_rect = Rect::from_min_max(
            pos2(lx + 26.0, bar.center().y - 15.0),
            pos2(bar.max.x - PAD_X - right_w, bar.center().y + 15.0),
        );
        p.rect_filled(field_rect, CornerRadius::same(8), pal.field);
        // 搜索小图标
        let si = pos2(field_rect.left() + 13.0, field_rect.center().y - 1.0);
        p.circle_stroke(si, 4.5, Stroke::new(1.4_f32, pal.dim));
        p.line_segment([si + vec2(3.2, 3.2), si + vec2(6.5, 6.5)], Stroke::new(1.4_f32, pal.dim));

        let inner = Rect::from_min_max(pos2(field_rect.left() + 26.0, field_rect.top() + 5.0), pos2(field_rect.right() - 8.0, field_rect.bottom() - 5.0));
        ui.scope_builder(
            UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
                let te = egui::TextEdit::singleline(&mut self.search)
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .hint_text(RichText::new("搜索磁贴…").color(pal.dim).size(13.0))
                    .font(FontId::proportional(13.0));
                let r = ui.add(te);
                if r.changed() {
                    self.search_sel = 0;
                }
            },
        );

        // 右侧按钮
        let right_rect = Rect::from_min_max(
            pos2(bar.max.x - PAD_X - right_w + 4.0, bar.center().y - 15.0),
            pos2(bar.max.x - PAD_X + 4.0, bar.center().y + 15.0),
        );
        let mut act: Option<BgAction> = None;
        let mut pin_clicked = false;
        let mut refresh_clicked = false;
        let mode_now = self.mode;
        let _ = mode_now;
        let pinned_now = self.temp_pinned;
        ui.scope_builder(
            UiBuilder::new().max_rect(right_rect).layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let pin_tip = if pinned_now {
                    "已置顶：保持最上层，失焦也不会收起；点击取消（已记住，下次启动保持）"
                } else {
                    "置顶：让面板始终显示在其他窗口之上（失焦不收起，会记住到配置）"
                };
                if pin_button(ui, pal, pinned_now).on_hover_text(pin_tip).clicked() {
                    pin_clicked = true;
                }
                if pill_button(ui, pal, "设置", false, false).clicked() {
                    self.mode = PanelMode::Settings;
                }
                if pill_button(ui, pal, "刷新缩略图", false, false)
                    .on_hover_text("重新提取所有磁贴的高清图标与文件夹缩略图（不会覆盖手动更换的图标）")
                    .clicked()
                {
                    refresh_clicked = true;
                }
                #[allow(deprecated)]
                ui.menu_button(RichText::new("＋ 添加").size(13.0), |ui| {
                    if ui.button("添加程序 / 文件…").clicked() {
                        act = Some(BgAction::AddFiles);
                        ui.close_menu();
                    }
                    if ui.button("添加商店应用（UWP）…").clicked() {
                        act = Some(BgAction::AddUwp);
                        ui.close_menu();
                    }
                    if ui.button("新建网址磁贴…").clicked() {
                        act = Some(BgAction::NewUrl);
                        ui.close_menu();
                    }
                    if ui.button("新建文件夹").clicked() {
                        act = Some(BgAction::NewFolder);
                        ui.close_menu();
                    }
                    if ui.button("新建时钟磁贴").clicked() {
                        act = Some(BgAction::NewClock);
                        ui.close_menu();
                    }
                    if ui.button("新建待办磁贴").clicked() {
                        act = Some(BgAction::NewTodo);
                        ui.close_menu();
                    }
                });
            },
        );
        if pin_clicked {
            self.toggle_temp_pin(ctx);
        }
        if refresh_clicked {
            self.refresh_thumbnails(ctx, None);
        }
        act
    }

    /* ============================ 搜索 ============================ */

    fn draw_search(&mut self, ui: &mut Ui, pal: &Palette, ctx: &egui::Context, geo: &Geo) {
        let q = self.search.trim().to_lowercase();
        let mut results: Vec<(Option<String>, Tile)> = Vec::new();
        fn collect(tiles: &[Tile], q: &str, parent: Option<&str>, out: &mut Vec<(Option<String>, Tile)>) {
            for t in tiles {
                if t.title.to_lowercase().contains(q) || t.subtitle().to_lowercase().contains(q) {
                    out.push((parent.map(|s| s.to_string()), t.clone()));
                }
                if let Some(ch) = t.children() {
                    collect(ch, q, Some(t.id.as_str()), out);
                }
            }
        }
        collect(&self.data.tiles, &q, None, &mut results);
        let (down, up, enter) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::Enter),
            )
        });
        if down {
            self.search_sel = (self.search_sel + 1).min(results.len().saturating_sub(1));
        }
        if up {
            self.search_sel = self.search_sel.saturating_sub(1);
        }
        let sel = self.search_sel.min(results.len().saturating_sub(1));
        let mut launch: Option<(Option<String>, String)> = None;
        if enter {
            if let Some((c, t)) = results.get(sel) {
                launch = Some((c.clone(), t.id.clone()));
            }
        }

        // 预取图标纹理
        let mut texs: Vec<Option<TextureId>> = Vec::with_capacity(results.len());
        for (_, t) in &results {
            let tex = t.icon.as_deref().and_then(|b| self.icon_tex(ctx, b));
            texs.push(tex);
        }

        let area = Rect::from_min_max(
            pos2(PAD_X, geo.grid_top + 2.0),
            pos2(geo.panel_w - PAD_X, geo.grid_top + geo.content_h),
        );
        let panel_h = ui.max_rect().height();
        let area = Rect::from_min_max(area.min, pos2(area.max.x, area.max.y.min(panel_h - BOTTOM_PAD)));

        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if results.is_empty() {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("没有找到匹配的磁贴").color(pal.dim).size(13.0));
                    });
                }
                for (i, (container, tile)) in results.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                    let is_sel = i == sel;
                    if is_sel {
                        ui.painter().rect_filled(rect, CornerRadius::same(8), with_alpha(pal.accent, 90));
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(8), pal.hover);
                    }
                    let bg = tile_bg(tile);
                    let ir = Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - 14.0), vec2(28.0, 28.0));
                    ui.painter().rect_filled(ir, CornerRadius::same(6), bg);
                    if let Some(tex) = texs.get(i).copied().flatten() {
                        let icon_r = ir.shrink(4.0);
                        ui.painter().image(tex, icon_r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    } else {
                        let ch: String = tile.title.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
                        ui.painter().text(ir.center(), Align2::CENTER_CENTER, ch, FontId::proportional(15.0), text_on(bg));
                    }
                    ui.painter().text(
                        pos2(rect.left() + 46.0, rect.center().y - 2.0),
                        Align2::LEFT_BOTTOM,
                        fit_text(ui.painter(), &tile.title, &FontId::proportional(13.5), rect.width() - 120.0),
                        FontId::proportional(13.5),
                        pal.text,
                    );
                    ui.painter().text(
                        pos2(rect.left() + 46.0, rect.center().y + 2.0),
                        Align2::LEFT_TOP,
                        fit_text(ui.painter(), &tile.subtitle(), &FontId::proportional(11.0), rect.width() - 120.0),
                        FontId::proportional(11.0),
                        pal.dim,
                    );
                    let kind_txt = if container.is_some() { "文件夹内" } else { tile.kind.type_label() };
                    ui.painter().text(
                        pos2(rect.right() - 8.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        kind_txt,
                        FontId::proportional(11.0),
                        pal.dim,
                    );
                    if resp.clicked() {
                        launch = Some((container.clone(), tile.id.clone()));
                    }
                }
            });
        });

        if let Some((c, id)) = launch {
            self.search.clear();
            self.search_sel = 0;
            self.launch_tile(ctx, c.as_deref(), &id);
        }
    }

    /* ============================ 拖拽 ============================ */

    fn update_drag(&mut self, ctx: &egui::Context, geo: &Geo) {
        let Some(drag) = self.drag.clone() else { return };
        if drag.source != DragSource::Main {
            return;
        }
        let pointer = ctx
            .input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
        let down = ctx.input(|i| i.pointer.primary_down());
        let Some(p) = pointer else { return };
        let mut d = drag.clone();

        if down {
            d.tile_rect = Rect::from_min_size(p - d.grab, d.tile_rect.size());
            let tile = self.data.tiles.iter().find(|t| t.id == d.id);
            let (w, _) = tile.map(|t| t.size.cells()).unwrap_or((2, 2));
            let w = w.min(geo.cols);
            let top_left = d.tile_rect.min;
            let cf = ((top_left.x - PAD_X) / geo.pitch).round();
            let rf = ((top_left.y - geo.grid_top) / geo.pitch).round();
            let c = (cf as i32).clamp(0, (geo.cols - w) as i32) as u32;
            let r = (rf as i32).max(0) as u32;
            d.target = Some((c.min(geo.cols.saturating_sub(w)), r));

            // 悬停文件夹（按磁贴的原始布局位置判定，避免拖拽预览把文件夹先推走导致永远命不中）
            d.hover_folder = None;
            for t in &self.data.tiles {
                if t.id == d.id || !t.is_folder() {
                    continue;
                }
                let r = Self::tile_rect(geo, t.col, t.row, t.size);
                if r.contains(p) {
                    d.hover_folder = Some(t.id.clone());
                    break;
                }
            }
            // 悬停到另一个普通磁贴上：准备合并为文件夹（两个磁贴都必须是可放入文件夹的类型）
            d.hover_merge = None;
            if d.hover_folder.is_none() {
                let dragged_ok = self
                    .data
                    .tiles
                    .iter()
                    .find(|t| t.id == d.id)
                    .map(|t| t.can_be_in_folder())
                    .unwrap_or(false);
                if dragged_ok {
                    for t in &self.data.tiles {
                        if t.id == d.id || !t.can_be_in_folder() {
                            continue;
                        }
                        // 用磁贴的原始布局位置判定：拖拽预览时其它磁贴虽然会在画面上让位，
                        // 但松手合并的落点应以「原来的那个磁贴」为准，避免目标被预览推走后永远命不中
                        let r = Self::tile_rect(geo, t.col, t.row, t.size);
                        if r.contains(p) {
                            d.hover_merge = Some(t.id.clone());
                            break;
                        }
                    }
                }
            }
            self.drag = Some(d);
        } else {
            // 松手结算
            self.drag = None;
            let window_rect = Rect::from_min_size(Pos2::ZERO, ctx.screen_rect().size());
            if let Some(fid) = d.hover_folder.clone() {
                self.anim.remove(&d.id);
                self.move_tile_to_folder(ctx, &d.id, &fid);
                return;
            }
            if let Some(mid) = d.hover_merge.clone() {
                self.anim.remove(&d.id);
                self.merge_tiles_into_folder(ctx, &d.id, &mid, d.tile_rect);
                return;
            }
            if !window_rect.contains(p) {
                // 拖出窗口：取消，回到原位
                let tile = self.data.tiles.iter().find(|t| t.id == d.id).cloned();
                if let Some(t) = tile {
                    let target = Self::tile_rect(geo, t.col, t.row, t.size);
                    self.anim.insert(d.id.clone(), target);
                }
                return;
            }
            if let Some((c0, r)) = d.target {
                if let Some(t) = self.data.tiles.iter().find(|t| t.id == d.id).cloned() {
                    let w = t.size.cells().0.min(geo.cols);
                    let c = c0.min(geo.cols.saturating_sub(w));
                    self.push_undo("移动磁贴");
                    let pos = layout::layout_after_move(&self.data.tiles, geo.cols, Some((&d.id, c, r)));
                    for tt in self.data.tiles.iter_mut() {
                        if let Some((nc, nr)) = pos.get(&tt.id) {
                            tt.col = *nc;
                            tt.row = *nr;
                        }
                    }
                    self.anim.insert(d.id.clone(), d.tile_rect);
                    self.mark_dirty();
                }
            }
        }
    }

    /// 处理右下角手柄拖拽缩放：实时吸附到网格单元格，松手后提交并让碰撞磁贴让位
    fn update_resize(&mut self, ctx: &egui::Context, geo: &Geo) {
        let Some(rs) = self.resizing.clone() else { return };
        let pointer = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
        let down = ctx.input(|i| i.pointer.primary_down());
        if down {
            if let Some(p) = pointer {
                let max_w = geo.cols.saturating_sub(rs.col).max(1);
                let wf = ((p.x - rs.origin.x + geo.gap) / geo.pitch).round();
                let hf = ((p.y - rs.origin.y + geo.gap) / geo.pitch).round();
                let w = (wf as i32).clamp(1, max_w as i32) as u32;
                let h = (hf as i32).clamp(1, TileSize::MAX_H as i32) as u32;
                let preview = TileSize::new(w, h);
                let mut r2 = rs;
                r2.preview = preview;
                r2.moved = true;
                self.resizing = Some(r2);
            }
            ctx.request_repaint();
        } else {
            self.resizing = None;
            if rs.moved && rs.preview != rs.start {
                self.push_undo("调整大小");
                self.commit_resize(&rs.id, rs.preview, rs.col, rs.row);
            }
        }
    }

    pub fn cell_for_pos(geo: &Geo, p: Pos2, w: u32) -> (u32, u32) {
        let w = w.min(geo.cols);
        let cf = ((p.x - PAD_X) / geo.pitch).round();
        let rf = ((p.y - geo.grid_top) / geo.pitch).round();
        let c = (cf as i32).clamp(0, (geo.cols - w) as i32) as u32;
        let r = (rf as i32).max(0) as u32;
        (c.min(geo.cols.saturating_sub(w)), r)
    }

    fn anim_rect(&mut self, id: &str, target: Rect, dt: f32) -> Rect {
        if !self.data.settings.animations {
            self.anim.insert(id.to_string(), target);
            return target;
        }
        match self.anim.get(id).copied() {
            Some(cur) => {
                let t = (dt * 16.0).min(1.0);
                let next = lerp_rect(cur, target, t);
                let done = (next.min - target.min).length() < 0.5 && (next.max - target.max).length() < 0.5;
                let out = if done { target } else { next };
                self.anim.insert(id.to_string(), out);
                if !done {
                    self.animating = true;
                }
                out
            }
            None => {
                self.anim.insert(id.to_string(), target);
                target
            }
        }
    }

    /* ============================ 磁贴绘制 ============================ */

    pub fn icon_tex(&mut self, ctx: &egui::Context, b64: &str) -> Option<TextureId> {
        let key = hash_str(b64);
        if let Some(h) = self.icon_cache.get(&key) {
            return Some(h.id());
        }
        let (w, h, pix) = crate::icons::decode_icon_b64(b64)?;
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pix);
        // 开启 mipmap：256px 高清图标缩成 16~50px 小缩略图时更清晰、不闪烁
        let opts = egui::TextureOptions {
            magnification: egui::TextureFilter::Linear,
            minification: egui::TextureFilter::Linear,
            wrap_mode: egui::TextureWrapMode::ClampToEdge,
            mipmap_mode: Some(egui::TextureFilter::Linear),
        };
        let handle = ctx.load_texture(format!("tb_icon_{key}"), img, opts);
        let id = handle.id();
        self.icon_cache.insert(key, handle);
        Some(id)
    }

    /// 绘制并交互单块磁贴；返回交互 Response（不可交互时为 None）
    pub fn tile_widget(
        &mut self,
        ui: &Ui,
        ctx: &egui::Context,
        pal: &Palette,
        tile: &Tile,
        rect: Rect,
        container: Option<&str>,
        floating: bool,
        interactive: bool,
        acts: &mut Vec<TileCtxAction>,
    ) -> Option<Response> {
        let resp = if interactive {
            Some(ui.interact(rect, Id::new(("tb_tile", tile.id.as_str())), Sense::click_and_drag()))
        } else {
            None
        };
        let hovered = resp.as_ref().map(|r| r.hovered()).unwrap_or(false);
        let radius = CornerRadius::same(self.radius_u8());
        let bg0 = tile_bg(tile);
        let is_folder = matches!(tile.kind, TileKind::Folder { .. });
        // 文件夹磁贴透明显示，让内部图标缩略图直接透出来；文字用主题前景色保证可读
        let fg = if is_folder { pal.text } else { text_on(bg0) };
        let mut bg = bg0;
        if hovered && !floating {
            bg = mixc(bg, Color32::WHITE, 0.10);
        }
        if floating {
            bg = mixc(bg, Color32::WHITE, 0.08);
        }
        let painter = ui.painter().clone();
        if floating {
            painter.rect_filled(rect.translate(vec2(0.0, 7.0)).expand(2.0), radius, Color32::from_black_alpha(70));
        }
        if is_folder {
            // 默认完全透明；仅悬停 / 拖动时给一层很淡的底色提示可交互
            if floating {
                painter.rect_filled(rect, radius, with_alpha(bg, 205));
            } else if hovered {
                painter.rect_filled(rect, radius, with_alpha(bg0, 52));
            }
        } else {
            painter.rect_filled(rect, radius, bg);
        }
        if is_folder {
            // 透明文件夹始终带圆角边框：透明底色下也能看清磁贴的实际范围与占位
            let stroke = if floating {
                Stroke::new(1.6_f32, with_alpha(pal.accent, 225))
            } else if hovered && interactive {
                Stroke::new(1.8_f32, with_alpha(pal.accent, 180))
            } else {
                Stroke::new(1.2_f32, with_alpha(fg, 78))
            };
            painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
        } else if hovered && interactive && !floating {
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.5_f32, with_alpha(fg, 55)),
                StrokeKind::Inside,
            );
        }

        match &tile.kind {
            TileKind::App { .. } | TileKind::Url { .. } => {
                let is_url = matches!(tile.kind, TileKind::Url { .. });
                self.paint_app_like(ctx, &painter, tile, rect, fg, is_url);
            }
            TileKind::Folder { children } => {
                self.paint_folder_tile(ctx, &painter, tile, children, rect, fg);
            }
            TileKind::Clock => {
                paint_clock_tile(&painter, tile, rect, fg);
            }
            TileKind::Todo => {
                self.paint_todo_tile(ui, tile, rect, fg, pal, floating, interactive);
            }
        }

        if interactive {
            if let Some(r) = &resp {
                let mut local: Vec<TileCtxAction> = Vec::new();
                #[allow(deprecated)]
                r.context_menu(|ui| {
                    build_tile_menu(ui, pal, tile, container, &mut local);
                });
                acts.extend(local);
            }
        }
        resp
    }

    fn paint_app_like(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        tile: &Tile,
        rect: Rect,
        fg: Color32,
        is_url: bool,
    ) {
        let (w, h) = tile.size.cells();
        let tiny = w == 1 && h == 1;
        let single_row = h == 1 && w > 1;

        // 图标位置与尺寸
        let (icon_size, icon_center, title_rect) = if tiny {
            (rect.width() * 0.46, rect.center(), None)
        } else if single_row {
            // 横向条：图标在左，标题在右
            let isz = (rect.height() * 0.54).clamp(18.0, 46.0);
            let ir = Rect::from_min_max(rect.min, pos2(rect.left() + rect.height(), rect.max.y));
            let tr = Rect::from_min_max(pos2(ir.max.x + 2.0, rect.top()), pos2(rect.max.x - 8.0, rect.max.y));
            (isz, ir.center(), Some(tr))
        } else {
            let isz = (rect.width().min(rect.height()) * 0.44).clamp(20.0, 128.0);
            let c = pos2(rect.center().x, rect.top() + rect.height() * 0.40);
            let tr = Rect::from_min_max(pos2(rect.left() + 8.0, rect.bottom() - 26.0), pos2(rect.right() - 8.0, rect.bottom() - 4.0));
            (isz, c, Some(tr))
        };

        let icon_rect = Rect::from_center_size(icon_center, vec2(icon_size, icon_size));
        let tex = tile.icon.as_deref().and_then(|b| self.icon_tex(ctx, b));
        if let Some(tex) = tex {
            painter.image(
                tex,
                icon_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else if is_url {
            paint_globe(painter, icon_rect, fg);
        } else {
            paint_letter(painter, icon_rect, &tile.title, fg);
        }

        if let Some(tr) = title_rect {
            let font_size = if single_row {
                (rect.height() * 0.22).clamp(10.5, 14.0)
            } else if h <= 2 && w <= 2 {
                12.0
            } else {
                (rect.width().min(rect.height()) * 0.105).clamp(12.0, 22.0)
            };
            let font = FontId::proportional(font_size);
            let txt = fit_text(painter, &tile.title, &font, tr.width().max(8.0));
            if single_row {
                painter.text(pos2(tr.left(), tr.center().y), Align2::LEFT_CENTER, txt, font, fg);
            } else {
                painter.text(pos2(tr.left(), tr.bottom() - 2.0), Align2::LEFT_BOTTOM, txt, font, fg);
            }
        }
    }

    fn paint_folder_tile(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        tile: &Tile,
        children: &[Tile],
        rect: Rect,
        fg: Color32,
    ) {
        let (w, h) = tile.size.cells();
        let tiny = w == 1 && h == 1;
        let single_row = h == 1 && w > 1;

        let title_rect = if tiny {
            None
        } else if single_row {
            Some(Rect::from_min_max(
                pos2(rect.left() + rect.height() + 2.0, rect.top()),
                pos2(rect.max.x - 14.0, rect.max.y),
            ))
        } else {
            // 右边界给右下角的数量徽标 + 缩放手柄留出空间，避免文字被手柄压住
            let right_pad = if children.is_empty() { 28.0 } else { 42.0 };
            Some(Rect::from_min_max(
                pos2(rect.left() + 9.0, rect.bottom() - 26.0),
                pos2(rect.right() - right_pad, rect.bottom() - 4.0),
            ))
        };

        let (area, gap) = folder_preview_area(w, h, rect);

        if children.is_empty() {
            let s = (area.width().min(area.height()) * 0.42).clamp(16.0, 72.0);
            paint_folder_glyph(painter, Rect::from_center_size(area.center(), vec2(s, s)), with_alpha(fg, 185));
        } else {
            // 自适应网格：尽量把所有子磁贴的缩略图都排进去（例如 5 个就排成 3+2 两行），
            // 只有数量多到缩略图会小到看不清时，才截断为能清晰容纳的前若干个（角落仍显示总数）
            let (show, cols_n, rows_total, mini) =
                folder_grid_layout(area.width(), area.height(), children.len(), gap);
            let total_h = rows_total as f32 * mini + (rows_total as f32 - 1.0) * gap;
            let mut y = area.center().y - total_h / 2.0;
            let mut idx = 0usize;
            for _ in 0..rows_total {
                let n_row = (show - idx).min(cols_n);
                if n_row == 0 {
                    break;
                }
                let row_w = n_row as f32 * mini + (n_row as f32 - 1.0) * gap;
                let mut x = area.center().x - row_w / 2.0;
                for _ in 0..n_row {
                    let c = &children[idx];
                    idx += 1;
                    let cr = Rect::from_min_size(pos2(x, y), vec2(mini, mini));
                    x += mini + gap;
                    // 不再绘制白色底板，缩略图直接以原始图标完整显示
                    let tex = c.icon.as_deref().and_then(|b| self.icon_tex(ctx, b));
                    if let Some(tex) = tex {
                        painter.image(
                            tex,
                            cr.shrink(mini * 0.04),
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else if c.is_folder() {
                        paint_folder_glyph(painter, cr.shrink(mini * 0.16), with_alpha(fg, 210));
                    } else {
                        paint_letter(painter, cr.shrink(mini * 0.08), &c.title, with_alpha(fg, 230));
                    }
                }
                y += mini + gap;
            }
        }

        if let Some(tr) = title_rect {
            let font_size = if single_row {
                (rect.height() * 0.22).clamp(10.5, 14.0)
            } else if h <= 2 && w <= 2 {
                12.0
            } else {
                (rect.width().min(rect.height()) * 0.105).clamp(12.0, 22.0)
            };
            let font = FontId::proportional(font_size);
            let txt = fit_text(painter, &tile.title, &font, tr.width().max(8.0));
            if single_row {
                painter.text(pos2(tr.left(), tr.center().y), Align2::LEFT_CENTER, txt, font, fg);
            } else {
                painter.text(pos2(tr.left(), tr.bottom() - 2.0), Align2::LEFT_BOTTOM, txt, font, fg);
            }
            if !children.is_empty() && !single_row {
                painter.text(
                    pos2(rect.right() - 21.0, rect.bottom() - 6.0),
                    Align2::RIGHT_BOTTOM,
                    format!("{}", children.len()),
                    FontId::proportional(10.5),
                    with_alpha(fg, 190),
                );
            }
        }
    }

    fn paint_todo_tile(
        &mut self,
        ui: &Ui,
        tile: &Tile,
        rect: Rect,
        fg: Color32,
        pal: &Palette,
        floating: bool,
        interactive: bool,
    ) {
        let p = ui.painter().clone();
        let (w, h) = tile.size.cells();
        let narrow = rect.width() < 84.0;
        if w == 1 && h == 1 {
            let pending = self.data.todos.iter().filter(|t| !t.done).count();
            p.text(rect.center(), Align2::CENTER_CENTER, format!("{pending}"), FontId::proportional(22.0), fg);
            p.text(
                pos2(rect.center().x, rect.bottom() - 7.0),
                Align2::CENTER_BOTTOM,
                "待办",
                FontId::proportional(10.0),
                with_alpha(fg, 210),
            );
            return;
        }
        let pad_x = if narrow { 5.0 } else { 9.0 };
        p.text(
            pos2(rect.left() + pad_x, rect.top() + 7.0),
            Align2::LEFT_TOP,
            if narrow { "待办" } else { "待办事项" },
            FontId::proportional(if narrow { 10.0 } else { 11.5 }),
            with_alpha(fg, 225),
        );
        let list_top = rect.top() + 27.0;
        let row_h = 19.0;
        let footer_h = 20.0;
        let max_rows = (((rect.bottom() - 8.0 - footer_h) - list_top) / row_h).floor().max(0.0) as usize;
        let todos: Vec<TodoItem> = self.data.todos.clone();
        let mut shown = 0usize;
        let mut y = list_top;
        for item in todos.iter() {
            if shown >= max_rows {
                break;
            }
            let row_rect = Rect::from_min_max(pos2(rect.left() + 7.0, y), pos2(rect.right() - 6.0, y + row_h - 2.0));
            let chk_center = pos2(row_rect.left() + 8.0, row_rect.center().y);
            let chk_hit = Rect::from_center_size(chk_center, vec2(22.0, 20.0));
            let chk_resp = if interactive {
                Some(ui.interact(
                    chk_hit,
                    Id::new(("tb_todochk", tile.id.as_str(), item.id.as_str())),
                    Sense::click(),
                ))
            } else {
                None
            };
            let checked = item.done;
            paint_checkbox(&p, chk_center, 5.5, checked, pal.accent, if palette_is_dark(pal) { Color32::WHITE } else { Color32::WHITE });
            let font = FontId::proportional(if narrow { 10.5 } else { 11.5 });
            let tx = chk_center.x + if narrow { 10.0 } else { 12.0 };
            let max_w = row_rect.right() - tx;
            let text = fit_text(&p, &item.text, &font, max_w);
            p.text(
                pos2(tx, row_rect.center().y),
                Align2::LEFT_CENTER,
                &text,
                font.clone(),
                if checked { with_alpha(fg, 135) } else { fg },
            );
            if checked {
                let w = text_width(&p, &text, &font);
                p.line_segment(
                    [pos2(tx, row_rect.center().y), pos2(tx + w, row_rect.center().y)],
                    Stroke::new(1.0_f32, with_alpha(fg, 150)),
                );
            }
            if let Some(r) = chk_resp {
                if r.clicked() {
                    self.toggle_todo(&item.id);
                }
            }
            shown += 1;
            y += row_h;
        }
        if todos.is_empty() && max_rows > 0 {
            p.text(
                pos2(rect.left() + pad_x + 1.0, list_top + 5.0),
                Align2::LEFT_TOP,
                "暂无待办",
                FontId::proportional(11.0),
                with_alpha(fg, 150),
            );
        }
        let add_rect = Rect::from_min_max(
            pos2(rect.left() + 6.0, rect.bottom() - 7.0 - footer_h),
            pos2(rect.right() - 6.0, rect.bottom() - 6.0),
        );
        let add_resp = if interactive {
            Some(ui.interact(add_rect, Id::new(("tb_todoadd", tile.id.as_str())), Sense::click()))
        } else {
            None
        };
        let hovered = add_resp.as_ref().map(|r| r.hovered()).unwrap_or(false);
        if hovered {
            p.rect_filled(add_rect, CornerRadius::same(5), with_alpha(fg, 34));
        }
        p.text(
            pos2(add_rect.left() + if narrow { 2.0 } else { 4.0 }, add_rect.center().y),
            Align2::LEFT_CENTER,
            if narrow { "＋ 添加" } else { "＋ 添加待办" },
            FontId::proportional(if narrow { 10.0 } else { 11.0 }),
            with_alpha(fg, 215),
        );
        if let Some(r) = add_resp {
            if r.clicked() {
                self.todo_open = true;
                self.todo_focus = true;
            }
        }
        let _ = floating;
    }
}

fn palette_is_dark(pal: &Palette) -> bool {
    pal.dark
}

pub fn build_tile_menu(
    ui: &mut Ui,
    pal: &Palette,
    tile: &Tile,
    container: Option<&str>,
    acts: &mut Vec<TileCtxAction>,
) {
    let c = container.map(|s| s.to_string());
    if ui.button("打开").clicked() {
        acts.push(TileCtxAction::Open(c.clone(), tile.id.clone()));
        #[allow(deprecated)]
        ui.close_menu();
    }
    if let TileKind::App { .. } = &tile.kind {
        if ui.button("打开文件所在位置").clicked() {
            acts.push(TileCtxAction::OpenLocation(c.clone(), tile.id.clone()));
            #[allow(deprecated)]
            ui.close_menu();
        }
    }
    ui.separator();
    if container.is_none() {
        ui.menu_button("调整大小", |ui| {
            for sz in TileSize::ALL {
                let mark = if tile.size == sz { "● " } else { "○ " };
                let label = format!("{mark}{}  ({}×{})", sz.label(), sz.cells().0, sz.cells().1);
                if ui.button(label).clicked() {
                    acts.push(TileCtxAction::SetSize(tile.id.clone(), sz));
                    #[allow(deprecated)]
                    ui.close_menu();
                }
            }
            ui.separator();
            ui.label(
                RichText::new(format!("当前尺寸：{}", tile.size.size_text()))
                    .size(11.0)
                    .color(pal.dim),
            );
            ui.label(
                RichText::new("拖动磁贴右下角手柄可任意缩放")
                    .size(11.0)
                    .color(pal.dim),
            );
        });
    }
    if ui.button("重命名").clicked() {
        acts.push(TileCtxAction::Rename(c.clone(), tile.id.clone()));
        #[allow(deprecated)]
        ui.close_menu();
    }
    ui.menu_button("更改颜色", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for hex in COLOR_PALETTE {
                let rgb = hex_to_rgb(hex).unwrap_or([0, 0, 0]);
                let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::same(5), col);
                if tile.color.eq_ignore_ascii_case(hex) {
                    ui.painter().rect_stroke(r, CornerRadius::same(5), Stroke::new(2.0_f32, Color32::WHITE), StrokeKind::Inside);
                }
                if resp.clicked() {
                    acts.push(TileCtxAction::SetColor(c.clone(), tile.id.clone(), hex.to_string()));
                }
            }
        });
        if ui.button("恢复自动取色").clicked() {
            acts.push(TileCtxAction::SetColor(c.clone(), tile.id.clone(), String::new()));
            #[allow(deprecated)]
            ui.close_menu();
        }
        ui.label(RichText::new("点击色块立即生效").size(11.0).color(pal.dim));
    });
    if matches!(tile.kind, TileKind::App { .. } | TileKind::Url { .. }) {
        if ui.button("更换图标…").clicked() {
            acts.push(TileCtxAction::PickIcon(c.clone(), tile.id.clone()));
            #[allow(deprecated)]
            ui.close_menu();
        }
    }
    match &tile.kind {
        TileKind::Folder { .. } => {
            ui.separator();
            if ui.button("解散文件夹").clicked() {
                acts.push(TileCtxAction::DissolveFolder(tile.id.clone()));
                #[allow(deprecated)]
                ui.close_menu();
            }
        }
        TileKind::Todo => {
            ui.separator();
            if ui.button("管理待办事项").clicked() {
                acts.push(TileCtxAction::ManageTodo);
                #[allow(deprecated)]
                ui.close_menu();
            }
        }
        _ => {}
    }
    if let Some(fid) = container {
        ui.separator();
        if ui.button("移出到主面板").clicked() {
            acts.push(TileCtxAction::MoveOutToMain(fid.to_string(), tile.id.clone()));
            #[allow(deprecated)]
            ui.close_menu();
        }
    }
    ui.separator();
    if ui.button(RichText::new("取消固定").color(pal.danger)).clicked() {
        acts.push(TileCtxAction::Delete(c.clone(), tile.id.clone()));
        #[allow(deprecated)]
        ui.close_menu();
    }
}

/* ============================ 右下角缩放手柄 ============================ */

/// 判断点位是否落在磁贴右下角缩放手柄区域
pub fn in_resize_zone(rect: Rect, p: Pos2) -> bool {
    let s = 20.0_f32.min(rect.width() * 0.55).min(rect.height() * 0.55);
    let zone = Rect::from_min_max(pos2(rect.max.x - s, rect.max.y - s), rect.max);
    zone.contains(p)
}

/// 绘制右下角的三条斜线手柄
pub fn paint_resize_grip(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = pos2(rect.max.x - 5.0, rect.max.y - 5.0);
    for i in 0..3 {
        let off = 4.0 + i as f32 * 3.6;
        painter.line_segment(
            [pos2(c.x - off, c.y), pos2(c.x, c.y - off)],
            Stroke::new(1.3_f32, color),
        );
    }
}

/* ============================ 无图标时的默认图形 ============================ */

pub fn paint_letter(painter: &egui::Painter, icon_rect: Rect, title: &str, fg: Color32) {
    let r = icon_rect.width().min(icon_rect.height()) * 0.46;
    painter.circle_filled(icon_rect.center(), r, with_alpha(fg, 34));
    let ch: String = title
        .chars()
        .find(|c| !c.is_whitespace())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".into());
    painter.text(
        icon_rect.center(),
        Align2::CENTER_CENTER,
        ch,
        FontId::proportional(r * 1.05),
        with_alpha(fg, 235),
    );
}

pub fn paint_globe(painter: &egui::Painter, icon_rect: Rect, fg: Color32) {
    let c = icon_rect.center();
    let r = icon_rect.width().min(icon_rect.height()) * 0.42;
    let stroke = Stroke::new(1.8_f32, with_alpha(fg, 225));
    painter.circle_stroke(c, r, stroke);
    painter.line_segment([pos2(c.x - r, c.y), pos2(c.x + r, c.y)], Stroke::new(1.5_f32, with_alpha(fg, 200)));
    painter.line_segment([pos2(c.x, c.y - r), pos2(c.x, c.y + r)], Stroke::new(1.5_f32, with_alpha(fg, 200)));
    // 两条纬线
    for k in [-0.5f32, 0.5] {
        let y = c.y + k * r;
        let half = (r * r - (k * r) * (k * r)).max(0.0).sqrt();
        painter.line_segment([pos2(c.x - half, y), pos2(c.x + half, y)], Stroke::new(1.2_f32, with_alpha(fg, 170)));
    }
    // 经线椭圆感：用两条弧的弦近似（斜线）
    painter.line_segment([pos2(c.x - r * 0.45, c.y - r * 0.89), pos2(c.x - r * 0.45, c.y + r * 0.89)], Stroke::new(1.2_f32, with_alpha(fg, 140)));
    painter.line_segment([pos2(c.x + r * 0.45, c.y - r * 0.89), pos2(c.x + r * 0.45, c.y + r * 0.89)], Stroke::new(1.2_f32, with_alpha(fg, 140)));
}

pub fn paint_folder_glyph(painter: &egui::Painter, rect: Rect, fg: Color32) {
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();
    // 主体
    let body = Rect::from_min_max(pos2(c.x - w * 0.5, c.y - h * 0.28), pos2(c.x + w * 0.5, c.y + h * 0.42));
    painter.rect_filled(body, CornerRadius::same(4), with_alpha(fg, 220));
    // 标签页
    let tab = Rect::from_min_max(pos2(c.x - w * 0.5, c.y - h * 0.44), pos2(c.x - w * 0.08, c.y - h * 0.24));
    painter.rect_filled(tab, CornerRadius::same(3), with_alpha(fg, 220));
}

pub fn paint_clock_tile(painter: &egui::Painter, _tile: &Tile, rect: Rect, fg: Color32) {
    let now = chrono::Local::now();
    use chrono::{Datelike, Timelike};
    let wd = match now.weekday().num_days_from_monday() {
        0 => "周一",
        1 => "周二",
        2 => "周三",
        3 => "周四",
        4 => "周五",
        5 => "周六",
        _ => "周日",
    };
    let time = format!("{:02}:{:02}", now.hour(), now.minute());
    let date = format!("{}月{}日 {}", now.month(), now.day(), wd);
    let c = rect.center();
    let pw = rect.width();
    let ph = rect.height();
    let show_date = pw >= 86.0 && ph >= 96.0;
    if show_date {
        let time_size = (pw.min(ph) * 0.30).clamp(18.0, 84.0);
        let date_size = (time_size * 0.32).clamp(10.0, 18.0);
        painter.text(
            pos2(c.x, c.y - time_size * 0.28),
            Align2::CENTER_CENTER,
            &time,
            FontId::proportional(time_size),
            fg,
        );
        painter.text(
            pos2(c.x, c.y + time_size * 0.72),
            Align2::CENTER_CENTER,
            &date,
            FontId::proportional(date_size),
            with_alpha(fg, 215),
        );
    } else {
        let time_size = (pw.min(ph) * 0.36).clamp(13.0, 44.0);
        painter.text(c, Align2::CENTER_CENTER, &time, FontId::proportional(time_size), fg);
    }
}

/// 拖到另一磁贴上时目标磁贴的呼吸高亮：外扩脉冲环 + 向内吸收环 + 强调色罩层 + 文件夹小徽章
fn paint_merge_target(p: &egui::Painter, rect: Rect, pal: &Palette, t: f32) {
    let pulse = 0.5 + 0.5 * (t * 7.0).sin();
    // 向外扩散的脉冲环
    let r_out = rect.expand(2.0 + 4.0 * pulse);
    p.rect_stroke(
        r_out,
        CornerRadius::same(11),
        Stroke::new(
            2.2 + 1.6 * pulse,
            with_alpha(pal.accent, (165.0 + 75.0 * pulse).clamp(0.0, 255.0) as u8),
        ),
        StrokeKind::Outside,
    );
    // 向内收缩的「吸收」环
    let r_in = rect.expand(1.0 + 12.0 * (1.0 - pulse));
    p.rect_stroke(
        r_in,
        CornerRadius::same(8),
        Stroke::new(2.0_f32, with_alpha(pal.accent, (200.0 * pulse).clamp(0.0, 255.0) as u8)),
        StrokeKind::Inside,
    );
    // 淡淡的强调色罩层
    p.rect_filled(rect, CornerRadius::same(8), with_alpha(pal.accent, (16.0 + 26.0 * pulse) as u8));
    // 顶部弹出的文件夹小徽章（提示将变成文件夹）
    let bc = pos2(rect.center().x, rect.top() - 2.0 - 4.0 * pulse);
    let br = 9.0 + 1.6 * pulse;
    p.circle_filled(bc, br + 1.5, with_alpha(Color32::BLACK, 60));
    p.circle_filled(bc, br, with_alpha(pal.accent, 245));
    paint_folder_glyph(p, Rect::from_center_size(bc, vec2(br * 1.15, br * 1.15)), pal.accent_text);
}

/// 文件夹磁贴中缩略图预览区域与间距（与 paint_folder_tile 的排版一致）
pub fn folder_preview_area(w_cells: u32, h_cells: u32, rect: Rect) -> (Rect, f32) {
    let tiny = w_cells == 1 && h_cells == 1;
    let single_row = h_cells == 1 && w_cells > 1;
    let area = if tiny {
        rect
    } else if single_row {
        Rect::from_min_max(rect.min, pos2(rect.left() + rect.height(), rect.max.y))
    } else {
        Rect::from_min_max(rect.min, pos2(rect.max.x, rect.bottom() - 22.0))
    };
    let gap = if area.width().min(area.height()) < 96.0 { 3.0 } else { 4.0 };
    (area, gap)
}

/// 文件夹缩略图的自适应网格布局：返回 (显示数量 show, 列数, 行数, 单元格边长)。
/// 尽量把子项都排进去（例如 5 个排成 3+2），只有单元格会小于 16pt 看不清时才截断显示数量。
/// 文件夹浮层用同一函数保证打开后的列数与缩略图一致。
pub fn folder_grid_layout(area_w: f32, area_h: f32, total: usize, gap: f32) -> (usize, usize, usize, f32) {
    const MIN_CELL: f32 = 16.0;
    if total == 0 {
        return (0, 1, 0, 0.0);
    }
    // 给定显示数量，选让单元格尽量大的行列布局（同样大小时优先行数少、偏横向）
    let layout_for = |k: usize| -> (usize, usize, f32) {
        let k = k.max(1);
        let mut best_cols = 1usize;
        let mut best_rows = k;
        let mut best_cell = f32::MIN;
        for cols in 1..=k {
            let rows = k.div_ceil(cols);
            let cw = (area_w - gap * (cols as f32 - 1.0)) / cols as f32;
            let ch = (area_h - gap * (rows as f32 - 1.0)) / rows as f32;
            let cell = cw.min(ch);
            let better = cell > best_cell + 0.01
                || ((cell - best_cell).abs() <= 0.01 && rows < best_rows);
            if better {
                best_cols = cols;
                best_rows = rows;
                best_cell = cell;
            }
        }
        (best_cols, best_rows, best_cell)
    };
    let mut show = total;
    let (mut cols, mut rows, mut cell) = layout_for(show);
    while show > 1 && cell < MIN_CELL {
        show -= 1;
        let (c, r, m) = layout_for(show);
        cols = c;
        rows = r;
        cell = m;
    }
    (show, cols, rows, cell)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TileSize;

    #[test]
    fn folder_grid_prefers_balanced_rows() {
        // 5 个缩略图在方形区域里排成 3+2（优先单元格最大且偏横向）
        let (show, cols, rows, cell) = folder_grid_layout(120.0, 120.0, 5, 4.0);
        assert_eq!((show, cols, rows), (5, 3, 2));
        assert!(cell > 30.0);
        // 12 个在 2x2 磁贴的缩略图区域（120x98）里应为 4 列 3 行
        let (show, cols, rows, _) = folder_grid_layout(120.0, 98.0, 12, 4.0);
        assert_eq!((show, cols, rows), (12, 4, 3));
        // 数量极多时才截断，但列数保持稳定
        let (show, cols, rows, cell) = folder_grid_layout(120.0, 98.0, 200, 4.0);
        assert!(show < 200 && cols >= 1 && rows >= 1);
        assert!(cell >= 16.0);
    }

    #[test]
    fn preview_area_matches_tile_shape() {
        let r = Rect::from_min_size(pos2(18.0, 52.0), vec2(120.0, 120.0));
        let (area, gap) = folder_preview_area(TileSize::MEDIUM.cells().0, TileSize::MEDIUM.cells().1, r);
        assert_eq!(area.height(), r.height() - 22.0);
        assert_eq!(gap, 4.0);
        let wide = Rect::from_min_size(pos2(0.0, 0.0), vec2(240.0, 56.0));
        let (area, _) = folder_preview_area(4, 1, wide);
        assert_eq!(area.width(), 56.0);
    }
}
