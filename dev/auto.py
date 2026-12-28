"""开发用：通过 Win32 API 模拟鼠标/键盘，辅助自测 TileBoard。
用法: python auto.py <command> [args...]
坐标以窗口内逻辑像素（egui points）给出，自动按 DPI 缩放。
"""
import ctypes
import ctypes.wintypes as wt
import json
import sys
import time

user32 = ctypes.windll.user32

# 高 DPI 感知，保证坐标与物理像素一致
try:
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception:
    pass


def find_window():
    hwnd = user32.FindWindowW(None, "TileBoard")
    if not hwnd:
        raise SystemExit("TileBoard window not found")
    return hwnd


def win_rect():
    hwnd = find_window()
    r = wt.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom


SCALE = 1.25  # 125% DPI；将通过 --scale 覆盖
ORIGIN = (0, 0)


def to_phys(lx, ly):
    ox, oy = ORIGIN
    return int(round(ox + lx * SCALE)), int(round(oy + ly * SCALE))


def move(lx, ly):
    x, y = to_phys(lx, ly)
    user32.SetCursorPos(x, y)
    time.sleep(0.03)


def click(lx, ly, button="left"):
    move(lx, ly)
    time.sleep(0.08)
    if button == "left":
        user32.mouse_event(0x0002, 0, 0, 0, 0)
        time.sleep(0.05)
        user32.mouse_event(0x0004, 0, 0, 0, 0)
    elif button == "right":
        user32.mouse_event(0x0008, 0, 0, 0, 0)
        time.sleep(0.05)
        user32.mouse_event(0x0010, 0, 0, 0, 0)
    time.sleep(0.15)


def drag(p1, p2, steps=18, hold=0.12):
    move(*p1)
    time.sleep(hold)
    user32.mouse_event(0x0002, 0, 0, 0, 0)
    time.sleep(0.12)
    x1, y1 = to_phys(*p1)
    x2, y2 = to_phys(*p2)
    for i in range(1, steps + 1):
        t = i / steps
        # ease
        x = int(x1 + (x2 - x1) * t)
        y = int(y1 + (y2 - y1) * t)
        user32.SetCursorPos(x, y)
        time.sleep(0.02)
    time.sleep(0.15)
    user32.mouse_event(0x0004, 0, 0, 0, 0)
    time.sleep(0.35)


def key(vk, down=True):
    user32.keybd_event(vk, 0, 0 if down else 2, 0)


def hotkey(ctrl=True, alt=True, shift=False, vk=0x20):
    mods = []
    if ctrl:
        mods.append(0x11)
    if alt:
        mods.append(0x12)
    if shift:
        mods.append(0x10)
    for m in mods:
        key(m, True)
        time.sleep(0.03)
    key(vk, True)
    time.sleep(0.05)
    key(vk, False)
    for m in reversed(mods):
        key(m, False)
    time.sleep(0.35)


def is_visible():
    hwnd = find_window()
    return bool(user32.IsWindowVisible(hwnd))


# ---- Unicode 文本输入（SendInput） ----
ULONG_PTR = ctypes.c_size_t


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", wt.WORD),
        ("wScan", wt.WORD),
        ("dwFlags", wt.DWORD),
        ("time", wt.DWORD),
        ("dwExtraInfo", ULONG_PTR),
    ]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", wt.LONG),
        ("dy", wt.LONG),
        ("mouseData", wt.DWORD),
        ("dwFlags", wt.DWORD),
        ("time", wt.DWORD),
        ("dwExtraInfo", ULONG_PTR),
    ]


class _INPUTUNION(ctypes.Union):
    _fields_ = [("ki", KEYBDINPUT), ("mi", MOUSEINPUT)]


class INPUT(ctypes.Structure):
    _anonymous_ = ("u",)
    _fields_ = [("type", wt.DWORD), ("u", _INPUTUNION)]


def type_text(s):
    for ch in s:
        for flag in (0x0004, 0x0004 | 0x0002):  # KEYEVENTF_UNICODE, +KEYUP
            inp = INPUT(type=1)
            inp.ki = KEYBDINPUT(0, ord(ch), flag, 0, 0)
            user32.SendInput(1, ctypes.byref(inp), ctypes.sizeof(INPUT))
            time.sleep(0.015)
    time.sleep(0.1)


def press_vk(vk):
    key(vk, True)
    time.sleep(0.04)
    key(vk, False)
    time.sleep(0.1)


def main():
    global SCALE, ORIGIN
    args = sys.argv[1:]
    if not args:
        print(__doc__)
        return
    hwnd = find_window()
    l, t, r, b = win_rect()
    ORIGIN = (l, t)
    print(f"window rect=({l},{t})-({r},{b}) size=({r-l}x{b-t})")
    if "--scale" in args:
        i = args.index("--scale")
        SCALE = float(args[i + 1])
        args = args[:i] + args[i + 2:]
    print(f"scale={SCALE} origin={ORIGIN}")
    cmd = args[0]
    if cmd == "click":
        click(float(args[1]), float(args[2]), args[3] if len(args) > 3 else "left")
    elif cmd == "rclick":
        click(float(args[1]), float(args[2]), "right")
    elif cmd == "move":
        move(float(args[1]), float(args[2]))
    elif cmd == "drag":
        drag((float(args[1]), float(args[2])), (float(args[3]), float(args[4])))
    elif cmd == "hotkey":
        hotkey()
    elif cmd == "visible":
        print("visible =", is_visible())
    elif cmd == "type":
        type_text(args[1])
    elif cmd == "vk":
        press_vk(int(args[1], 0))
    elif cmd == "seq":
        for step in json.loads(args[1]):
            if step[0] == "click":
                click(step[1], step[2], step[3] if len(step) > 3 else "left")
            elif step[0] == "rclick":
                click(step[1], step[2], "right")
            elif step[0] == "move":
                move(step[1], step[2])
            elif step[0] == "drag":
                drag((step[1], step[2]), (step[3], step[4]))
            elif step[0] == "wait":
                time.sleep(step[1])
            elif step[0] == "hotkey":
                hotkey()
            elif step[0] == "key":
                key(step[1])
            elif step[0] == "type":
                type_text(step[1])
            elif step[0] == "vk":
                press_vk(int(step[1], 0))
    time.sleep(0.1)


if __name__ == "__main__":
    main()
