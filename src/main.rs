#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod icons;
mod layout;
mod model;
mod platform;
mod store;
mod ui;

use app::{LaunchArgs, TileApp};
use eframe::egui;

fn main() -> eframe::Result<()> {
    let all_args: Vec<String> = std::env::args().skip(1).collect();
    // 维护命令：为配置文件里的程序/文件磁贴补全图标与配色（供导入后或脚本迁移使用）
    if all_args.first().map(|s| s.as_str()) == Some("--fill-icons") {
        let Some(path) = all_args.get(1) else {
            eprintln!("用法: tileboard --fill-icons <config.json>");
            std::process::exit(2);
        };
        match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|s| store::parse_import(&s))
        {
            Ok(mut data) => {
                icons::fill_icons(&mut data);
                match serde_json::to_string_pretty(&data) {
                    Ok(s) => {
                        if let Err(e) = std::fs::write(path, s) {
                            eprintln!("写入失败: {e}");
                            std::process::exit(1);
                        }
                        println!("已补全图标");
                    }
                    Err(e) => {
                        eprintln!("序列化失败: {e}");
                        std::process::exit(1);
                    }
                }
            }
            Err(e) => {
                eprintln!("读取配置失败: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    // 单实例：若已有实例在运行，通知它把面板显示并切到前台，本进程立即退出
    if !platform::acquire_single_instance() {
        return Ok(());
    }

    let mut args = LaunchArgs::default();
    for a in &all_args {
        match a.as_str() {
            "--show" => args.force_show = true,
            "--hidden" => args.force_hidden = true,
            _ => {}
        }
    }
    platform::capture_foreground_now();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TileBoard")
            .with_decorations(false)
            .with_transparent(true)
            .with_taskbar(false)
            .with_resizable(false)
            .with_visible(false)
            .with_inner_size([440.0, 380.0])
            .with_min_inner_size([200.0, 120.0])
            .with_icon(egui::IconData {
                rgba: platform::app_icon_rgba(),
                width: 32,
                height: 32,
            }),
        ..Default::default()
    };

    eframe::run_native(
        "TileBoard",
        options,
        Box::new(move |cc| Ok(Box::new(TileApp::new(cc, &args)))),
    )
}
