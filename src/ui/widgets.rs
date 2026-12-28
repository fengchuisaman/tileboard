//! 通用绘制小部件与工具

use crate::model::{auto_color, hex_to_rgb};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui,
};
use std::hash::{Hash, Hasher};

pub fn hash_str(s: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// 文本截断到 max_w 像素内（超出加省略号）
pub fn fit_text(painter: &Painter, text: &str, font: &FontId, max_w: f32) -> String {
    if max_w <= 8.0 {
        return String::new();
    }
    if painter.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE).size().x <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let s: String = chars[..mid].iter().collect::<String>() + "…";
        let w = painter.layout_no_wrap(s, font.clone(), Color32::WHITE).size().x;
        if w <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>() + "…"
}

/// 文本宽度（像素）
pub fn text_width(painter: &Painter, text: &str, font: &FontId) -> f32 {
    painter.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE).size().x
}

pub fn color32_from_rgb(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

pub fn mixc(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn luminance(c: Color32) -> f32 {
    (0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0
}

/// 根据背景色选前景色
pub fn text_on(bg: Color32) -> Color32 {
    if luminance(bg) > 0.70 {
        Color32::from_rgb(22, 24, 28)
    } else {
        Color32::from_rgb(246, 247, 249)
    }
}

/// 磁贴底色（未设置颜色时按标题自动取色）
pub fn tile_bg(tile: &crate::model::Tile) -> Color32 {
    let hex = if tile.color.trim().is_empty() {
        auto_color(&tile.title)
    } else {
        tile.color.clone()
    };
    let rgb = hex_to_rgb(&hex).unwrap_or([0, 120, 215]);
    color32_from_rgb(rgb)
}

/// 小图标按钮（30×30 圆角，悬停高亮）
pub fn icon_btn(ui: &mut Ui, pal: &super::Palette, label: &str, tooltip: &str, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), Sense::click());
    let bg = if active {
        pal.accent
    } else if resp.hovered() {
        pal.hover
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    }
    let color = if active { pal.accent_text } else { pal.text };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(15.0),
        color,
    );
    if !tooltip.is_empty() {
        resp.on_hover_text(tooltip)
    } else {
        resp
    }
}

/// 绘制图钉图标（用于临时置顶按钮）
/// - 未置顶：横置图钉（针尖朝左、钉帽在右）
/// - 已置顶：竖立图钉（钉帽在上、针尖朝下）
pub fn paint_pin(p: &Painter, c: Pos2, fg: Color32, pinned: bool) {
    // 先按「竖立」坐标系绘制，未置顶时整体旋转 90° 变成横置
    let a: f32 = if pinned { 0.0 } else { std::f32::consts::FRAC_PI_2 };
    let (s, co) = (a.sin(), a.cos());
    let at = |x: f32, y: f32| c + egui::vec2(x * co - y * s, x * s + y * co);
    // 钉帽横条
    let cap = vec![at(-6.2, -8.8), at(6.2, -8.8), at(6.2, -6.5), at(-6.2, -6.5)];
    p.add(egui::Shape::convex_polygon(cap, fg, Stroke::NONE));
    // 钉身（细腰 + 底部外扩的宽边）
    let body = vec![
        at(-4.1, -6.7),
        at(4.1, -6.7),
        at(4.1, 0.9),
        at(6.6, 2.0),
        at(6.6, 3.8),
        at(-6.6, 3.8),
        at(-6.6, 2.0),
        at(-4.1, 0.9),
    ];
    p.add(egui::Shape::convex_polygon(body, fg, Stroke::NONE));
    // 针尖
    p.line_segment([at(0.0, 3.6), at(0.0, 9.4)], Stroke::new(2.4_f32, fg));
}

/// 置顶按钮（30×30，激活时强调色实心）
pub fn pin_button(ui: &mut Ui, pal: &super::Palette, pinned: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), Sense::click());
    let bg = if pinned {
        pal.accent
    } else if resp.hovered() {
        pal.hover
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    }
    let fg = if pinned {
        pal.accent_text
    } else if resp.hovered() {
        pal.text
    } else {
        pal.dim
    };
    paint_pin(ui.painter(), rect.center(), fg, pinned);
    resp
}

/// 悬浮提示的延迟判定：同一对象悬停超过 `delay` 秒才返回 true，首次悬停会自动请求到点重绘
pub fn hover_tip_ready(ctx: &egui::Context, key: &str, id: &str, delay: f64) -> bool {
    let now = ctx.input(|i| i.time);
    let kid = egui::Id::new(key);
    let ready = ctx.data_mut(|d| {
        let cur: Option<(String, f64)> = d.get_temp(kid);
        match cur {
            Some((cid, t)) if cid == id => now - t >= delay,
            _ => {
                d.insert_temp(kid, (id.to_string(), now));
                false
            }
        }
    });
    if !ready {
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
    }
    ready
}

/// 清除悬浮计时（不再悬停在任何磁贴上时调用）
pub fn hover_tip_clear(ctx: &egui::Context, key: &str) {
    ctx.data_mut(|d| d.remove::<(String, f64)>(egui::Id::new(key)));
}

/// 在 Tooltip 层绘制「完整名称」悬浮提示（多行自动换行，尽量贴近磁贴且不超出面板范围）
pub fn paint_name_tooltip(ctx: &egui::Context, title: &str, anchor: Rect, bounds: Rect) {
    let title = title.trim();
    if title.is_empty() || bounds.width() < 40.0 || bounds.height() < 24.0 {
        return;
    }
    let font = FontId::proportional(12.5);
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("tb_name_tip")));
    let max_text_w = (bounds.width() - 36.0).max(40.0);
    // 按字符贪心换行，保证再长的名称也能完整显示
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in title.chars() {
        let mut trial = cur.clone();
        trial.push(ch);
        if !cur.is_empty() && text_width(&p, &trial, &font) > max_text_w {
            lines.push(std::mem::take(&mut cur));
            cur.push(ch);
        } else {
            cur = trial;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        return;
    }
    let max_lines = 8usize;
    let mut clipped = false;
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        clipped = true;
    }
    if clipped {
        if let Some(last) = lines.last_mut() {
            last.push('…');
        }
    }
    let line_h = 18.0;
    let pad_x = 10.0;
    let pad_y = 6.0;
    let text_w = lines
        .iter()
        .map(|l| text_width(&p, l, &font))
        .fold(0.0_f32, f32::max);
    let w = (text_w + pad_x * 2.0).min(bounds.width() - 8.0).max(40.0);
    let h = lines.len() as f32 * line_h + pad_y * 2.0;
    let min_x = bounds.left() + 6.0;
    let max_x = (bounds.right() - w - 6.0).max(min_x);
    let x = (anchor.center().x - w * 0.5).clamp(min_x, max_x);
    let mut y = anchor.bottom() + 8.0;
    if y + h > bounds.bottom() - 6.0 {
        // 下方放不下就放到磁贴上方
        y = anchor.top() - 8.0 - h;
    }
    let min_y = bounds.top() + 6.0;
    let max_y = (bounds.bottom() - h - 6.0).max(min_y);
    let y = y.clamp(min_y, max_y);
    let box_rect = Rect::from_min_size(pos2(x, y), vec2(w, h));
    // 阴影 + 深色圆角底 + 细描边
    p.rect_filled(
        box_rect.translate(vec2(0.0, 2.0)).expand(2.0),
        CornerRadius::same(10),
        Color32::from_rgba_unmultiplied(0, 0, 0, 56),
    );
    p.rect_filled(box_rect, CornerRadius::same(8), Color32::from_rgba_unmultiplied(30, 32, 38, 244));
    p.rect_stroke(
        box_rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
        StrokeKind::Inside,
    );
    for (i, line) in lines.iter().enumerate() {
        p.text(
            pos2(box_rect.left() + pad_x, box_rect.top() + pad_y + line_h * (i as f32 + 0.5)),
            Align2::LEFT_CENTER,
            line,
            font.clone(),
            Color32::from_rgb(244, 245, 247),
        );
    }
}

/// 文本按钮（圆角背景，悬停高亮，可带强调色）
pub fn pill_button(ui: &mut Ui, pal: &super::Palette, label: &str, primary: bool, danger: bool) -> Response {
    let font = FontId::proportional(13.0);
    let tw = text_width(ui.painter(), label, &font);
    let sz = egui::vec2((tw + 22.0).max(34.0), 28.0);
    let (rect, resp) = ui.allocate_exact_size(sz, Sense::click());
    let (bg, fg) = if danger {
        if resp.hovered() {
            (pal.danger, Color32::WHITE)
        } else {
            (with_alpha(pal.danger, 50), pal.danger)
        }
    } else if primary {
        (if resp.hovered() { mixc(pal.accent, Color32::WHITE, 0.15) } else { pal.accent }, pal.accent_text)
    } else if resp.hovered() {
        (pal.hover, pal.text)
    } else {
        (pal.field, pal.text)
    };
    let bg = if !resp.enabled() { with_alpha(bg, 60) } else { bg };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        if resp.enabled() { fg } else { pal.dim },
    );
    resp
}

/// 圆形勾选框
pub fn paint_checkbox(p: &Painter, center: Pos2, radius: f32, checked: bool, accent: Color32, fg: Color32) {
    if checked {
        p.circle_filled(center, radius, accent);
        let c = center;
        let stroke = Stroke::new(1.8_f32, fg);
        p.line_segment([c + egui::vec2(-radius * 0.42, 0.0), c + egui::vec2(-radius * 0.1, radius * 0.32)], stroke);
        p.line_segment([c + egui::vec2(-radius * 0.1, radius * 0.32), c + egui::vec2(radius * 0.45, -radius * 0.32)], stroke);
    } else {
        p.circle_stroke(center, radius, Stroke::new(1.5_f32, with_alpha(fg, 190)));
    }
}

/// 圆角矩形插值
pub fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let t = t.clamp(0.0, 1.0);
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rect::from_min_max(
        Pos2::new(l(a.min.x, b.min.x), l(a.min.y, b.min.y)),
        Pos2::new(l(a.max.x, b.max.x), l(a.max.y, b.max.y)),
    )
}

/// 读取 &mut egui::Style 方便的地方
pub fn panel_bg(p: &Painter, rect: Rect, pal: &super::Palette) {
    p.rect_filled(rect, CornerRadius::same(14), pal.panel);
    p.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0_f32, pal.border), egui::StrokeKind::Inside);
}

/// 让一块区域可以按住拖动整个窗口（拖动开始时向系统请求移动窗口）
pub fn window_drag_area(ui: &mut Ui, ctx: &egui::Context, rect: Rect, id: egui::Id) -> Response {
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    if resp.hovered() && !ctx.input(|i| i.pointer.any_down()) {
        ctx.set_cursor_icon(egui::CursorIcon::Grab);
    }
    if resp.drag_started() {
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    resp
}
