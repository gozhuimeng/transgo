# M5 开发记录：打包与发布

> 完成时间：2026-12-20  
> 范围：内嵌字体子集与字体包、Linux 独立发行包、Windows NSIS 安装包与便携 zip、双字体变体发布脚本、校验文件与双变体更新清单、CI/Release 工作流、中文 README/CLI/故障排查文档。  
> 本地环境：WSL2 + Linux x86_64（glibc），Rust stable；Windows 使用 LLVM-MinGW UCRT 交叉编译验证，未在 Windows 实机运行；GitHub Actions 工作流尚未在远端实际触发。

---

## 1. 新增资产与脚本

| 路径 | 说明 |
|---|---|
| `crates/transgo-gui/assets/embedded-font.otf` | 从系统 Noto Sans CJK SC（TTC face 索引 2）用 `pyftsubset` 子集化的字体（约 3.74MB）：ASCII/Latin-1、常用标点符号与箭头、GB2312 全部汉字（6763）、平假名/片假名、项目界面与文档出现字符（含 `한국어` 所需谚文）及韩文字母区。`--features embedded-font` 时编译进 GUI；同时作为可选字体包来源。 |
| `crates/transgo-gui/assets/OFL.txt` | Noto Sans CJK SC 版权声明与 SIL Open Font License 1.1 完整文本。内嵌字体版压缩包与可选字体包 zip 内均附带。 |
| `crates/transgo-gui/assets/README.md` | 字体子集来源、字符范围、生成命令与许可说明。 |
| `packaging/windows/installer.nsi` | NSIS 安装脚本（Unicode，MUI2；含英语/简体中文语言选择对话框 `MUI_LANGDLL_DISPLAY`）：按用户安装到 `%LOCALAPPDATA%\Programs\transgo`，无需管理员权限；复制 `transgo.exe` / `transgo-gui.exe` / `README.txt`；创建开始菜单快捷方式与卸载项；写入 HKCU 卸载信息与安装变体；卸载时删除安装文件、快捷方式、卸载项及 HKCU Run 下的 `transgo` 自启动值。 |
| `packaging/windows/README.txt` | 便携版/安装目录说明：GUI/CLI 用法、Windows 用户 PATH 添加步骤、默认快捷键、数据位置、两个字体变体说明。 |
| `packaging/linux/README.txt` | Linux 发行包说明：CLI/GUI 用法、Wayland/X11 桌面绑定示例（Hyprland + X11 通用说明）、数据位置、字体变体。 |
| `scripts/package-linux.sh` | 构建并打包 `transgo-v<版本>-linux-x64-standard.tar.gz` 与 `...-embedded-font.tar.gz`；内嵌字体版附 `OFL.txt`。 |
| `scripts/package-windows.ps1` | Windows 上构建 CLI 与两个 GUI 变体；用 `Compress-Archive` 生成两个便携 zip；调用 `makensis` 生成两个安装包；缺少 NSIS 时给出安装提示。 |
| `scripts/generate_release_assets.py` | 生成字体包 zip（压缩前约 3.7MB / zip 约 2.75MB）、逐资产 `.sha256`、`SHA256SUMS.txt`、`update-manifest.json`（标准版）、`update-manifest-embedded-font.json`（内嵌字体版），以及先中文后附英文译文的双语 `RELEASE_NOTES.md`。 |
| `.github/workflows/ci.yml` | Linux / Windows 两个 job：`cargo fmt --check`、`cargo clippy --all-targets -D warnings`、`cargo test --workspace`、`cargo check --features embedded-font`。Linux job 安装 `libxkbcommon-dev`/`libwayland-dev`/`libx11-dev`/`libgl1-mesa-dev`。 |
| `.github/workflows/release.yml` | 推送 `v*` 标签触发：Linux 打包（先跑测试）、Windows 打包（安装 NSIS、跑测试）、发布 job 汇总资产、生成校验/清单/Release Notes、用 `gh release create` 创建 GitHub Release。 |

---

## 2. 产物与测量（本地 release，Linux/WSL2）

| 产物 | 大小 | 备注 |
|---|---:|---|
| `transgo-v0.1.0-linux-x64-standard.tar.gz` | 8,107,880 B（7.73 MiB） | 含 `transgo` + 标准版 `transgo-gui` + `README.txt` |
| `transgo-v0.1.0-linux-x64-embedded-font.tar.gz` | 10,997,565 B（10.49 MiB） | 另含 `OFL.txt`；GUI 内嵌字体约 3.74MB |
| Linux `transgo`（CLI） | 3,864,320 B（3.69 MiB） | `ldd` 仅 `libc`/`libm`/`libgcc_s` |
| Linux 标准版 `transgo-gui` | 13,917,552 B（13.27 MiB） | Glow 渲染，无 GTK/WebKit 链接 |
| Linux 内嵌字体版 `transgo-gui` | 17,661,424 B（16.84 MiB） | 含内嵌字体数据 |
| 可选字体包 zip | 约 2.75 MB（压缩后） | 内含 `NotoSansSC-Regular-Subset.otf` + `OFL.txt` |
| Windows 交叉编译 `transgo.exe` / `transgo-gui.exe` | 3,767,808 B / 11,038,208 B | 仅验证链接通过，未在 Windows 实机运行 |

### CLI 本地启动（release，Linux/WSL2，50 次）

| 命令 | 中位数 | p95 | 最大 |
|---|---:|---:|---:|
| `transgo --version` | 0.571 ms | 0.711 ms | 0.966 ms |

- 远低于 100ms 预算；`transgo lang`（34 个语种）与 `transgo engines`（默认仅 MyMemory）在临时配置下退出码均为 0。
- standard 发行包内 `transgo` 位于 `transgo-gui` 同目录；`transgo gui` 分发能正常拉起 GUI（验证时因未自动关闭，10 秒后由测试超时终止，期间无错误输出）。完整 GUI 冷启动交互帧耗时未在 M5 重新跑批量基准（M4 已做 debug 冒烟；M1 框架基准 150–230ms，后续应在原生 Windows/Linux 目标机作为回归项复核）。

---

## 3. 已执行的验证

1. `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 通过。
   - 标准特性测试 **75** 个：core 42 单元 + 16 集成、cli 9 集成、gui 8 单元。
   - `cargo test -p transgo-gui --features embedded-font` 通过（gui **9** 个单元测试，新增 `embedded_font_is_loaded_without_system_paths`：在无窗口 egui Context 中加载内嵌 OTF 并排版中文/英文，验证字体数据可解析、无需系统字体路径；`textures_delta.clear()` 处理无渲染器输出）。
2. 面向 Windows 目标（`x86_64-pc-windows-gnu`）：
   - `cargo check --target x86_64-pc-windows-gnu -p transgo-gui`（默认与 `--features embedded-font`）通过；
   - `cargo clippy --target x86_64-pc-windows-gnu -p transgo-gui --all-targets -- -D warnings` 通过；
   - LLVM-MinGW UCRT 交叉 `cargo build --release --target x86_64-pc-windows-gnu -p transgo-cli -p transgo-gui` 链接成功，产出 `transgo.exe` 与 `transgo-gui.exe`（含托盘/热键/命名管道/注册表/自绘图标相关 Win32 调用）。
3. Linux 打包脚本 `scripts/package-linux.sh` 实际执行通过，两份 tar.gz 内容与权限核对正常；解压后 `ldd` 核对仅依赖 `libc`/`libm`/`libgcc_s`。
4. 发布辅助脚本 `scripts/generate_release_assets.py` 用真实 Linux 发行包 + 占位 Windows 资产在临时目录执行通过：
   - 生成两份更新清单，字段符合 `transgo-core` 的 `UpdateManifest`/`PlatformAssets` 结构（版本、发布时间、notes_url、windows-x64 的 installer/portable、linux-x64 的 binary、url/size/sha256）；
   - 生成了 `SHA256SUMS.txt` 与逐文件 `.sha256`，`sha256sum -c` 全部校验通过；
   - 生成了字体包 zip（内容为 `NotoSansSC-Regular-Subset.otf` + `OFL.txt`）与双语 `RELEASE_NOTES.md`（中文正文 + 完整英文译文）。
5. 已新增/更新文档：根 `README.md`、`docs/cli.md`、`docs/troubleshooting.md`、`docs/spec.md`（Linux 发行包形态、NSIS 安装方式、双变体更新清单、待确认项更新）、`docs/validation-m4.md`、`docs/validation-m5.md`。

---

## 4. 发布流程决策

- **Windows 安装器**：选择 NSIS，按当前用户安装到 `%LOCALAPPDATA%\Programs\transgo`，无需管理员权限；`PATH` 不自动写入，README/安装目录说明给出手动添加步骤；卸载时清理 HKCU Run 自启值。
- **Linux 发布物**：采用 `tar.gz` 内含 CLI 与 GUI 两个独立可执行文件（保持 CLI 极快启动与精简体积），glibc 动态链接，不额外发布 musl 静态包。
- **字体变体与更新清单**：标准版与内嵌字体版分开打包与命名；更新检查按编译特性选择 `update-manifest.json`（标准版）或 `update-manifest-embedded-font.json`（内嵌字体版），清单在 Release latest/download 下提供；字体包不进入自动更新清单。
- **校验与发布说明**：每个资产提供同名 `.sha256`，汇总 `SHA256SUMS.txt`；`RELEASE_NOTES.md` 为中文，包含资产表、安装/升级步骤、字体变体与许可、隐私说明。
- **CI/Release**：使用 `actions/checkout@v4`、`dtolnay/rust-toolchain@stable`、`Swatinem/rust-cache@v2`、`actions/upload-artifact@v4`、`actions/download-artifact@v4`；Release 发布使用 GitHub 自带 `gh` CLI。尚未实际推送标签或触发远端工作流。

---

## 5. 未验证项与已知边界

1. **Windows 实机未验证**：NSIS 安装/卸载、开始菜单快捷方式、PATH 手动步骤、便携版运行、托盘菜单、全局快捷键、关闭到托盘、开机自启注册表、命名管道转发与自绘托盘图标均仅通过交叉编译/链接；需在 Windows 10/11 x64 实机验收。本地 Linux 环境无 `makensis`，`installer.nsi` 未实际编译。
2. **GitHub Actions 未远端运行**：`ci.yml` / `release.yml` 语法与步骤为静态编写；Release job 依赖 Windows runner 上 `choco install nsis` 与 `makensis` 路径探测，首次实际触发时需确认。
3. **更新检查在线链路未验证**：本地验证了清单结构与生成脚本；`https://github.com/gozhuimeng/transgo/releases/latest/download/update-manifest*.json` 需在首次创建 Release 且上传清单后才可用，未推送标签前在线检查会失败（符合预期）。
4. **真实 Provider API Key**：OpenAI 兼容 / 百度通用 / 百度大模型仍仅用本地 mock 集成测试验证请求形状；MyMemory 免注册调用依赖真实网络环境，本次未反复发起外网请求。CLI 不写历史等 M2/M3 已知差异继续保留；核心错误英文国际化已在后续修复中补齐（见 `docs/cli.md` 与 `docs/validation-m4.md` 备注）。
5. **GUI 冷启动基准**：M5 未批量重跑完整 GUI 首帧基准（避免 WSLg 连续弹窗）；M4 完成 debug 冒烟与单实例转发验证，M1 框架基准满足预算。建议在原生 Windows 与 Linux 桌面用统一方法复核发布包。
6. **字体子集范围**：内嵌字体覆盖 GB2312 常用汉字、拉丁、标点、假名与界面所需字符；极少数生僻字/繁体/其他语种字符缺失，可切换自定义字体。字体文件虽为 CFF 轮廓但沿用 `.otf` 名称；已通过 egui 无窗口排版测试。后续已修复系统 TTC 字体集合的简中 face 选择（按名称表优先 SC 字面）。
7. **应用图标**：托盘图标为运行时 CreateIcon 绘制；后续已制作并接入 `transgo.ico`（16/24/32/48/64/128/256，源文件 `transgo-icon.svg`）到 `transgo-gui.exe`/`transgo.exe` 资源及 NSIS 安装器/卸载器（`MUI_ICON`/`MUI_UNICON`）。Windows 交叉编译 release 构建成功，`objdump -h` 确认 exe 含 `.rsrc` 资源段；NSIS 实机安装/卸载图标仍待 Windows 实机验证。
8. **Linux 剪贴板与输入法**：`transgo gui --clip` 首次实例的剪贴板读取未在真实 Wayland 会话中重复验证；原生 X11/Wayland 中文输入法兼容性仍需目标环境抽测。
9. **版本与标签**：版本保持 `0.1.0`，未创建 Git 标签、未推送远端；需用户确认后再打标签并触发 Release 工作流。
