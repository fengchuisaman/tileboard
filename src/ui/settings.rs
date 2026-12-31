//! 设置页

use crate::app::*;
use crate::model::*;
use crate::ui::widgets::*;
use crate::ui::Palette;
use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, RichText, Stroke, Ui};

fn section<R>(ui: &mut Ui, pal: &Palette, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut out: Option<R> = None;
    let frame = egui::Frame::default()
        .fill(pal.card)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .stroke(Stroke::new(1.0_f32, pal.border));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).size(12.0).color(pal.dim));
        ui.add_space(4.0);
        out = Some(add(ui));
    });
    ui.add_space(8.0);
    out.unwrap()
}

impl TileApp {
    pub fn draw_settings(&mut self, ui: &mut Ui, pal: &Palette, ctx: &egui::Context) {
        let full = ui.max_rect();

        let mut want_record = false;
        let mut want_cancel_record = false;
        let mut want_default_hotkey = false;
        let mut want_change_dir = false;
        let mut want_reset_dir = false;
        let mut want_open_dir = false;
        let mut want_import = false;
        let mut want_export = false;
        let mut autostart_new: Option<bool> = None;
        let mut dirty = false;
        let mut cols_changed = false;
        let mut enlarge_changed = false;
        let mut back = false;
        let mut want_pin = false;
        let temp_pinned = self.temp_pinned;

        let recording = self.recording;
        let rec_error = self.rec_error.clone();
        let data_dir = self.data_dir.display().to_string();
        let data_dir_custom = self.data_dir_custom;
        let app_ver = env!("CARGO_PKG_VERSION");

        let s = &mut self.data.settings;

        ui.scope_builder(
            egui::UiBuilder::new().max_rect(full.shrink2(egui::vec2(14.0, 12.0))),
            |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if pill_button(ui, pal, "← 返回", false, false).clicked() {
                            back = true;
                        }
                        ui.label(RichText::new("设置").size(17.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let tip = if temp_pinned {
                                "已置顶：保持最上层，失焦也不会收起；点击取消（已记住，下次启动保持）"
                            } else {
                                "置顶：让面板始终显示在其他窗口之上（失焦不收起，会记住到配置）"
                            };
                            if pin_button(ui, pal, temp_pinned).on_hover_text(tip).clicked() {
                                want_pin = true;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    // 快捷键
                    section(ui, pal, "全局快捷键", |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("呼出 / 收起面板").size(13.0));
                            ui.add_space(6.0);
                            if recording {
                                ui.label(RichText::new("请按下新快捷键…（Esc 取消）").size(13.0).color(pal.accent));
                            } else {
                                ui.label(RichText::new(s.hotkey.clone()).size(13.5).strong().color(pal.accent));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if recording {
                                    if pill_button(ui, pal, "取消录制", false, true).clicked() {
                                        want_cancel_record = true;
                                    }
                                } else {
                                    if pill_button(ui, pal, "恢复默认", false, false).clicked() {
                                        want_default_hotkey = true;
                                    }
                                    if pill_button(ui, pal, "重新录制", true, false).clicked() {
                                        want_record = true;
                                    }
                                }
                            });
                        });
                        if let Some(err) = &rec_error {
                            ui.add_space(3.0);
                            ui.label(RichText::new(err).size(11.5).color(pal.danger));
                        }
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("需至少一个修饰键（Ctrl / Alt / Shift / Win）+ 主键；保存时自动检测冲突，被占用会提示并保留原快捷键。")
                                .size(11.0)
                                .color(pal.dim),
                        );
                    });

                    // 外观
                    section(ui, pal, "外观", |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("主题").size(13.0));
                            ui.add_space(6.0);
                            for m in ThemeMode::ALL {
                                if ui.selectable_value(&mut s.theme, m, m.label()).changed() {
                                    dirty = true;
                                }
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("主题色").size(13.0));
                            ui.add_space(6.0);
                            let mut rgb = hex_to_rgb(&s.accent)
                                .map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0])
                                .unwrap_or([0.17, 0.49, 0.91]);
                            if ui.color_edit_button_rgb(&mut rgb).changed() {
                                s.accent = rgb_to_hex([
                                    (rgb[0] * 255.0).round() as u8,
                                    (rgb[1] * 255.0).round() as u8,
                                    (rgb[2] * 255.0).round() as u8,
                                ]);
                                dirty = true;
                            }
                        });
                        ui.add_space(2.0);
                        if ui
                            .add(egui::Slider::new(&mut s.opacity, 0.5..=1.0).text("面板不透明度"))
                            .changed()
                        {
                            dirty = true;
                        }
                        if ui
                            .add(egui::Slider::new(&mut s.columns, 4..=10).text("网格列数"))
                            .changed()
                        {
                            dirty = true;
                            cols_changed = true;
                        }
                        if ui
                            .add(egui::Slider::new(&mut s.gap, 4.0..=16.0).text("磁贴间距"))
                            .changed()
                        {
                            dirty = true;
                        }
                        if ui
                            .add(egui::Slider::new(&mut s.radius, 0.0..=18.0).text("磁贴圆角"))
                            .changed()
                        {
                            dirty = true;
                        }
                    });

                    // 行为
                    section(ui, pal, "行为", |ui| {
                        if ui.checkbox(&mut s.close_on_blur, "失焦时自动收起面板").changed() {
                            dirty = true;
                        }
                        if ui.checkbox(&mut s.animations, "启用布局过渡动画").changed() {
                            dirty = true;
                        }
                        if ui
                            .checkbox(
                                &mut s.folder_enlarge_tiles,
                                "打开文件夹时放大磁贴铺满弹窗（方便查找点击）",
                            )
                            .on_hover_text(
                                "开启后，点击文件夹弹出的列表会按弹窗可用空间放大子磁贴和图标，列数仍与文件夹缩略图一致；一屏放不下时自动分页，可用滚轮或在空白处拖动翻页",
                            )
                            .changed()
                        {
                            dirty = true;
                            enlarge_changed = true;
                        }
                        let mut auto = s.autostart;
                        if ui
                            .checkbox(&mut auto, "开机自启（登录 Windows 后自动在托盘运行）")
                            .changed()
                        {
                            autostart_new = Some(auto);
                        }
                    });

                    // 数据
                    section(ui, pal, "数据", |ui| {
                        ui.label(RichText::new("当前数据目录").size(11.5).color(pal.dim));
                        ui.add(
                            egui::Label::new(RichText::new(data_dir.clone()).monospace().size(12.0)).wrap(),
                        );
                        ui.label(
                            RichText::new(if data_dir_custom {
                                "自定义位置"
                            } else {
                                "默认位置：软件安装目录下的 Data 文件夹"
                            })
                            .size(11.0)
                            .color(pal.dim),
                        );
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if pill_button(ui, pal, "更改数据目录…", false, false).clicked() {
                                want_change_dir = true;
                            }
                            if data_dir_custom
                                && pill_button(ui, pal, "恢复默认位置", false, false).clicked()
                            {
                                want_reset_dir = true;
                            }
                            if pill_button(ui, pal, "打开数据目录", false, false).clicked() {
                                want_open_dir = true;
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            if pill_button(ui, pal, "导出数据…", true, false).clicked() {
                                want_export = true;
                            }
                            if pill_button(ui, pal, "导入数据…", false, false).clicked() {
                                want_import = true;
                            }
                        });
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("导出为自包含 JSON（含图标 base64），可迁移到其他电脑；导入可选覆盖或合并。更改数据目录时若新目录已有配置则直接加载，否则把当前数据复制过去。")
                                .size(11.0)
                                .color(pal.dim),
                        );
                    });

                    // 关于
                    section(ui, pal, "关于", |ui| {
                        ui.label(RichText::new(format!("TileBoard 磁贴面板  v{app_ver}")).size(12.5));
                        ui.label(
                            RichText::new("Rust + egui 原生 GPU 绘制，无 WebView2、无浏览器内核；全局快捷键 / 托盘 / 单实例 / 开机自启。数据默认保存在软件目录 Data 文件夹。")
                                .size(11.0)
                                .color(pal.dim),
                        );
                    });
                    ui.add_space(6.0);
                    let _ = FontId::proportional(12.0);
                    let _ = Color32::WHITE;
                });
            },
        );

        // 设置页标题栏空白处拖动窗口（在滚动区域之后注册，保证优先于滚动区接住拖动；不含返回按钮与置顶按钮，也不含边框缩放区）
        window_drag_area(
            ui,
            ctx,
            egui::Rect::from_min_max(
                egui::pos2(full.left() + 150.0, full.top() + 8.0),
                egui::pos2((full.right() - 48.0).max(full.left() + 160.0), full.top() + 44.0),
            ),
            egui::Id::new("tb_settings_drag"),
        );

        if back {
            self.mode = PanelMode::Tiles;
        }
        if want_pin {
            self.toggle_temp_pin(ctx);
        }
        if want_record {
            self.start_recording(ctx);
        }
        if want_cancel_record {
            self.cancel_recording(ctx);
        }
        if want_default_hotkey {
            let def = Settings::default().hotkey;
            if self.data.settings.hotkey == def {
                self.toast("当前已是默认快捷键");
            } else if self.recording {
                self.cancel_recording(ctx);
            } else {
                match self.try_apply_hotkey(&def) {
                    Ok(()) => self.toast("已恢复默认快捷键"),
                    Err(e) => self.toast(&e),
                }
            }
        }
        if want_change_dir {
            self.pick_data_dir(ctx);
        }
        if want_reset_dir {
            self.reset_data_dir(ctx);
        }
        if want_open_dir {
            let d = self.data_dir.clone();
            if let Err(e) = std::process::Command::new("explorer").arg(&d).spawn() {
                self.toast(&format!("无法打开目录: {e}"));
            }
        }
        if want_import {
            self.do_import_pick(ctx);
        }
        if want_export {
            self.do_export(ctx);
        }
        if let Some(v) = autostart_new {
            self.set_autostart(v);
        }
        if cols_changed {
            let cols = self.data.settings.columns.clamp(4, 10);
            crate::layout::normalize_tiles(&mut self.data.tiles, cols);
            self.anim.clear();
        }
        if enlarge_changed {
            self.folder_page = 0;
            self.folder_swipe = None;
        }
        if dirty {
            self.mark_dirty();
        }
    }
}
