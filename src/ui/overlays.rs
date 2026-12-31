//! 覆盖层：文件夹浮层、待办管理、重命名/网址/导入对话框、提示条

use crate::app::*;
use crate::model::*;
use crate::platform;
use crate::ui::grid::{build_tile_menu, folder_grid_layout, folder_preview_area, paint_folder_glyph, paint_letter, TileCtxAction};
use crate::ui::widgets::*;
use crate::ui::Palette;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Rect, RichText, Sense, Stroke, StrokeKind,
    TextureId,
};

fn dialog_frame(pal: &Palette) -> egui::Frame {
    egui::Frame::default()
        .fill(pal.card)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(16))
        .stroke(Stroke::new(1.0_f32, pal.border))
}

/// 对话框内容自适应：限制在当前窗口可用高度内，内容过高时内部滚动，保证按钮始终可达
fn fit_dialog_body(ui: &mut egui::Ui, body_w: f32, body_h: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.set_width(body_w);
    egui::ScrollArea::vertical()
        .max_height(body_h.max(80.0))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(body_w);
            add(ui);
        });
}

pub fn draw(app: &mut TileApp, ctx: &egui::Context, pal: &Palette) {
    let modal = app.open_folder.is_some()
        || app.todo_open
        || app.rename_dialog.is_some()
        || app.url_dialog.is_some()
        || app.pending_import.is_some()
        || app.uwp_picker.is_some();

    let mut dim_clicked = false;
    if modal {
        let size = ctx.screen_rect().size();
        // 遮罩放在 Background 层（高于主面板、永远低于所有 Middle 浮层/对话框）：
        // 若与浮层同处 Middle，点过一次遮罩关闭浮层后 egui 会把遮罩永久排到浮层之上，
        // 导致再次打开文件夹时子磁贴全部点不动（被遮罩拦截）。
        egui::Area::new(Id::new("tb_dim"))
            .order(egui::Order::Background)
            .fixed_pos(pos2(0.0, 0.0))
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(size, Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::same(14), Color32::from_black_alpha(115));
                if resp.clicked() {
                    dim_clicked = true;
                }
            });
    }
    // 点击灰色遮罩空白处：关闭文件夹 / 待办浮层，避免「灰屏无法操作」
    if dim_clicked {
        if app.open_folder.is_some() {
            app.open_folder = None;
            app.folder_back.clear();
            app.folder_page = 0;
            app.folder_swipe = None;
            app.drag = None;
        } else if app.uwp_picker.is_some() {
            app.uwp_picker = None;
            app.uwp_rx = None;
        } else if app.todo_open {
            app.todo_open = false;
            app.todo_drag = None;
        }
    }

    if let Some(fid) = app.open_folder.clone() {
        draw_folder(app, ctx, pal, fid);
    }
    if app.todo_open {
        draw_todo(app, ctx, pal);
    }
    if app.rename_dialog.is_some() {
        draw_rename(app, ctx, pal);
    }
    if app.url_dialog.is_some() {
        draw_url_dialog(app, ctx, pal);
    }
    if app.pending_import.is_some() {
        draw_import_dialog(app, ctx, pal);
    }
    if app.uwp_picker.is_some() {
        draw_uwp_dialog(app, ctx, pal);
    }
    draw_toast(app, ctx, pal);
}

/* ============================ 文件夹浮层 ============================ */

enum FolderAct {
    Close,
    AddFiles,
    AddSubfolder,
    Rename,
    RefreshIcons,
    Dissolve,
    OpenChild(String),
}

const MINI: f32 = 84.0;
const MGAP: f32 = 8.0;

fn draw_folder(app: &mut TileApp, ctx: &egui::Context, pal: &Palette, fid: String) {
    let Some(folder) = app.data.find_any(&fid).cloned() else {
        app.open_folder = None;
        app.folder_back.clear();
        app.folder_page = 0;
        app.folder_swipe = None;
        return;
    };
    let children: Vec<Tile> = match &folder.kind {
        TileKind::Folder { children } => children.clone(),
        _ => {
            app.open_folder = None;
            app.folder_page = 0;
            app.folder_swipe = None;
            return;
        }
    };
    let content = ctx.screen_rect();
    let win_w = (content.width() - 24.0).max(260.0);
    // 可用高度：超过时按页展示（保持列数一致），不再用纵向滚动条
    let list_max_h = (content.height() - 100.0).max(60.0);
    let inner_w = win_w - 32.0;

    // 列数与主面板该文件夹磁贴的缩略图预览保持一致（同一套排版函数）；
    // 嵌套子文件夹没有主面板缩略图，按浮层宽度自适应列数（跨页保持同一列数）。
    let preview_cols: Option<usize> = if children.is_empty() {
        None
    } else {
        app.data.tiles.iter().find(|t| t.id == fid).map(|top| {
            let geo = app.geo();
            let rect = TileApp::tile_rect(&geo, top.col, top.row, top.size);
            let (tw, th) = top.size.cells();
            let (area, gap) = folder_preview_area(tw, th, rect);
            folder_grid_layout(area.width(), area.height(), children.len(), gap).1
        })
    };
    let cols_f = preview_cols
        .unwrap_or_else(|| (((inner_w + MGAP) / (MINI + MGAP)).floor() as usize).max(1))
        .max(1);
    // 可选优化：开启「打开文件夹时放大磁贴铺满弹窗」后，按弹窗空间放大子磁贴（列数仍与缩略图一致）；
    // 一页能放下就同时铺满高度，放不下则保持放大尺寸按可用高度分页。
    const ENLARGE_MAX_CELL: f32 = 240.0;
    let enlarge = app.data.settings.folder_enlarge_tiles;
    let (mini, gap_m, rows_per_page) = if enlarge && !children.is_empty() {
        let gap = MGAP;
        let width_cell = ((inner_w - gap * (cols_f as f32 - 1.0)) / cols_f as f32)
            .floor()
            .clamp(48.0, ENLARGE_MAX_CELL);
        let total_rows_all = children.len().div_ceil(cols_f).max(1);
        let avail_one = (content.height() - 140.0).max(96.0);
        let cell_all = ((avail_one - gap * (total_rows_all as f32 - 1.0)) / total_rows_all as f32)
            .floor();
        if total_rows_all == 1 || cell_all >= 72.0 {
            let mini = width_cell.min(cell_all.max(48.0)).clamp(48.0, ENLARGE_MAX_CELL);
            (mini, gap, total_rows_all)
        } else {
            let avail_multi = (content.height() - 176.0).max(96.0);
            let rows = (((avail_multi + gap) / (width_cell + gap)).floor() as usize).max(1);
            (width_cell, gap, rows)
        }
    } else {
        let rows = (((list_max_h + MGAP) / (MINI + MGAP)).floor() as usize).max(1);
        (MINI, MGAP, rows)
    };
    let per_page = (cols_f * rows_per_page).max(1);
    let pages = children.len().div_ceil(per_page).max(1);
    if app.folder_page >= pages {
        app.folder_page = pages - 1;
    }
    let page = app.folder_page;
    let page_start = page * per_page;
    let page_end = (page_start + per_page).min(children.len());
    let page_len = page_end.saturating_sub(page_start);
    let total_rows = children.len().div_ceil(cols_f).max(1);
    let rows_show = total_rows.min(rows_per_page);
    let grid_h = rows_show as f32 * (mini + gap_m) - gap_m;
    let rad = mini_radius(mini);

    let mut acts: Vec<FolderAct> = Vec::new();
    let mut ctx_acts: Vec<TileCtxAction> = Vec::new();
    let mut grid_geom: Option<Rect> = None;
    let mut child_tip: Option<(String, String, Rect)> = None;
    let mut goto_page: Option<usize> = None;
    let win = egui::Window::new("tb_folder_win")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(win_w)
        .max_width(win_w)
        .frame(dialog_frame(pal))
        .show(ctx, |ui| {
            ui.set_width(inner_w);
            ui.horizontal(|ui| {
                if pill_button(ui, pal, "← 返回", false, false).clicked() {
                    acts.push(FolderAct::Close);
                }
                let title_font = FontId::proportional(15.0);
                let max_t = (inner_w - 430.0).max(60.0);
                ui.label(
                    RichText::new(fit_text(ui.painter(), &folder.title, &title_font, max_t))
                        .size(15.0)
                        .strong(),
                );
                ui.label(RichText::new(format!("{} 项", children.len())).size(11.5).color(pal.dim));
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 30.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill_button(ui, pal, "＋ 添加", true, false).clicked() {
                        acts.push(FolderAct::AddFiles);
                    }
                    if pill_button(ui, pal, "＋ 子文件夹", false, false).clicked() {
                        acts.push(FolderAct::AddSubfolder);
                    }
                    if pill_button(ui, pal, "重命名", false, false).clicked() {
                        acts.push(FolderAct::Rename);
                    }
                    if pill_button(ui, pal, "刷新缩略图", false, false)
                        .on_hover_text("重新提取此文件夹（含子文件夹）里所有磁贴的高清图标，更新文件夹缩略图预览")
                        .clicked()
                    {
                        acts.push(FolderAct::RefreshIcons);
                    }
                });
            });
            ui.add_space(2.0);
            let hint = if pages > 1 {
                "列数与文件夹缩略图一致 · 滚轮或在网格空白处拖动翻页 · 拖动可排序，拖到文件夹上可嵌套，拖出窗口移回主面板 · 右键更多操作"
            } else {
                "列数与文件夹缩略图一致 · 点击打开（文件夹可继续进入下一层）· 拖动可排序，拖到文件夹上可嵌套，拖出窗口移回主面板 · 右键更多操作"
            };
            ui.label(RichText::new(hint).size(11.0).color(pal.dim));
            ui.add_space(4.0);

            let avail_w = inner_w;
            let (grid_rect, _) =
                ui.allocate_exact_size(vec2(avail_w, grid_h.max(84.0)), Sense::hover());
            grid_geom = Some(grid_rect);

            // 背景右键（先注册，子磁贴在上层）
            let bg_r = ui.interact(
                Rect::from_min_size(grid_rect.min, vec2(avail_w, grid_h.max(84.0))),
                Id::new("tb_folder_bg"),
                Sense::click(),
            );
            #[allow(deprecated)]
            bg_r.context_menu(|ui| {
                if ui.button("添加程序 / 文件到此文件夹…").clicked() {
                    acts.push(FolderAct::AddFiles);
                    ui.close_menu();
                }
                if ui.button("新建子文件夹").clicked() {
                    acts.push(FolderAct::AddSubfolder);
                    ui.close_menu();
                }
                if ui.button("重命名文件夹").clicked() {
                    acts.push(FolderAct::Rename);
                    ui.close_menu();
                }
                if ui.button("刷新缩略图").clicked() {
                    acts.push(FolderAct::RefreshIcons);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("解散文件夹").clicked() {
                    acts.push(FolderAct::Dissolve);
                    ui.close_menu();
                }
            });

            if children.is_empty() {
                ui.painter().text(
                    grid_rect.center(),
                    Align2::CENTER_CENTER,
                    "文件夹为空\n点击右上角「＋ 添加」或「＋ 子文件夹」，也可以把其他磁贴拖进来",
                    FontId::proportional(12.0),
                    pal.dim,
                );
            }

            let dragging_id = app
                .drag
                .as_ref()
                .filter(|d| matches!(&d.source, DragSource::Folder(f) if *f == fid))
                .map(|d| d.id.clone());

            for li in 0..page_len {
                let child = &children[page_start + li];
                let crect = child_cell_rect(grid_rect, cols_f, li, page_len, mini, gap_m);
                let resp = ui.interact(crect, Id::new(("tb_child", child.id.as_str())), Sense::click_and_drag());
                if resp.hovered()
                    && dragging_id.as_deref() != Some(child.id.as_str())
                    && app.drag.is_none()
                    && !child.title.trim().is_empty()
                {
                    child_tip = Some((child.id.clone(), child.title.clone(), crect));
                }
                if dragging_id.as_deref() == Some(child.id.as_str()) {
                    // 被拖拽中的子磁贴，不在此处绘制（由浮动层绘制）
                } else {
                    let tex = child.icon.as_deref().and_then(|b| app.icon_tex(ctx, b));
                    let bg0 = tile_bg(child);
                    let bg = if resp.hovered() { mixc(bg0, Color32::WHITE, 0.12) } else { bg0 };
                    paint_mini(ui.painter(), pal, child, crect, tex, bg, rad);
                    if resp.hovered() {
                        ui.painter().rect_stroke(crect, CornerRadius::same(rad), Stroke::new(1.5_f32, with_alpha(Color32::WHITE, 70)), StrokeKind::Inside);
                    }
                    // 拖拽子磁贴悬停在文件夹子项上：高亮提示可嵌套放入
                    let drop_target = app
                        .drag
                        .as_ref()
                        .filter(|d| matches!(&d.source, DragSource::Folder(f) if *f == fid))
                        .and_then(|d| d.hover_folder.clone());
                    if drop_target.as_deref() == Some(child.id.as_str()) {
                        ui.painter().rect_stroke(
                            crect.expand(2.0),
                            CornerRadius::same(rad.saturating_add(2)),
                            Stroke::new(2.2_f32, pal.accent),
                            StrokeKind::Outside,
                        );
                    }
                    if resp.drag_started() {
                        let pointer = ctx
                            .input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()))
                            .unwrap_or(crect.center());
                        app.drag = Some(DragState {
                            source: DragSource::Folder(fid.clone()),
                            id: child.id.clone(),
                            grab: pointer - crect.min,
                            tile_rect: crect,
                            target: None,
                            hover_folder: None,
                            hover_merge: None,
                            hover_outside_folder: false,
                        });
                    } else if resp.clicked() {
                        acts.push(FolderAct::OpenChild(child.id.clone()));
                    }
                    #[allow(deprecated)]
                    resp.context_menu(|ui| {
                        build_tile_menu(ui, pal, child, Some(&fid), &mut ctx_acts);
                    });
                }
            }

            // 分页导航（按钮；鼠标滚轮与空白处拖动见窗口外处理）
            if pages > 1 {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if pill_button(ui, pal, "‹ 上一页", false, false).clicked() && page > 0 {
                        goto_page = Some(page - 1);
                    }
                    ui.label(
                        RichText::new(format!("第 {} / {} 页", page + 1, pages))
                            .size(11.5)
                            .color(pal.dim),
                    );
                    if pill_button(ui, pal, "下一页 ›", false, false).clicked() && page + 1 < pages {
                        goto_page = Some(page + 1);
                    }
                    ui.label(
                        RichText::new("滚轮或在网格空白处左右 / 上下拖动即可翻页")
                            .size(11.0)
                            .color(pal.dim),
                    );
                });
            }
        });

    let win_rect = win.map(|w| w.response.rect).unwrap_or(Rect::NOTHING);

    // 浮层打开时从资源管理器 / 桌面拖入文件：落在子文件夹上 → 放进子文件夹，否则放进当前文件夹
    let dropped_files: Vec<std::path::PathBuf> = ctx.input(|i| {
        i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect()
    });
    if !dropped_files.is_empty() {
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let mut target_id = fid.clone();
        let mut target_name = folder.title.clone();
        if let (Some(pt), Some(grid_rect)) = (pointer, grid_geom) {
            if grid_rect.contains(pt) {
                for li in 0..page_len {
                    let c = &children[page_start + li];
                    if !c.is_folder() {
                        continue;
                    }
                    let cr = child_cell_rect(grid_rect, cols_f, li, page_len, mini, gap_m);
                    if cr.contains(pt) {
                        target_id = c.id.clone();
                        target_name = c.title.clone();
                        break;
                    }
                }
            }
        }
        app.push_undo("拖入添加到文件夹");
        let added = app.add_paths_to_folder(&target_id, &dropped_files);
        if added > 0 {
            let now = platform::now_secs();
            app.file_drag_active = false;
            app.blur_hide_at = Some(now + 1.0);
            app.refocus_until = now + 1.0;
            app.refocus_next = 0.0;
            app.save_now();
            app.toast(&format!(
                "已添加 {added} 个磁贴到文件夹「{target_name}」（Ctrl+Z 可撤销）"
            ));
            platform::refocus_main_window();
            ctx.request_repaint();
        }
    }

    // 鼠标悬浮子磁贴：短暂停留后显示完整名称
    let child_tip_key = "tb_child_name_hover";
    if let Some((id, title, rect)) = child_tip {
        if win_rect.is_positive() && hover_tip_ready(ctx, child_tip_key, &id, 0.22) {
            paint_name_tooltip(ctx, &title, rect, win_rect.expand(4.0));
        }
    } else {
        hover_tip_clear(ctx, child_tip_key);
    }

    /* ---- 翻页：按钮 / 鼠标滚轮 / 网格空白处拖动 ---- */
    let mut want_page: Option<usize> = goto_page;
    if pages > 1 && app.drag.is_none() {
        let pointer_in_win = ctx
            .input(|i| i.pointer.hover_pos())
            .map(|p| win_rect.contains(p))
            .unwrap_or(false);
        if pointer_in_win {
            let wheel = ctx.input(|i| i.raw_scroll_delta.y);
            if wheel < -0.5 && page + 1 < pages {
                want_page = Some(page + 1);
            } else if wheel > 0.5 && page > 0 {
                want_page = Some(page - 1);
            }
        }
        let primary_down = ctx.input(|i| i.pointer.primary_down());
        let pressed = ctx.input(|i| i.pointer.primary_pressed());
        let ptr = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
        if primary_down {
            if let (Some(pt), Some(grid_rect)) = (ptr, grid_geom) {
                if pressed {
                    // 只有按在网格空白处（不在任何子磁贴矩形上）才开始拖动翻页，避免和磁贴拖拽冲突
                    let on_child = (0..page_len)
                        .any(|li| child_cell_rect(grid_rect, cols_f, li, page_len, mini, gap_m).contains(pt));
                    app.folder_swipe = if !on_child && grid_rect.contains(pt) { Some(pt) } else { None };
                }
                if let Some(start) = app.folder_swipe {
                    let dx = pt.x - start.x;
                    let dy = pt.y - start.y;
                    if dx.abs() > 48.0 || dy.abs() > 48.0 {
                        let forward = if dx.abs() >= dy.abs() { dx < 0.0 } else { dy < 0.0 };
                        if forward && page + 1 < pages {
                            want_page = Some(page + 1);
                        } else if !forward && page > 0 {
                            want_page = Some(page - 1);
                        }
                        // 重置起点，支持一次按住连续翻多页
                        app.folder_swipe = Some(pt);
                    }
                }
            }
        } else {
            app.folder_swipe = None;
        }
    } else {
        app.folder_swipe = None;
    }
    if let Some(pg) = want_page {
        if pg != page && pg < pages {
            app.folder_page = pg;
            ctx.request_repaint();
        }
    }

    /* ---- 子磁贴拖入拖出 ---- */
    let mut floating: Option<(Tile, Rect, bool)> = None;
    if let Some(d) = app.drag.clone() {
        if matches!(&d.source, DragSource::Folder(f) if *f == fid) {
            let pointer = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
            let down = ctx.input(|i| i.pointer.primary_down());
            if let Some(p) = pointer {
                let inside_win = win_rect.contains(p);
                let mut d2 = d.clone();
                d2.tile_rect = Rect::from_min_size(p - d2.grab, d2.tile_rect.size());
                d2.hover_outside_folder = !inside_win;
                d2.hover_folder = None;
                let dragged_ok = app
                    .data
                    .find_any(&d2.id)
                    .map(|t| t.can_be_in_folder())
                    .unwrap_or(false);
                if down {
                    if inside_win {
                        if let Some(grid_rect) = grid_geom {
                            if let Some(ch) = app.data.find_any(&fid).and_then(|t| t.children()).cloned() {
                                let n = ch.len();
                                let p_start = page_start.min(n);
                                let p_end = page_end.min(n);
                                let len = p_end.saturating_sub(p_start);
                                // 悬停在当前页某个子文件夹上 → 准备嵌套放入（不能放进自己或自己的子孙）
                                let mut hover_into: Option<String> = None;
                                if dragged_ok {
                                    for li in 0..len {
                                        let c = &ch[p_start + li];
                                        if c.id == d2.id || !c.is_folder() {
                                            continue;
                                        }
                                        let cr = child_cell_rect(grid_rect, cols_f, li, len, mini, gap_m);
                                        if cr.contains(p) && !app.data.is_inside(&c.id, &d2.id) {
                                            hover_into = Some(c.id.clone());
                                            break;
                                        }
                                    }
                                }
                                d2.hover_folder = hover_into;
                                if d2.hover_folder.is_none() && n > 0 && grid_rect.contains(p) && len > 0 {
                                    // 当前页内拖动排序：吸附到最近的槽位（列数与缩略图一致）
                                    let mut best: Option<(usize, f32)> = None;
                                    for li in 0..len {
                                        let cr = child_cell_rect(grid_rect, cols_f, li, len, mini, gap_m);
                                        let dd = (cr.center() - p).length_sq();
                                        if best.map(|(_, bd)| dd < bd).unwrap_or(true) {
                                            best = Some((li, dd));
                                        }
                                    }
                                    if let Some((li, _)) = best {
                                        let target = (p_start + li).min(n - 1);
                                        if let Some(cur) = ch.iter().position(|c| c.id == d2.id) {
                                            if cur != target && cur >= p_start && cur < p_end {
                                                app.reorder_folder_child(&fid, cur, target);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    app.drag = Some(d2.clone());
                    ctx.request_repaint();
                } else {
                    app.drag = None;
                    if !inside_win {
                        let geo = app.geo();
                        let at = if p.y > geo.grid_top {
                            Some(TileApp::cell_for_pos(&geo, p, 1))
                        } else {
                            None
                        };
                        app.move_child_to_main(ctx, &fid, &d2.id, at);
                    } else if let Some(target_fid) = d.hover_folder.clone() {
                        // 松手帧不再重新计算悬停，沿用上一帧记录的目标文件夹
                        app.move_tile_to_folder(ctx, &d2.id, &target_fid);
                    }
                }
                if let Some(child) = children.iter().find(|c| c.id == d.id) {
                    floating = Some((child.clone(), d2.tile_rect, d2.hover_outside_folder));
                }
            } else if !down {
                app.drag = None;
            }
        }
    }

    // 浮动绘制（Tooltip 层）
    if let Some((child, rect, outside)) = floating {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("tb_drag_child")));
        let tex = child.icon.as_deref().and_then(|b| app.icon_tex(ctx, b));
        let bg = mixc(tile_bg(&child), Color32::WHITE, 0.10);
        paint_mini(&painter, pal, &child, rect, tex, bg, mini_radius(rect.width()));
        let hover_into = app
            .drag
            .as_ref()
            .and_then(|d| d.hover_folder.as_ref())
            .and_then(|tid| app.data.find_any(tid))
            .map(|t| t.title.clone());
        let msg_owned = if outside {
            Some("松开：移回主面板".to_string())
        } else {
            hover_into.map(|n| format!("松开：移入文件夹「{n}」"))
        };
        if let Some(msg) = msg_owned {
            let font = FontId::proportional(12.0);
            let w = text_width(&painter, &msg, &font) + 20.0;
            let br = Rect::from_center_size(pos2(rect.center().x, rect.bottom() + 16.0), vec2(w, 24.0));
            painter.rect_filled(br, CornerRadius::same(12), with_alpha(pal.accent, 235));
            painter.text(br.center(), Align2::CENTER_CENTER, msg, font, pal.accent_text);
        }
    }

    for a in acts {
        match a {
            FolderAct::Close => {
                // 「← 返回」：有上级则回到上一级文件夹，否则关闭浮层
                app.drag = None;
                app.folder_page = 0;
                app.folder_swipe = None;
                if let Some(prev) = app.folder_back.pop() {
                    app.open_folder = Some(prev);
                } else {
                    app.open_folder = None;
                }
            }
            FolderAct::AddFiles => app.add_files_to_folder(ctx, &fid),
            FolderAct::AddSubfolder => {
                app.add_subfolder_tile(ctx, &fid);
            }
            FolderAct::Rename => {
                let parent = app.data.parent_of(&fid);
                app.rename_dialog = Some(RenameDialog {
                    container: parent,
                    tile_id: fid.clone(),
                    buffer: folder.title.clone(),
                    focus: true,
                });
            }
            FolderAct::RefreshIcons => {
                app.refresh_thumbnails(ctx, Some(&fid));
            }
            FolderAct::Dissolve => app.dissolve_folder(ctx, &fid),
            FolderAct::OpenChild(id) => app.launch_tile(ctx, Some(&fid), &id),
        }
    }
    if !ctx_acts.is_empty() {
        app.apply_tile_actions(ctx, ctx_acts);
    }
}

/// 浮层网格中当前页第 idx 个子磁贴的矩形：列数与文件夹缩略图一致，每行在可用宽度内居中（同缩略图排版）
fn child_cell_rect(
    grid_rect: Rect,
    cols: usize,
    idx: usize,
    count_on_page: usize,
    mini: f32,
    gap: f32,
) -> Rect {
    let cols = cols.max(1);
    let col = idx % cols;
    let row = idx / cols;
    let row_first = row * cols;
    let n_row = count_on_page.saturating_sub(row_first).min(cols).max(1);
    let row_w = n_row as f32 * mini + (n_row as f32 - 1.0) * gap;
    let x = grid_rect.center().x - row_w / 2.0 + col as f32 * (mini + gap);
    let y = grid_rect.top() + row as f32 * (mini + gap);
    Rect::from_min_size(pos2(x, y), vec2(mini, mini))
}

/// 放大子磁贴时的圆角：按 84pt 基准等比放大（8~20）
fn mini_radius(mini: f32) -> u8 {
    (8.0 * (mini / MINI)).round().clamp(8.0, 20.0) as u8
}

fn paint_mini(painter: &egui::Painter, _pal: &Palette, tile: &Tile, rect: Rect, tex: Option<TextureId>, bg: Color32, radius: u8) {
    let fg = text_on(tile_bg(tile));
    // 放大模式：图标与标题随磁贴尺寸等比放大（以 84pt 为基准）
    let s = (rect.width() / MINI).clamp(0.85, 3.2);
    painter.rect_filled(rect, CornerRadius::same(radius), bg);
    let isz = 34.0 * s;
    let irect = Rect::from_center_size(
        pos2(rect.center().x, rect.top() + rect.height() * 0.40),
        vec2(isz, isz),
    );
    if let Some(tex) = tex {
        painter.image(
            tex,
            irect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else if tile.is_folder() {
        paint_folder_glyph(painter, irect.shrink(3.0 * s), fg);
    } else {
        paint_letter(painter, irect, &tile.title, fg);
    }
    let font = FontId::proportional((10.5 * s).clamp(10.5, 26.0));
    let txt = fit_text(painter, &tile.title, &font, (rect.width() - 8.0 * s).max(8.0));
    painter.text(
        pos2(rect.center().x, rect.bottom() - 6.0 * s),
        Align2::CENTER_BOTTOM,
        txt,
        font,
        fg,
    );
}

/* ============================ 待办管理浮层 ============================ */

fn draw_todo(app: &mut TileApp, ctx: &egui::Context, pal: &Palette) {
    let content = ctx.screen_rect();
    let win_w = (content.width() - 24.0).max(260.0);
    let list_max_h = (content.height() - 122.0).max(64.0);
    let inner_w = win_w - 32.0;

    let mut close = false;
    let mut add_now = false;
    let mut clear_done = false;
    let mut toggle_id: Option<String> = None;
    let mut delete_id: Option<String> = None;
    let mut row_rects: Vec<Rect> = Vec::new();
    let focus_input = app.todo_focus;

    let todos: Vec<TodoItem> = app.data.todos.clone();
    let pending_count = todos.iter().filter(|t| !t.done).count();
    let has_done = todos.iter().any(|t| t.done);

    egui::Window::new("tb_todo_win")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(win_w)
        .max_width(win_w)
        .frame(dialog_frame(pal))
        .show(ctx, |ui| {
            ui.set_width(inner_w);
            ui.horizontal(|ui| {
                if pill_button(ui, pal, "← 返回", false, false).clicked() {
                    close = true;
                }
                ui.label(RichText::new("待办事项").size(15.0).strong());
                ui.label(RichText::new(format!("待完成 {pending_count}")).size(11.5).color(pal.dim));
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 30.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if has_done && pill_button(ui, pal, "清除已完成", false, true).clicked() {
                        clear_done = true;
                    }
                });
            });
            ui.add_space(6.0);

            // 输入行
            ui.horizontal(|ui| {
                let btn_w = 66.0;
                let field_w = (ui.available_width() - btn_w - 10.0).max(120.0);
                let resp = egui::Frame::default()
                    .fill(pal.field)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut app.todo_input)
                                .frame(false)
                                .desired_width(field_w - 22.0)
                                .hint_text(RichText::new("添加待办，回车确认").color(pal.dim).size(13.0))
                                .font(FontId::proportional(13.0)),
                        )
                    })
                    .inner;
                if focus_input {
                    resp.request_focus();
                    app.todo_focus = false;
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    add_now = true;
                }
                if pill_button(ui, pal, "添加", true, false).clicked() {
                    add_now = true;
                }
            });
            ui.add_space(6.0);

            // 列表
            egui::ScrollArea::vertical()
                .max_height(list_max_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if todos.is_empty() {
                        ui.add_space(16.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("还没有待办事项，输入内容后回车即可添加").color(pal.dim).size(12.5));
                        });
                        ui.add_space(10.0);
                    }
                    let mut done_header_shown = false;
                    for (idx, item) in todos.iter().enumerate() {
                        if item.done && !done_header_shown {
                            done_header_shown = true;
                            ui.add_space(4.0);
                            ui.label(RichText::new(format!("已完成 · {}", todos.len() - idx)).size(11.5).color(pal.dim));
                            ui.add_space(2.0);
                        }
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                        if resp.hovered() {
                            ui.painter().rect_filled(rect, CornerRadius::same(7), pal.hover);
                        }
                        let cy = rect.center().y;
                        // 拖拽手柄
                        if !item.done {
                            let handle_rect = Rect::from_center_size(pos2(rect.left() + 14.0, cy), vec2(20.0, 26.0));
                            let hresp = ui.interact(
                                handle_rect,
                                Id::new(("tb_todo_handle", item.id.as_str())),
                                Sense::click_and_drag(),
                            );
                            let hc = with_alpha(pal.dim, if hresp.hovered() || app.todo_drag == Some(idx) { 255 } else { 150 });
                            for k in [-4.0f32, 0.0, 4.0] {
                                ui.painter().line_segment(
                                    [pos2(handle_rect.center().x + k, cy - 5.0), pos2(handle_rect.center().x + k, cy + 5.0)],
                                    Stroke::new(1.5_f32, hc),
                                );
                            }
                            if hresp.drag_started() {
                                app.todo_drag = Some(idx);
                            }
                        }
                        // 勾选
                        let chk_rect = Rect::from_center_size(pos2(rect.left() + 40.0, cy), vec2(24.0, 28.0));
                        let cresp = ui.interact(chk_rect, Id::new(("tb_todo_chk", item.id.as_str())), Sense::click());
                        paint_checkbox(ui.painter(), chk_rect.center(), 7.5, item.done, pal.accent, Color32::WHITE);
                        if cresp.clicked() {
                            toggle_id = Some(item.id.clone());
                        }
                        // 文本
                        let font = FontId::proportional(13.0);
                        let tx = rect.left() + 60.0;
                        let max_w = rect.width() - 60.0 - 34.0;
                        let text = fit_text(ui.painter(), &item.text, &font, max_w);
                        let col = if item.done { pal.dim } else { pal.text };
                        ui.painter().text(pos2(tx, cy), Align2::LEFT_CENTER, &text, font.clone(), col);
                        if item.done {
                            let w = text_width(ui.painter(), &text, &font);
                            ui.painter().line_segment([pos2(tx, cy), pos2(tx + w, cy)], Stroke::new(1.0_f32, pal.dim));
                        }
                        // 删除
                        let del_rect = Rect::from_center_size(pos2(rect.right() - 16.0, cy), vec2(24.0, 24.0));
                        let dresp = ui.interact(del_rect, Id::new(("tb_todo_del", item.id.as_str())), Sense::click());
                        let dc = if dresp.hovered() {
                            if dresp.hovered() {
                                ui.painter().circle_filled(del_rect.center(), 11.0, with_alpha(pal.danger, 45));
                            }
                            pal.danger
                        } else {
                            pal.dim
                        };
                        let q = 4.0;
                        let dc_ = del_rect.center();
                        ui.painter().line_segment([pos2(dc_.x - q, dc_.y - q), pos2(dc_.x + q, dc_.y + q)], Stroke::new(1.6_f32, dc));
                        ui.painter().line_segment([pos2(dc_.x - q, dc_.y + q), pos2(dc_.x + q, dc_.y - q)], Stroke::new(1.6_f32, dc));
                        if dresp.clicked() {
                            delete_id = Some(item.id.clone());
                        }
                        if !item.done {
                            row_rects.push(rect);
                        }
                    }
                });
        });

    // 拖拽排序处理
    let pointer = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
    let down = ctx.input(|i| i.pointer.primary_down());
    if let Some(from) = app.todo_drag {
        if down {
            if let Some(p) = pointer {
                for (i, r) in row_rects.iter().enumerate() {
                    if r.contains(p) && i != from && i < pending_count && from < pending_count {
                        app.reorder_todo(from, i);
                        app.todo_drag = Some(i);
                        break;
                    }
                }
            }
            ctx.request_repaint();
        } else {
            app.todo_drag = None;
        }
    }

    if let Some(id) = toggle_id {
        app.toggle_todo(&id);
    }
    if let Some(id) = delete_id {
        app.delete_todo(&id);
    }
    if clear_done {
        app.clear_done_todos();
        app.toast("已清除已完成的待办");
    }
    if add_now {
        let text = app.todo_input.clone();
        if !text.trim().is_empty() {
            app.add_todo(&text);
            app.todo_input.clear();
        }
        app.todo_focus = true;
        ctx.request_repaint();
    }
    if close {
        app.todo_open = false;
        app.todo_drag = None;
    }
}

/* ============================ 重命名对话框 ============================ */

fn draw_rename(app: &mut TileApp, ctx: &egui::Context, pal: &Palette) {
    let mut confirm = false;
    let mut cancel = false;
    {
        let Some(d) = app.rename_dialog.as_mut() else { return };
        let content = ctx.screen_rect();
        let win_w = (content.width() - 24.0).clamp(280.0, 330.0);
        let body_w = win_w - 32.0;
        let body_h = (content.height() - 48.0).max(80.0);
        egui::Window::new("tb_rename_win")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(win_w)
            .max_width(win_w)
            .frame(dialog_frame(pal))
            .show(ctx, |ui| {
                fit_dialog_body(ui, body_w, body_h, |ui| {
                    ui.label(RichText::new("重命名").size(14.0).strong());
                    ui.add_space(6.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut d.buffer)
                            .desired_width(f32::INFINITY)
                            .hint_text("输入名称")
                            .font(FontId::proportional(13.5)),
                    );
                    if d.focus {
                        resp.request_focus();
                        d.focus = false;
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        confirm = true;
                    }
                    ui.add_space(10.0);
                    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 30.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pill_button(ui, pal, "确定", true, false).clicked() {
                            confirm = true;
                        }
                        if pill_button(ui, pal, "取消", false, false).clicked() {
                            cancel = true;
                        }
                    });
                });
            });
    }
    if confirm {
        if let Some(d) = app.rename_dialog.take() {
            app.rename_apply(d.container.as_deref(), &d.tile_id, &d.buffer);
            app.save_now();
        }
    } else if cancel {
        app.rename_dialog = None;
    }
}

/* ============================ 新建网址对话框 ============================ */

fn draw_url_dialog(app: &mut TileApp, ctx: &egui::Context, pal: &Palette) {
    let mut confirm = false;
    let mut cancel = false;
    {
        let Some(d) = app.url_dialog.as_mut() else { return };
        let content = ctx.screen_rect();
        let win_w = (content.width() - 24.0).clamp(280.0, 360.0);
        let body_w = win_w - 32.0;
        let body_h = (content.height() - 48.0).max(80.0);
        egui::Window::new("tb_url_win")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(win_w)
            .max_width(win_w)
            .frame(dialog_frame(pal))
            .show(ctx, |ui| {
                fit_dialog_body(ui, body_w, body_h, |ui| {
                    ui.label(RichText::new("新建网址磁贴").size(14.0).strong());
                    ui.add_space(8.0);
                    ui.label(RichText::new("网址").size(11.5).color(pal.dim));
                    let r1 = ui.add(
                        egui::TextEdit::singleline(&mut d.url)
                            .desired_width(f32::INFINITY)
                            .hint_text("https://example.com")
                            .font(FontId::proportional(13.5)),
                    );
                    if d.focus {
                        r1.request_focus();
                        d.focus = false;
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new("标题（留空则用域名）").size(11.5).color(pal.dim));
                    let r2 = ui.add(
                        egui::TextEdit::singleline(&mut d.title)
                            .desired_width(f32::INFINITY)
                            .hint_text("例如：哔哩哔哩")
                            .font(FontId::proportional(13.5)),
                    );
                    if r2.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        confirm = true;
                    }
                    if let Some(err) = &d.error {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err).size(11.5).color(pal.danger));
                    }
                    ui.add_space(10.0);
                    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 30.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pill_button(ui, pal, "添加", true, false).clicked() {
                            confirm = true;
                        }
                        if pill_button(ui, pal, "取消", false, false).clicked() {
                            cancel = true;
                        }
                    });
                });
            });
    }
    if cancel {
        app.url_dialog = None;
        return;
    }
    if confirm {
        let Some(d) = app.url_dialog.as_ref() else { return };
        let url = platform::normalize_url(&d.url);
        let raw_url = d.url.trim().to_string();
        let mut title = d.title.trim().to_string();
        if raw_url.is_empty() {
            if let Some(d) = app.url_dialog.as_mut() {
                d.error = Some("请输入网址".into());
            }
            return;
        }
        if title.is_empty() {
            let host = url
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_start_matches("file://")
                .split('/')
                .next()
                .unwrap_or("")
                .trim_start_matches("www.")
                .to_string();
            title = if host.is_empty() { "网址".into() } else { host };
        }
        let tile = Tile::new_url(&url, title.clone());
        app.url_dialog = None;
        app.add_tile(tile, None);
        app.save_now();
        app.toast(&format!("已添加网址磁贴「{title}」"));
    }
}

/* ============================ 导入确认对话框 ============================ */

fn draw_import_dialog(app: &mut TileApp, ctx: &egui::Context, pal: &Palette) {
    let Some(p) = app.pending_import.as_ref() else { return };
    let tiles_n = p.data.tiles.len();
    let todos_n = p.data.todos.len();
    let mut mode = p.mode;
    let mut include = p.include_settings;
    let mut confirm = false;
    let mut cancel = false;

    let content = ctx.screen_rect();
    let win_w = (content.width() - 24.0).clamp(280.0, 360.0);
    let body_w = win_w - 32.0;
    let body_h = (content.height() - 48.0).max(80.0);
    egui::Window::new("tb_import_win")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(win_w)
        .max_width(win_w)
        .frame(dialog_frame(pal))
        .show(ctx, |ui| {
            fit_dialog_body(ui, body_w, body_h, |ui| {
                ui.label(RichText::new("导入数据").size(14.0).strong());
                ui.add_space(4.0);
                ui.label(RichText::new(format!("文件包含 {tiles_n} 个磁贴、{todos_n} 条待办")).size(12.0).color(pal.dim));
                ui.add_space(8.0);
                ui.radio_value(&mut mode, ImportMode::Overwrite, "覆盖导入（替换当前全部磁贴与待办）");
                ui.radio_value(&mut mode, ImportMode::Merge, "合并导入（追加到当前数据）");
                ui.add_space(6.0);
                if mode == ImportMode::Overwrite {
                    ui.checkbox(&mut include, "同时恢复外观与快捷键设置");
                }
                ui.add_space(10.0);
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 30.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill_button(ui, pal, "确认导入", true, false).clicked() {
                        confirm = true;
                    }
                    if pill_button(ui, pal, "取消", false, false).clicked() {
                        cancel = true;
                    }
                });
            });
        });

    if cancel {
        app.pending_import = None;
    } else if confirm {
        if let Some(pp) = app.pending_import.as_mut() {
            pp.mode = mode;
            pp.include_settings = include && mode == ImportMode::Overwrite;
        }
        app.apply_import(ctx);
    }
}

/* ============================ 添加商店应用（UWP）对话框 ============================ */

fn draw_uwp_dialog(app: &mut TileApp, ctx: &egui::Context, pal: &Palette) {
    // 接收后台线程读取的开始菜单应用列表
    if let Some(rx) = app.uwp_rx.take() {
        match rx.try_recv() {
            Ok(Ok(list)) => {
                if let Some(p) = app.uwp_picker.as_mut() {
                    p.apps = list
                        .into_iter()
                        .map(|(name, app_id)| UwpApp { name, app_id })
                        .collect();
                    p.loading = false;
                }
            }
            Ok(Err(e)) => {
                if let Some(p) = app.uwp_picker.as_mut() {
                    p.loading = false;
                    p.error = Some(e);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                app.uwp_rx = Some(rx);
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                if let Some(p) = app.uwp_picker.as_mut() {
                    p.loading = false;
                    p.error = Some("读取应用列表被中断，请点击刷新重试".into());
                }
            }
        }
    }

    let mut close = false;
    let mut retry = false;
    let mut pick: Option<(String, String)> = None;
    {
        let Some(p) = app.uwp_picker.as_mut() else { return };
        let content = ctx.screen_rect();
        let win_w = (content.width() - 24.0).clamp(280.0, 420.0);
        let win_h = (content.height() - 48.0).clamp(200.0, 460.0);
        let body_w = win_w - 32.0;
        let body_h = win_h - 32.0;
        let list_h = (content.height() - 250.0).clamp(90.0, 260.0);

        egui::Window::new("tb_uwp_win")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(win_w)
            .max_width(win_w)
            .frame(dialog_frame(pal))
            .show(ctx, |ui| {
                fit_dialog_body(ui, body_w, body_h, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("添加商店应用（UWP）").size(14.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if pill_button(ui, pal, "刷新", false, false).clicked() {
                                retry = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("读取开始菜单中已安装的商店应用，点击即可添加；图标自动通过 AppsFolder 提取高清图标")
                            .size(11.0)
                            .color(pal.dim),
                    );
                    ui.add_space(6.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut p.query)
                            .desired_width(f32::INFINITY)
                            .hint_text("搜索应用名称…")
                            .font(FontId::proportional(13.0)),
                    );
                    if p.focus {
                        resp.request_focus();
                        p.focus = false;
                    }
                    ui.add_space(6.0);
                    if p.loading {
                        ui.add_space(10.0);
                        ui.label(RichText::new("正在读取应用列表…").size(12.0).color(pal.dim));
                        ctx.request_repaint_after(std::time::Duration::from_millis(80));
                    } else if let Some(err) = &p.error {
                        ui.label(RichText::new(err).size(12.0).color(pal.danger));
                    } else {
                        let q = p.query.trim().to_lowercase();
                        let matched: Vec<UwpApp> = p
                            .apps
                            .iter()
                            .filter(|a| {
                                q.is_empty()
                                    || a.name.to_lowercase().contains(&q)
                                    || a.app_id.to_lowercase().contains(&q)
                            })
                            .cloned()
                            .collect();
                        let info = if q.is_empty() {
                            format!("共 {} 个应用", matched.len())
                        } else {
                            format!("匹配 {} 个（共 {} 个）", matched.len(), p.apps.len())
                        };
                        ui.label(RichText::new(info).size(11.0).color(pal.dim));
                        ui.add_space(2.0);
                        egui::ScrollArea::vertical()
                            .max_height(list_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                if matched.is_empty() {
                                    ui.add_space(12.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(RichText::new("没有匹配的商店应用").size(12.0).color(pal.dim));
                                    });
                                }
                                for a in &matched {
                                    let (rect, resp) =
                                        ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                                    if resp.hovered() {
                                        ui.painter().rect_filled(rect, CornerRadius::same(7), pal.hover);
                                    }
                                    let nf = FontId::proportional(13.0);
                                    ui.painter().text(
                                        pos2(rect.left() + 8.0, rect.center().y - 7.0),
                                        Align2::LEFT_CENTER,
                                        fit_text(ui.painter(), &a.name, &nf, rect.width() - 16.0),
                                        nf,
                                        pal.text,
                                    );
                                    let af = FontId::proportional(10.0);
                                    ui.painter().text(
                                        pos2(rect.left() + 8.0, rect.center().y + 8.0),
                                        Align2::LEFT_CENTER,
                                        fit_text(ui.painter(), &a.app_id, &af, rect.width() - 16.0),
                                        af,
                                        pal.dim,
                                    );
                                    if resp.clicked() {
                                        pick = Some((a.name.clone(), a.app_id.clone()));
                                    }
                                }
                            });
                    }
                    ui.add_space(8.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 30.0),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if pill_button(ui, pal, "取消", false, false).clicked() {
                                close = true;
                            }
                        },
                    );
                });
            });
    }

    if retry {
        let query = app.uwp_picker.as_ref().map(|p| p.query.clone()).unwrap_or_default();
        app.uwp_picker = Some(UwpPicker {
            apps: Vec::new(),
            loading: true,
            error: None,
            query,
            focus: false,
        });
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(platform::list_uwp_apps());
        });
        app.uwp_rx = Some(rx);
    }
    if close {
        app.uwp_picker = None;
        app.uwp_rx = None;
    }
    if let Some((name, app_id)) = pick {
        app.uwp_picker = None;
        app.uwp_rx = None;
        app.add_uwp_tile(&name, &app_id);
        app.toast(&format!("已添加商店应用「{name}」"));
    }
}

/* ============================ 提示条 ============================ */

fn draw_toast(app: &mut TileApp, ctx: &egui::Context, pal: &Palette) {
    let Some((msg, _)) = &app.toast else { return };
    let msg = msg.clone();
    egui::Area::new(Id::new("tb_toast"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, [0.0, -12.0])
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::default()
                .fill(with_alpha(pal.card, 248))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(egui::Margin::symmetric(14, 6))
                .stroke(Stroke::new(1.0_f32, pal.border))
                .show(ui, |ui| {
                    ui.label(RichText::new(msg).size(12.5).color(pal.text));
                });
        });
}
