"""开发用：生成一份包含自定义尺寸磁贴的配置，用于验证自由缩放。"""
import json
import os
import sys
import uuid

out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "target", "debug", "Data", "config.json"
)


def mk(kind, title, col, row, size, color=""):
    return {
        "id": str(uuid.uuid4()),
        "title": title,
        "kind": kind,
        "size": size,
        "col": col,
        "row": row,
        "color": color,
        "icon": None,
    }


def app(path, title, col, row, size, color=""):
    return mk({"kind": "app", "path": path, "args": ""}, title, col, row, size, color)


def url(u, title, col, row, size, color=""):
    return mk({"kind": "url", "url": u}, title, col, row, size, color)


cfg = {
    "version": 1,
    "settings": {},
    "tiles": [
        app(r"C:\Windows\System32\notepad.exe", "记事本", 0, 0, {"w": 3, "h": 1}),
        app(r"C:\Windows\System32\calc.exe", "计算器", 3, 0, {"w": 1, "h": 3}),
        mk({"kind": "folder", "children": [
            url("https://www.bing.com", "必应", 0, 0, "small"),
            url("https://www.bilibili.com", "哔哩哔哩", 0, 0, "small"),
            url("https://github.com", "GitHub", 0, 0, "small"),
            url("https://www.zhihu.com", "知乎", 0, 0, "small"),
        ]}, "工具", 4, 0, {"w": 2, "h": 2}, "#8764b8"),
        mk({"kind": "clock"}, "时钟", 0, 1, {"w": 3, "h": 2}, "#0078d7"),
        mk({"kind": "todo"}, "待办", 4, 2, {"w": 2, "h": 1}, "#008272"),
        url("https://www.baidu.com", "百度", 4, 3, {"w": 2, "h": 1}, "#d13438"),
    ],
    "todos": [
        {"id": str(uuid.uuid4()), "text": "验证自由缩放", "done": False, "created_at": 0},
        {"id": str(uuid.uuid4()), "text": "更新文档", "done": True, "created_at": 0},
    ],
}
os.makedirs(os.path.dirname(out), exist_ok=True)
with open(out, "w", encoding="utf-8") as f:
    json.dump(cfg, f, ensure_ascii=False, indent=2)
print("seeded", out)
