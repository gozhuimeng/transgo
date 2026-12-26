#!/usr/bin/env python3
"""生成 transgo 发布辅助文件：字体包、逐文件校验、SHA256SUMS、双变体更新清单与中英双语 Release Notes（中文在前，后附英文译文）。

用法：
  python3 scripts/generate_release_assets.py --dist-dir dist/release --version 0.1.3 [--allow-missing]
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import sys
import zipfile
from pathlib import Path


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dist-dir", default="dist/release")
    ap.add_argument("--version", required=True)
    ap.add_argument("--tag", default="")
    ap.add_argument("--repo", default="gozhuimeng/transgo")
    ap.add_argument("--font-source", default="crates/transgo-gui/assets/embedded-font.otf")
    ap.add_argument("--font-license", default="crates/transgo-gui/assets/OFL.txt")
    ap.add_argument("--allow-missing", action="store_true")
    args = ap.parse_args()

    version = args.version.lstrip("v")
    tag = args.tag or f"v{version}"
    dist = Path(args.dist_dir)
    dist.mkdir(parents=True, exist_ok=True)

    # 字体包（可选下载，标准版用户可手动指定该文件）
    font_zip_name = f"transgo-v{version}-font-pack-noto-sans-sc.zip"
    font_src = Path(args.font_source)
    font_license = Path(args.font_license)
    if font_src.exists():
        if not font_license.exists():
            print(f"missing font license: {font_license}", file=sys.stderr)
            return 1
        font_zip = dist / font_zip_name
        with zipfile.ZipFile(font_zip, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
            src_info = zipfile.ZipInfo("NotoSansSC-Regular-Subset.otf", date_time=(2026, 1, 1, 0, 0, 0))
            src_info.compress_type = zipfile.ZIP_DEFLATED
            zf.writestr(src_info, font_src.read_bytes())
            lic_info = zipfile.ZipInfo("OFL.txt", date_time=(2026, 1, 1, 0, 0, 0))
            lic_info.compress_type = zipfile.ZIP_DEFLATED
            zf.writestr(lic_info, font_license.read_bytes())

    required_names = [
        f"transgo-v{version}-windows-x64-standard-setup.exe",
        f"transgo-v{version}-windows-x64-standard-portable.zip",
        f"transgo-v{version}-windows-x64-embedded-font-setup.exe",
        f"transgo-v{version}-windows-x64-embedded-font-portable.zip",
        f"transgo-v{version}-linux-x64-standard.tar.gz",
        f"transgo-v{version}-linux-x64-embedded-font.tar.gz",
    ]
    optional_font_name = font_zip_name
    all_names = required_names + [optional_font_name]

    missing = [n for n in required_names if not (dist / n).is_file()]
    if missing and not args.allow_missing:
        print("missing release assets:", ", ".join(missing), file=sys.stderr)
        return 1

    present: dict[str, dict[str, object]] = {}
    for name in all_names:
        path = dist / name
        if not path.is_file():
            continue
        digest = sha256_file(path)
        size = path.stat().st_size
        present[name] = {"name": name, "path": path, "sha256": digest, "size": size}
        (dist / f"{name}.sha256").write_text(f"{digest}  {name}\n", encoding="utf-8")

    def asset_url(name: str) -> str:
        return f"https://github.com/{args.repo}/releases/download/{tag}/{name}"

    def manifest_asset(name: str) -> dict[str, object] | None:
        info = present.get(name)
        if info is None:
            return None
        return {"url": asset_url(name), "size": int(info["size"]), "sha256": info["sha256"]}

    def write_manifest(variant: str) -> None:
        platforms: dict[str, object] = {}
        win_installer = manifest_asset(f"transgo-v{version}-windows-x64-{variant}-setup.exe")
        win_portable = manifest_asset(f"transgo-v{version}-windows-x64-{variant}-portable.zip")
        if win_installer or win_portable:
            win: dict[str, object] = {}
            if win_installer:
                win["installer"] = win_installer
            if win_portable:
                win["portable"] = win_portable
            platforms["windows-x64"] = win
        linux_bin = manifest_asset(f"transgo-v{version}-linux-x64-{variant}.tar.gz")
        if linux_bin:
            platforms["linux-x64"] = {"binary": linux_bin}
        manifest = {
            "version": version,
            "published_at": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "notes_url": f"https://github.com/{args.repo}/releases/tag/{tag}",
            "platforms": platforms,
        }
        filename = "update-manifest.json" if variant == "standard" else "update-manifest-embedded-font.json"
        (dist / filename).write_text(
            json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )

    write_manifest("standard")
    write_manifest("embedded-font")

    sums_lines = [f"{present[n]['sha256']}  {n}" for n in sorted(present)]
    (dist / "SHA256SUMS.txt").write_text("\n".join(sums_lines) + ("\n" if sums_lines else ""), encoding="utf-8")

    # Release Notes：先中文，再附完整英文译文
    def fmt_size(size: int) -> str:
        return f"{size / 1_048_576:.2f} MB"

    labels_zh = {
        "windows-x64-standard-setup.exe": "Windows 安装包（标准版）",
        "windows-x64-standard-portable.zip": "Windows 便携 zip（标准版）",
        "windows-x64-embedded-font-setup.exe": "Windows 安装包（内嵌字体版）",
        "windows-x64-embedded-font-portable.zip": "Windows 便携 zip（内嵌字体版）",
        "linux-x64-standard.tar.gz": "Linux x64 发行包（标准版）",
        "linux-x64-embedded-font.tar.gz": "Linux x64 发行包（内嵌字体版）",
    }
    labels_en = {
        "windows-x64-standard-setup.exe": "Windows installer (Standard)",
        "windows-x64-standard-portable.zip": "Windows portable zip (Standard)",
        "windows-x64-embedded-font-setup.exe": "Windows installer (Embedded Font)",
        "windows-x64-embedded-font-portable.zip": "Windows portable zip (Embedded Font)",
        "linux-x64-standard.tar.gz": "Linux x64 package (Standard)",
        "linux-x64-embedded-font.tar.gz": "Linux x64 package (Embedded Font)",
    }

    def make_asset_table(labels: dict[str, str], fallback: str) -> str:
        rows = []
        for name in sorted(present):
            info = present[name]
            suffix = name.replace(f"transgo-v{version}-", "")
            label = labels.get(suffix, fallback)
            rows.append(f"| {label} | `{name}` | {fmt_size(int(info['size']))} |")
        return "\n".join(rows)

    asset_table_zh = make_asset_table(labels_zh, "可选字体包（Noto Sans SC 子集，OFL）")
    asset_table_en = make_asset_table(labels_en, "Optional font pack (Noto Sans SC subset, OFL)")

    notes_zh = f"""# transgo v{version}

> 轻量、快速的跨平台翻译工具（Windows x64 / Linux x64）。GUI 优先，保留管道友好的 CLI；配置、API Key 与历史记录仅保存在本机。

## 发布物

| 说明 | 文件 | 大小 |
|---|---|---:|
{asset_table_zh}

- 校验文件：`SHA256SUMS.txt` 与各产物同名 `.sha256` 文件。
- 更新清单（供应用内手动检查更新）：`update-manifest.json`（标准版）、`update-manifest-embedded-font.json`（内嵌字体版）。

## 安装与使用

### Windows 10/11 x64

- **安装版**：运行 `transgo-v{version}-windows-x64-*-setup.exe`，按用户安装到 `%LOCALAPPDATA%\\Programs\\transgo`（无需管理员权限），自动创建开始菜单快捷方式与卸载项，并可在安装完成页启动。安装向导支持简体中文 / English：默认跟随系统语言，并在开始时显示语言选择。
- **便携版**：解压 `*-portable.zip` 后直接运行 `transgo-gui.exe`；配置与历史记录仍保存在 `%APPDATA%\\transgo\\`，解压替换目录即可保留设置。
- **命令行**：使用前请将安装目录（或便携版解压目录）添加到用户 `PATH` 环境变量，然后运行 `transgo "你好"`。
- **托盘与快捷键**：关闭窗口默认最小化到托盘；`Ctrl+Alt+T` 唤出/收起窗口，`Ctrl+Alt+V` 唤出、粘贴并翻译剪贴板（可在设置中修改或清空）。托盘菜单可退出、切换开机自启。
- **自启动**：安装版默认开启，便携版默认关闭；开启后通过 `HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run` 下的 `transgo` 项管理，关闭开关或卸载时移除。

### Linux x64

- 解压对应 `tar.gz`，确保 `transgo` 与 `transgo-gui` 位于同一目录并加入 `PATH`（或直接使用 `./transgo`）。
- 按需启动、无常驻托盘、不监听全局按键。桌面快捷键示例（Hyprland）：
  - `bind = SUPER, T, exec, transgo gui`（唤出窗口）
  - `bind = SUPER, V, exec, transgo gui --clip`（读取剪贴板并翻译）
  - X11 桌面在系统设置 → 键盘快捷键中绑定相同命令。
- 配置位于 `${{XDG_CONFIG_HOME:-~/.config}}/transgo/config.toml`（支持 `TRANSGO_CONFIG` 覆盖路径），历史位于 `${{XDG_DATA_HOME:-~/.local/share}}/transgo/history.db`。

### 字体变体

- **标准版**：不内嵌中文字体；启动时仅尝试固定候选路径（Windows 微软雅黑/黑体/宋体，Linux Noto Sans CJK/文泉驿等），不做系统全量扫描；缺失时可在「设置 → 外观与字体」指定自备字体文件，或使用单独发布的字体包 `transgo-v{version}-font-pack-noto-sans-sc.zip`。
- **内嵌字体版**：内嵌 Noto Sans CJK SC 精简子集（GB2312 常用汉字 + 标点/拉丁/假名等，OFL 许可），开箱即用；压缩包与安装目录内附 `OFL.txt`，再分发时请保留该许可文件。

## 从旧版本升级

- **Windows 安装版**：运行新版安装包覆盖安装，配置与历史保留。
- **Windows 便携版**：退出旧版本后解压替换原目录，配置与历史保留。
- **Linux**：解压替换旧目录中的 `transgo` 与 `transgo-gui`。

应用不会自动下载或静默安装更新；请在「设置 → 关于 → 检查版本更新」中手动检查，并仅通过本页提供的发布物下载。

## 隐私与安全

- 不做账号系统、云同步、遥测；除手动检查更新外不发起后台网络请求。
- API Key 保存在本地 `config.toml`（Unix 权限自动收紧为 600），界面不回显已保存 Key，请勿分享或提交配置文件。
- 历史记录保存在本地 SQLite，可在设置中关闭、清空或按天数/条数清理。
"""

    notes_en = f"""# transgo v{version}

> Lightweight, fast cross-platform translation tool for Windows x64 / Linux x64. GUI first with a pipe-friendly CLI; configuration, API keys and history stay on your machine.

## Release Assets

| Description | File | Size |
|---|---|---:|
{asset_table_en}

- Checksums: `SHA256SUMS.txt` and a matching `.sha256` file for every asset.
- Update manifests (for the in-app manual update check): `update-manifest.json` (Standard) and `update-manifest-embedded-font.json` (Embedded Font).

## Installation and Usage

### Windows 10/11 x64

- **Installer**: run `transgo-v{version}-windows-x64-*-setup.exe`. It installs per user into `%LOCALAPPDATA%\\Programs\\transgo` (no administrator rights required), creates Start Menu shortcuts and an uninstall entry, and offers to launch transgo on the finish page. The installer wizard supports Simplified Chinese / English: it follows the system language by default and shows a language chooser at startup.
- **Portable**: extract `*-portable.zip` and run `transgo-gui.exe`. Configuration and history remain in `%APPDATA%\\transgo\\`, so extracting a new version over the folder keeps your settings.
- **CLI**: add the install directory (or the portable extraction directory) to your user `PATH` environment variable, then run `transgo "Hello"` in a new terminal.
- **Tray and hotkeys**: closing the window minimizes it to the tray by default. `Ctrl+Alt+T` shows/hides the window; `Ctrl+Alt+V` shows it, pastes the clipboard and translates it (both can be changed or cleared in Settings). The tray menu can quit the app and toggle launch at startup.
- **Autostart**: enabled by default for the installed build and disabled by default for the portable build; when enabled it is managed through the `transgo` value under `HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run`, and turning the setting off or uninstalling removes it.

### Linux x64

- Extract the matching `tar.gz` and keep `transgo` and `transgo-gui` in the same directory on your `PATH` (or run `./transgo` directly).
- Linux builds start on demand, have no resident tray and do not listen for global keys. Example desktop bindings (Hyprland):
  - `bind = SUPER, T, exec, transgo gui` (summon the window)
  - `bind = SUPER, V, exec, transgo gui --clip` (read the clipboard and translate)
  - On X11 desktops, bind the same commands in your desktop keyboard settings.
- Configuration lives at `${{XDG_CONFIG_HOME:-~/.config}}/transgo/config.toml` (`TRANSGO_CONFIG` can override the path); history lives at `${{XDG_DATA_HOME:-~/.local/share}}/transgo/history.db`.

### Font Variants

- **Standard**: no embedded Chinese font. At startup only fixed candidate paths are tried (Microsoft YaHei/SimHei/SimSun on Windows; Noto Sans CJK/WenQuanYi on Linux) with no full system font scan. If no font is found, choose a custom font file in Settings → Appearance & Fonts or use the separately published `transgo-v{version}-font-pack-noto-sans-sc.zip`.
- **Embedded Font**: bundles a compact Noto Sans CJK SC subset (GB2312 common Hanzi plus punctuation/Latin/kana, OFL licensed) so Chinese works out of the box. The archive and install directory include `OFL.txt`; keep that license file when redistributing.

## Upgrading

- **Windows installer**: run the new installer over the existing installation; settings and history are preserved.
- **Windows portable**: quit the old version, then extract the new zip over the existing folder; settings and history are preserved.
- **Linux**: extract and replace `transgo` and `transgo-gui` in the existing folder.

transgo never downloads or installs updates automatically. Use Settings → About → Check for updates to check manually, and download only from the assets on this release page.

## Privacy and Security

- No account system, cloud sync or telemetry; no background network requests other than the manual update check.
- API keys are stored in the local `config.toml` (Unix permissions are tightened to 600). Saved keys are never shown in the UI; do not share or commit your config file.
- History is stored in a local SQLite database and can be disabled, cleared, or pruned by age/count in Settings.
"""

    notes = notes_zh + "\n---\n\n" + notes_en
    (dist / "RELEASE_NOTES.md").write_text(notes, encoding="utf-8")

    print(f"generated manifests, checksums, font pack and RELEASE_NOTES.md in {dist}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
