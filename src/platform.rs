//! 平台能力：全局热键、托盘、单实例、启动程序

use eframe::egui;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/* ============================ 事件总线 ============================ */

#[derive(Clone, Debug)]
pub enum AppEvent {
    Toggle,
    Show,
    Hide,
    OpenSettings,
    ToggleAutostart,
    Quit,
}

#[derive(Clone)]
pub struct EventBus {
    pub queue: Arc<Mutex<Vec<AppEvent>>>,
    pub ctx: Arc<OnceLock<egui::Context>>,
}

impl EventBus {
    pub fn new() -> Self {
        EventBus {
            queue: Arc::new(Mutex::new(Vec::new())),
            ctx: Arc::new(OnceLock::new()),
        }
    }
    pub fn push(&self, e: AppEvent) {
        if let Ok(mut q) = self.queue.lock() {
            q.push(e);
        }
        if let Some(c) = self.ctx.get() {
            c.request_repaint();
        }
    }
    pub fn drain(&self) -> Vec<AppEvent> {
        match self.queue.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => Vec::new(),
        }
    }
}

/* ============================ 全局热键 ============================ */

pub fn parse_code(name: &str) -> Option<Code> {
    let up = name.trim().to_ascii_uppercase();
    let chars: Vec<char> = up.chars().collect();
    if chars.len() == 1 {
        let c = chars[0];
        if c.is_ascii_alphabetic() {
            return Some(match c {
                'A' => Code::KeyA,
                'B' => Code::KeyB,
                'C' => Code::KeyC,
                'D' => Code::KeyD,
                'E' => Code::KeyE,
                'F' => Code::KeyF,
                'G' => Code::KeyG,
                'H' => Code::KeyH,
                'I' => Code::KeyI,
                'J' => Code::KeyJ,
                'K' => Code::KeyK,
                'L' => Code::KeyL,
                'M' => Code::KeyM,
                'N' => Code::KeyN,
                'O' => Code::KeyO,
                'P' => Code::KeyP,
                'Q' => Code::KeyQ,
                'R' => Code::KeyR,
                'S' => Code::KeyS,
                'T' => Code::KeyT,
                'U' => Code::KeyU,
                'V' => Code::KeyV,
                'W' => Code::KeyW,
                'X' => Code::KeyX,
                'Y' => Code::KeyY,
                'Z' => Code::KeyZ,
                _ => return None,
            });
        }
        if c.is_ascii_digit() {
            return Some(match c {
                '0' => Code::Digit0,
                '1' => Code::Digit1,
                '2' => Code::Digit2,
                '3' => Code::Digit3,
                '4' => Code::Digit4,
                '5' => Code::Digit5,
                '6' => Code::Digit6,
                '7' => Code::Digit7,
                '8' => Code::Digit8,
                '9' => Code::Digit9,
                _ => return None,
            });
        }
    }
    Some(match up.as_str() {
        "SPACE" => Code::Space,
        "TAB" => Code::Tab,
        "ENTER" | "RETURN" => Code::Enter,
        "ESC" | "ESCAPE" => Code::Escape,
        "BACKSPACE" => Code::Backspace,
        "DELETE" | "DEL" => Code::Delete,
        "INSERT" | "INS" => Code::Insert,
        "HOME" => Code::Home,
        "END" => Code::End,
        "PAGEUP" => Code::PageUp,
        "PAGEDOWN" => Code::PageDown,
        "UP" => Code::ArrowUp,
        "DOWN" => Code::ArrowDown,
        "LEFT" => Code::ArrowLeft,
        "RIGHT" => Code::ArrowRight,
        "`" | "BACKQUOTE" => Code::Backquote,
        "-" | "MINUS" => Code::Minus,
        "=" | "EQUAL" => Code::Equal,
        "[" | "BRACKETLEFT" => Code::BracketLeft,
        "]" | "BRACKETRIGHT" => Code::BracketRight,
        "\\" | "BACKSLASH" => Code::Backslash,
        ";" | "SEMICOLON" => Code::Semicolon,
        "'" | "QUOTE" => Code::Quote,
        "," | "COMMA" => Code::Comma,
        "." | "PERIOD" => Code::Period,
        "/" | "SLASH" => Code::Slash,
        "F1" => Code::F1,
        "F2" => Code::F2,
        "F3" => Code::F3,
        "F4" => Code::F4,
        "F5" => Code::F5,
        "F6" => Code::F6,
        "F7" => Code::F7,
        "F8" => Code::F8,
        "F9" => Code::F9,
        "F10" => Code::F10,
        "F11" => Code::F11,
        "F12" => Code::F12,
        _ => return None,
    })
}

/// 解析 "Ctrl+Alt+Space" 形式的快捷键；要求至少一个修饰键 + 一个主键
pub fn parse_hotkey(s: &str) -> Option<HotKey> {
    let mut mods = Modifiers::empty();
    let mut code: Option<Code> = None;
    for part in s.split('+').map(|p| p.trim()).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "alt" => mods |= Modifiers::ALT,
            "shift" => mods |= Modifiers::SHIFT,
            "win" | "super" | "meta" => mods |= Modifiers::META,
            other => {
                let c = parse_code(other)?;
                if code.is_some() {
                    return None;
                }
                code = Some(c);
            }
        }
    }
    let code = code?;
    if mods.is_empty() {
        return None;
    }
    Some(HotKey::new(Some(mods), code))
}

pub struct HotkeyManager {
    pub manager: GlobalHotKeyManager,
    pub current: HotKey,
}

pub fn register_hotkey(spec: &str) -> Result<HotkeyManager, String> {
    let hk = parse_hotkey(spec).ok_or_else(|| format!("快捷键格式无效: {spec}"))?;
    let manager = GlobalHotKeyManager::new().map_err(|e| format!("初始化热键失败: {e}"))?;
    manager
        .register(hk)
        .map_err(|e| format!("注册快捷键 {spec} 失败（可能已被其他程序占用）: {e}"))?;
    Ok(HotkeyManager { manager, current: hk })
}

impl HotkeyManager {
    /// 暂停（注销当前热键），用于录制新快捷键期间避免旧热键触发
    pub fn pause(&mut self) {
        let _ = self.manager.unregister(self.current);
    }
    /// 恢复注册当前热键
    pub fn resume(&mut self) {
        let _ = self.manager.register(self.current);
    }
    /// 在已 pause 的状态下设置新快捷键
    pub fn try_set(&mut self, spec: &str) -> Result<(), String> {
        let new_hk = parse_hotkey(spec).ok_or_else(|| "快捷键格式无效（需至少一个修饰键 + 一个主键）".to_string())?;
        if new_hk.id() == self.current.id() {
            self.resume();
            return Ok(());
        }
        self.manager
            .register(new_hk)
            .map_err(|e| format!("注册失败，快捷键可能已被其他程序占用: {e}"))?;
        let _ = self.manager.unregister(self.current);
        self.current = new_hk;
        Ok(())
    }
}

/* ============================ 托盘 ============================ */

pub struct Tray {
    pub icon: TrayIcon,
    pub autostart_item: CheckMenuItem,
}

pub fn app_icon_rgba() -> Vec<u8> {
    tray_icon_rgba()
}

fn tray_icon_rgba() -> Vec<u8> {
    let size = 32usize;
    let mut buf = vec![0u8; size * size * 4];
    let colors: [[u8; 3]; 4] = [[0, 120, 215], [16, 124, 16], [202, 80, 16], [118, 86, 196]];
    let cells = [(2usize, 2usize), (17, 2), (2, 17), (17, 17)];
    for (i, (cx, cy)) in cells.iter().enumerate() {
        let c = colors[i % 4];
        for y in *cy..(*cy + 13).min(size) {
            for x in *cx..(*cx + 13).min(size) {
                let idx = (y * size + x) * 4;
                buf[idx] = c[0];
                buf[idx + 1] = c[1];
                buf[idx + 2] = c[2];
                buf[idx + 3] = 255;
            }
        }
    }
    buf
}

pub fn build_tray(autostart_checked: bool) -> Option<Tray> {
    let menu = Menu::new();
    let show = MenuItem::with_id("show", "显示磁贴面板", true, None);
    let settings = MenuItem::with_id("settings", "设置…", true, None);
    let autostart = CheckMenuItem::with_id("autostart", "开机自启", true, autostart_checked, None);
    let sep = PredefinedMenuItem::separator();
    let quit = MenuItem::with_id("quit", "退出 TileBoard", true, None);
    let _ = menu.append(&show);
    let _ = menu.append(&settings);
    let _ = menu.append(&sep);
    let _ = menu.append(&autostart);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&quit);

    let icon = tray_icon::Icon::from_rgba(tray_icon_rgba(), 32, 32).ok()?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("TileBoard 磁贴面板")
        .with_icon(icon)
        .build()
        .ok()?;
    Some(Tray {
        icon: tray,
        autostart_item: autostart,
    })
}

/// 托盘菜单「显示 / 设置」点击后需要确保面板在前台的截止时间（毫秒时间戳，0 表示无请求）
static TRAY_SHOW_UNTIL_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 启动后台事件线程：全局热键、托盘图标点击；托盘菜单用同步回调（避免菜单刚关闭时被失焦收起抢跑）
pub fn spawn_event_threads(bus: EventBus) {
    // 托盘菜单项被点击时，muda 会同步调用该回调（在主线程内）：
    // 1) 立即在 Win32 层把窗口从屏幕外搬回并置前（不依赖 egui 事件循环被唤醒）；
    // 2) 再把事件写入队列让界面层同步状态并补上正确尺寸/页面。
    let bus_menu = bus.clone();
    MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
        match ev.id.0.as_str() {
            "show" => {
                bus_menu.push(AppEvent::Show);
                request_tray_show(1800);
            }
            "settings" => {
                bus_menu.push(AppEvent::OpenSettings);
                request_tray_show(1800);
            }
            "autostart" => bus_menu.push(AppEvent::ToggleAutostart),
            "quit" => bus_menu.push(AppEvent::Quit),
            _ => {}
        }
    }));
    std::thread::spawn(move || {
        let mut last_focus_try = std::time::Instant::now() - Duration::from_millis(500);
        loop {
            while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
                if ev.state() == HotKeyState::Pressed {
                    bus.push(AppEvent::Toggle);
                }
            }
            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                // 状态栏图标单击 / 双击：立即把面板唤到最前并置于最上层（不做隐藏切换、不再延迟）
                let left_click = match &ev {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } => true,
                    TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => true,
                    _ => false,
                };
                if left_click {
                    bus.push(AppEvent::Show);
                    request_tray_show(1800);
                }
            }

            // 托盘「显示磁贴面板 / 设置」兜底看门狗：即使界面层没及时响应，也保证窗口回到屏幕并取得前台
            let deadline = TRAY_SHOW_UNTIL_MS.load(Ordering::SeqCst);
            if deadline != 0 {
                if now_ms() >= deadline {
                    TRAY_SHOW_UNTIL_MS.store(0, Ordering::SeqCst);
                } else if last_focus_try.elapsed() >= Duration::from_millis(120) {
                    if let Some((x, _, _, _)) = window_rect_physical() {
                        if x <= -8000 {
                            // 仍在屏幕外：重新显示
                            last_focus_try = std::time::Instant::now();
                            show_from_tray();
                        } else if !window_is_foreground() {
                            last_focus_try = std::time::Instant::now();
                            refocus_main_window();
                        } else {
                            TRAY_SHOW_UNTIL_MS.store(0, Ordering::SeqCst);
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    });
}

/// 托盘菜单触发显示：同步把窗口拉回屏幕并置前，启动看门狗重试，并额外投递一条空消息唤醒主线程消息循环
pub fn request_tray_show(hold_ms: u64) {
    TRAY_SHOW_UNTIL_MS.store(now_ms() + hold_ms, Ordering::SeqCst);
    show_from_tray();
    if let Some(hwnd) = window_hwnd() {
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_NULL};
        unsafe {
            let _ = PostMessageW(hwnd, WM_NULL, None, None);
        }
    }
}

/// 把窗口从屏幕外（隐藏态）搬回最近一次可见的位置并显示、置前；可在任意线程调用
pub fn show_from_tray() {
    use windows::Win32::UI::WindowsAndMessaging::{
        IsIconic, SetWindowPos, ShowWindow, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_SHOWNORMAL,
    };
    let Some(hwnd) = window_hwnd() else { return };
    unsafe {
        if let Some((x, _y, _w, _h)) = window_rect_physical() {
            if x <= -8000 {
                let (lx, ly, lw, lh) = LAST_VISIBLE_RECT
                    .lock()
                    .ok()
                    .and_then(|g| *g)
                    .unwrap_or((120, 120, 520, 400));
                let after = if is_pinned() { HWND_TOPMOST } else { HWND_NOTOPMOST };
                let _ = SetWindowPos(
                    hwnd,
                    after,
                    lx,
                    ly,
                    lw.max(120),
                    lh.max(80),
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        }
        force_foreground(hwnd);
    }
}

/* ============================ 单实例 ============================ */

static SECOND_INSTANCE_HANDLES: Mutex<Option<isize>> = Mutex::new(None);
/// 唤醒事件句柄（首个实例创建，第二个实例 SetEvent 触发）
static SHOW_EVENT_HANDLE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// 尝试成为唯一实例。
/// - 返回 true：本进程是唯一实例，已创建唤醒事件（后续用 [`spawn_show_listener`] 监听）
/// - 返回 false：已有实例在运行，已请求它把面板显示并切到前台，调用方应立即退出
pub fn acquire_single_instance() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, OpenEventW, SetEvent, EVENT_MODIFY_STATE};
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

    unsafe {
        let name = wide("Local\\TileBoard_SingleInstance");
        let mutex = match CreateMutexW(None, false, PCWSTR(name.as_ptr())) {
            Ok(h) => h,
            Err(_) => return true, // 互斥体不可用时不阻止启动
        };
        let already = GetLastError() == ERROR_ALREADY_EXISTS;
        if already {
            // 允许已运行实例把窗口切到前台
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let ev_name = wide("Local\\TileBoard_ShowEvent");
            // 首个实例可能刚创建互斥体、事件还没建好，短暂重试
            let mut signaled = false;
            for _ in 0..25 {
                if let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(ev_name.as_ptr())) {
                    if SetEvent(ev).is_ok() {
                        signaled = true;
                    }
                    let _ = CloseHandle(ev);
                    if signaled {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = CloseHandle(mutex);
            if signaled {
                // 新进程通常拥有前台权限，等旧实例把窗口摆回屏幕后再直接激活一次，作为双保险
                activate_existing_window();
            }
            return false;
        }
        let ev_name = wide("Local\\TileBoard_ShowEvent");
        if let Ok(ev) = CreateEventW(None, false, false, PCWSTR(ev_name.as_ptr())) {
            SHOW_EVENT_HANDLE.store(ev.0 as isize, Ordering::SeqCst);
        }
        // 保持 mutex 句柄存活（进程退出自动释放）
        *SECOND_INSTANCE_HANDLES.lock().unwrap() = Some(mutex.0 as isize);
    }
    true
}

/// 等待「再次启动程序」的唤醒事件：收到后让面板显示并切到前台
pub fn spawn_show_listener(bus: &EventBus) {
    use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
    let ev_addr = SHOW_EVENT_HANDLE.load(Ordering::SeqCst);
    if ev_addr == 0 {
        return;
    }
    let bus2 = bus.clone();
    std::thread::spawn(move || loop {
        let h = windows::Win32::Foundation::HANDLE(ev_addr as *mut core::ffi::c_void);
        unsafe {
            let _ = WaitForSingleObject(h, INFINITE);
        }
        bus2.push(AppEvent::Show);
    });
}

/// 把窗口带到前台并激活：依次尝试 SetForegroundWindow、附加前台线程输入、Alt 键解锁，最后 BringWindowToTop
pub fn force_foreground(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP, VK_MENU};
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow, ShowWindow,
        SwitchToThisWindow, SW_RESTORE, SW_SHOW,
    };
    unsafe {
        if GetForegroundWindow() == hwnd {
            return;
        }
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = ShowWindow(hwnd, SW_SHOW);
        if SetForegroundWindow(hwnd).as_bool() {
            let _ = BringWindowToTop(hwnd);
            return;
        }
        // 附加到当前前台线程的输入队列后再抢前台
        let fg = GetForegroundWindow();
        let fg_tid = if fg.0.is_null() { 0 } else { GetWindowThreadProcessId(fg, None) };
        let cur_tid = GetCurrentThreadId();
        if fg_tid != 0 && fg_tid != cur_tid {
            let _ = AttachThreadInput(cur_tid, fg_tid, true);
            let _ = SetForegroundWindow(hwnd);
            let attached_ok = GetForegroundWindow() == hwnd;
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
            if attached_ok {
                let _ = BringWindowToTop(hwnd);
                return;
            }
        }
        // 模拟一次 Alt 键按下/抬起，解除系统对 SetForegroundWindow 的前台锁定
        keybd_event(VK_MENU.0 as u8, 0, Default::default(), 0);
        keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        let _ = SetForegroundWindow(hwnd);
        let _ = BringWindowToTop(hwnd);
        if GetForegroundWindow() == hwnd {
            return;
        }
        // 最后手段：SwitchToThisWindow 即使在前台锁生效时也能把窗口切到前台
        SwitchToThisWindow(hwnd, true);
        let _ = BringWindowToTop(hwnd);
    }
}

/// 第二个实例调用：等旧实例把面板摆回屏幕后，直接激活它的窗口
fn activate_existing_window() {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect};
    for _ in 0..25 {
        if let Some(hwnd) = window_hwnd() {
            unsafe {
                if GetForegroundWindow() == hwnd {
                    return;
                }
                let mut r = RECT::default();
                if GetWindowRect(hwnd, &mut r).is_ok() && r.left > -1000 {
                    force_foreground(hwnd);
                    if GetForegroundWindow() == hwnd {
                        return;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

/* ============================ 窗口显隐（Win32 直接控制） ============================ */

use std::sync::atomic::AtomicIsize;

/// 显示面板前的前台窗口，用于隐藏时归还焦点
static PREV_FOREGROUND: AtomicIsize = AtomicIsize::new(0);

/// 置顶状态（从配置读取，运行时由平台层同步）
static PINNED: AtomicBool = AtomicBool::new(false);

/// 最近一次「屏幕内可见」的窗口物理矩形 (x, y, w, h)；隐藏到屏幕外后用它把窗口搬回
static LAST_VISIBLE_RECT: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);

fn remember_visible_rect(x: i32, y: i32, w: i32, h: i32) {
    if x > -8000 {
        if let Ok(mut g) = LAST_VISIBLE_RECT.lock() {
            *g = Some((x, y, w, h));
        }
    }
}

pub fn is_pinned() -> bool {
    PINNED.load(Ordering::SeqCst)
}

/// 置顶/取消窗口置顶
pub fn set_pinned(on: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };
    PINNED.store(on, Ordering::SeqCst);
    if let Some(hwnd) = window_hwnd() {
        let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

/// 若当前处于置顶状态但窗口丢失了置顶样式，则重新置顶（不抢焦点、不改位置尺寸）
pub fn ensure_pinned() {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_TOPMOST,
    };
    if !is_pinned() {
        return;
    }
    let Some(hwnd) = window_hwnd() else { return };
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOPMOST.0 == 0 {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

pub fn capture_foreground_now() {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.0.is_null() {
            PREV_FOREGROUND.store(fg.0 as isize, Ordering::SeqCst);
        }
    }
}

/// 查找主窗口句柄（窗口标题固定为 "TileBoard"）
pub fn window_hwnd() -> Option<windows::Win32::Foundation::HWND> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    let title = wide("TileBoard");
    unsafe {
        match FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
            Ok(h) if !h.0.is_null() => Some(h),
            _ => None,
        }
    }
}

/// 隐藏主窗口：把焦点归还原窗口，再移到屏幕外
/// （保持窗口 visible 状态，保证隐藏状态下热键仍能唤醒事件循环并完成重绘）
pub fn window_hide() {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, IsWindow, SetForegroundWindow, SetWindowPos, HWND_NOTOPMOST, SWP_NOACTIVATE, SWP_NOSIZE,
    };
    if let Some(hwnd) = window_hwnd() {
        unsafe {
            if GetForegroundWindow() == hwnd {
                let prev = PREV_FOREGROUND.load(Ordering::SeqCst);
                if prev != 0 {
                    let p = HWND(prev as *mut core::ffi::c_void);
                    if IsWindow(p).as_bool() {
                        let _ = SetForegroundWindow(p);
                    }
                }
            }
            let _ = SetWindowPos(hwnd, HWND_NOTOPMOST, -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

/// 物理鼠标左键当前是否按下（用于判断正在从资源管理器拖拽文件）
pub fn mouse_left_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 }
}

/// 主窗口当前是否处于前台
pub fn window_is_foreground() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    match window_hwnd() {
        Some(h) => unsafe { GetForegroundWindow() == h },
        None => false,
    }
}

/// 确保主窗口在前台（不在则尝试激活一次）
pub fn refocus_main_window() {
    if let Some(h) = window_hwnd() {
        if !window_is_foreground() {
            force_foreground(h);
        }
    }
}

/// 把焦点拉回主窗口
pub fn window_refocus() {
    use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_SHOW};
    if let Some(hwnd) = window_hwnd() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

/// 在指定物理像素区域显示并激活窗口
pub fn window_show_at(x: i32, y: i32, w: i32, h: i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, SetWindowPos, ShowWindow, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
        SW_SHOW,
    };
    if let Some(hwnd) = window_hwnd() {
        unsafe {
            let fg = GetForegroundWindow();
            if fg != hwnd && !fg.0.is_null() {
                PREV_FOREGROUND.store(fg.0 as isize, Ordering::SeqCst);
            }
            remember_visible_rect(x, y, w, h);
            let after = if is_pinned() { HWND_TOPMOST } else { HWND_NOTOPMOST };
            let _ = SetWindowPos(hwnd, after, x, y, w.max(100), h.max(80), SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let _ = ShowWindow(hwnd, SW_SHOW);
            force_foreground(hwnd);
        }
    }
}

/// 直接按物理像素设置窗口位置与大小（不改变 Z 序、不抢焦点）
pub fn set_window_rect(x: i32, y: i32, w: i32, h: i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_NOTOPMOST, SWP_NOACTIVATE, SWP_NOZORDER,
    };
    if let Some(hwnd) = window_hwnd() {
        remember_visible_rect(x, y, w, h);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                x,
                y,
                w.max(100),
                h.max(80),
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }
}

/// 物理鼠标光标当前位置（屏幕坐标）
pub fn cursor_pos_physical() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    unsafe {
        let mut p = POINT::default();
        if GetCursorPos(&mut p).is_ok() {
            Some((p.x, p.y))
        } else {
            None
        }
    }
}

/// 主显示器物理分辨率
pub fn screen_size_physical() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// 读取主窗口当前物理像素矩形 (left, top, width, height)
pub fn window_rect_physical() -> Option<(i32, i32, i32, i32)> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let hwnd = window_hwnd()?;
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_ok() {
            Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
        } else {
            None
        }
    }
}

/* ============================ 文件对话框父窗口 ============================ */

/// 把主窗口句柄包装成 rfd 所需的 HasWindowHandle + HasDisplayHandle，
/// 让系统文件对话框成为主窗口的附属窗口（关闭后焦点自动回到主窗口）
pub struct ParentWindow(pub isize);

impl raw_window_handle::HasWindowHandle for ParentWindow {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let hwnd = std::num::NonZeroIsize::new(self.0).ok_or(raw_window_handle::HandleError::Unavailable)?;
        let mut h = raw_window_handle::Win32WindowHandle::new(hwnd);
        h.hinstance = None;
        Ok(unsafe {
            raw_window_handle::WindowHandle::borrow_raw(raw_window_handle::RawWindowHandle::Win32(h))
        })
    }
}

impl raw_window_handle::HasDisplayHandle for ParentWindow {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        let h = raw_window_handle::WindowsDisplayHandle::new();
        Ok(unsafe {
            raw_window_handle::DisplayHandle::borrow_raw(raw_window_handle::RawDisplayHandle::Windows(h))
        })
    }
}

pub fn parent_window() -> ParentWindow {
    ParentWindow(window_hwnd().map(|h| h.0 as isize).unwrap_or(0))
}

/* ============================ 启动 / 打开位置 ============================ */

pub fn shell_open(target: &str, args: &str) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    // UWP / 商店应用：通过 explorer 激活 shell:AppsFolder\<AUMID>（ShellExecute 对 AppsFolder 支持不稳定）
    if let Some(aumid) = crate::icons::uwp_aumid(target) {
        let spec = format!("shell:AppsFolder\\{aumid}");
        return std::process::Command::new("explorer")
            .arg(&spec)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("启动商店应用失败: {e}"));
    }
    let verb = wide("open");
    let file = wide(target);
    let params = wide(args);
    unsafe {
        let r = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            if args.trim().is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(params.as_ptr())
            },
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        let code = r.0 as isize;
        if code > 32 {
            Ok(())
        } else {
            Err(format!("启动失败（错误码 {code}）"))
        }
    }
}

pub fn open_file_location(path: &str) -> Result<(), String> {
    if crate::icons::uwp_aumid(path).is_some() {
        return std::process::Command::new("explorer")
            .arg("shell:AppsFolder")
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("无法打开应用列表: {e}"));
    }
    let p = std::path::Path::new(path);
    let res = if p.is_dir() {
        std::process::Command::new("explorer").arg(path).spawn()
    } else {
        std::process::Command::new("explorer")
            .arg(format!("/select,\"{}\"", path))
            .spawn()
    };
    res.map(|_| ()).map_err(|e| format!("无法打开资源管理器: {e}"))
}

/// 列出开始菜单里的 UWP / 商店应用（名称, AUMID），通过系统自带 Get-StartApps 获取
pub fn list_uwp_apps() -> Result<Vec<(String, String)>, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | ConvertTo-Json -Compress";
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("无法调用 PowerShell: {e}"))?;
    if !out.status.success() {
        return Err("读取开始菜单应用列表失败".into());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let text = text.trim().trim_start_matches('\u{feff}');
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("解析应用列表失败: {e}"))?;
    let items: Vec<&serde_json::Value> = match &v {
        serde_json::Value::Array(a) => a.iter().collect(),
        serde_json::Value::Object(_) => vec![&v],
        _ => Vec::new(),
    };
    let mut apps: Vec<(String, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for it in items {
        let name = it.get("Name").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        let app_id = it.get("AppID").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        if name.is_empty() || app_id.is_empty() {
            continue;
        }
        // UWP AUMID 形如 PackageFamilyName!AppId；普通 Win32 路径不含 '!'
        if !app_id.contains('!') || app_id.contains('\\') || app_id.contains('/') {
            continue;
        }
        if seen.insert(app_id.clone()) {
            apps.push((name, app_id));
        }
    }
    apps.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    Ok(apps)
}

/// 用于前端判断 URL 是否带协议
pub fn normalize_url(input: &str) -> String {
    let t = input.trim();
    if t.is_empty() {
        return String::new();
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file://") || lower.starts_with("mailto:") {
        t.to_string()
    } else if lower.contains("://") || lower.starts_with("shell:") {
        t.to_string()
    } else {
        format!("https://{t}")
    }
}

/* ============================ 全局动画时钟（给动画用） ============================ */

pub fn now_secs() -> f64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    let s = START.get_or_init(std::time::Instant::now);
    s.elapsed().as_secs_f64()
}

/// 进程是否正在退出（防止托盘退出后线程继续）
pub static QUITTING: AtomicBool = AtomicBool::new(false);
pub fn set_quitting() {
    QUITTING.store(true, Ordering::SeqCst);
}
