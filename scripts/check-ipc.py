#!/usr/bin/env python3
"""IPC 契约检查：前端调用的命令 / 监听的事件，后端真的存在吗？

只看名字，不解析类型：

- 前端 `invoke("name")` 必须在 Rust 里有对应的 `#[tauri::command]`；
- Rust 命令必须注册进 `generate_handler!`（漏了只会在运行时炸）；
- 前端 `listen("event")` 必须在 Rust 里真的 `emit` 过。

退出码：0 = 通过，1 = 有对不上的地方（输出逐条列出）。
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UI = ROOT / "ui" / "src"
RUST = ROOT / "src-tauri" / "src"
LIB_RS = ROOT / "src-tauri" / "src" / "lib.rs"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def rust_commands() -> set[str]:
    """带 #[tauri::command] 的函数名。"""
    names: set[str] = set()
    pattern = re.compile(
        r"#\[tauri::command[^\]]*\]\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)"
    )
    for path in RUST.rglob("*.rs"):
        names.update(pattern.findall(read(path)))
    return names


def registered_commands() -> set[str]:
    """generate_handler! 里注册的名字（取最后一段）。"""
    text = read(LIB_RS)
    block = re.search(r"generate_handler!\s*\[(.*?)\]\s*\)", text, re.S)
    if not block:
        return set()
    names: set[str] = set()
    for entry in block.group(1).split(","):
        entry = entry.strip()
        if not entry:
            continue
        names.add(entry.split("::")[-1])
    return names


def ui_calls(pattern: str) -> dict[str, set[str]]:
    """前端里出现的调用 / 监听，按名字归到文件集合。"""
    found: dict[str, set[str]] = {}
    regex = re.compile(pattern)
    for path in UI.rglob("*.ts*"):
        for name in regex.findall(read(path)):
            found.setdefault(name, set()).add(str(path.relative_to(ROOT)))
    return found


def rust_events() -> set[str]:
    """Rust 侧 emit 的名字 + *_EVENT 常量。"""
    names: set[str] = set()
    emit = re.compile(r'emit(?:_to)?\(\s*"([^"]+)"')
    const = re.compile(r'const\s+\w+_EVENT:\s*&str\s*=\s*"([^"]+)"')
    for path in RUST.rglob("*.rs"):
        text = read(path)
        names.update(emit.findall(text))
        names.update(const.findall(text))
    return names


def report(title: str, problems: list[str]) -> None:
    if not problems:
        print(f"OK  {title}")
        return
    print(f"FAIL  {title}")
    for line in problems:
        print(f"      {line}")


def main() -> int:
    # Windows 控制台默认 GBK：强制 UTF-8，中文提示才不会变成乱码
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    commands = rust_commands()
    registered = registered_commands()
    invoked = ui_calls(r'invoke(?:<[^>]*>)?\(\s*"([a-z0-9_]+)"')
    listened = ui_calls(r'listen(?:<[^>]*>)?\(\s*"([^"]+)"')
    emitted = rust_events()

    failed = False

    missing = sorted(set(invoked) - commands)
    report(
        f"前端 invoke 的命令都存在于 Rust（{len(invoked)} 个）",
        [f"{name}（{', '.join(sorted(invoked[name]))}）" for name in missing],
    )
    failed |= bool(missing)

    unregistered = sorted(commands - registered)
    report(
        f"Rust 命令都注册进了 generate_handler（{len(commands)} 个）",
        unregistered,
    )
    failed |= bool(unregistered)

    unheard = sorted(set(listened) - emitted)
    report(
        f"前端监听的事件后端都会发（{len(listened)} 个）",
        [f"{name}（{', '.join(sorted(listened[name]))}）" for name in unheard],
    )
    failed |= bool(unheard)

    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
