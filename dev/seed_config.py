"""开发用：生成一份包含各类磁贴的种子配置，用于界面自测。"""
import json
import os
import sys
import time
import uuid

out = sys.argv[1] if len(sys.argv) > 1 else r"D:/ProgramData/WorkBuddy/2026-12-25-16-43-43/tileboard/target/debug/Data/config.json"


def app(path, title, col, row, size="medium", color="", args=""):
    return {
        "id": str(uuid.uuid4()),
        "title": title,
        "kind": {"kind": "app", "path": path, "args": args},
        "size": size,
        "col": col,
        "row": row,
        "color": color,
        "icon": None,
    }


def url(u, title, col, row, size="medium", color=""):
    return {
        "id": str(uuid.uuid4()),
        "title": title,
        "kind": {"kind": "url", "url": u},
        "size": size,
        "col": col,
        "row": row,
        "color": color,
        "icon": None,
    }


def folder(title, children, col, row, size="medium", color=""):
    return {
        "id": str(uuid.uuid4()),
        "title": title,
        "kind": {"kind": "folder", "children": children},
        "size": size,
        "col": col,
        "row": row,
        "color": color,
        "icon": None,
    }


def clock(col, row, size="medium", color="#0078d7"):
    return {
        "id": str(uuid.uuid4()),
        "title": "时钟",
        "kind": {"kind": "clock"},
        "size": size,
        "col": col,
        "row": row,
        "color": color,
        "icon": None,
    }


def todo(col, row, size="medium", color="#006b5f"):
    return {
        "id": str(uuid.uuid4()),
        "title": "待办事项",
        "kind": {"kind": "todo"},
        "size": size,
        "col": col,
        "row": row,
        "color": color,
        "icon": None,
    }


SYS = r"C:\Windows\System32"
children = [
    app(SYS + r"\cmd.exe", "命令提示符", 0, 0),
    app(r"C:\Windows\explorer.exe", "资源管理器", 0, 0),
    app(r"C:\Windows\notepad.exe", "记事本", 0, 0),
]

tiles = [
    app(SYS + r"\notepad.exe", "记事本", 0, 0, color="#0078d7"),
    app(SYS + r"\mspaint.exe", "画图", 2, 0),
    app(r"C:\Windows\explorer.exe", "资源管理器", 4, 0),
    url("https://www.bing.com", "必应", 0, 2, color="#008272"),
    folder("系统工具", children, 2, 2, color="#5d5a58"),
    clock(4, 2),
    todo(0, 4),
    app(SYS + r"\notepad.exe", "记事本（宽磁贴）", 2, 4, size="wide", color="#8764b8"),
    clock(0, 6, size="large", color="#ca5010"),
]

todos = [
    {"id": str(uuid.uuid4()), "text": "整理本周工作计划", "done": False, "created_at": int(time.time())},
    {"id": str(uuid.uuid4()), "text": "回复邮件", "done": False, "created_at": int(time.time())},
    {"id": str(uuid.uuid4()), "text": "已完成的事项示例", "done": True, "created_at": int(time.time())},
]

data = {
    "version": 1,
    "settings": {
        "hotkey": "Ctrl+Alt+Space",
        "theme": "dark",
        "accent": "#2b7de9",
        "opacity": 0.92,
        "columns": 6,
        "gap": 8.0,
        "radius": 6.0,
        "close_on_blur": True,
        "autostart": False,
        "animations": True,
    },
    "tiles": tiles,
    "todos": todos,
}

os.makedirs(os.path.dirname(out), exist_ok=True)
with open(out, "w", encoding="utf-8") as f:
    json.dump(data, f, ensure_ascii=False, indent=2)
print("seed written:", out)
