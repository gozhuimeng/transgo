# M1 技术验证记录：冷启动、GUI 栈与基础骨架

> 记录时间：2026-12-20  
> 环境：WSL2 + WSLg（`DISPLAY=:0`、`WAYLAND_DISPLAY=wayland-0`）、Linux x86_64、Rust 1.99.1、release 构建（`lto = "thin"`, `opt-level = 3`, `strip = true`）。  
> **注意**：以下 GUI 数据来自 WSLg 的 X11/Wayland 通道，不等同于原生 Linux 桌面，也不代表 Windows 原生表现；Windows 托盘/快捷键与原生环境仍需后续单独验证。

---

## 1. 结论摘要

| 项目 | 结果 | 目标 | 判定 |
|---|---|---|---|
| CLI 本地启动（`transgo --version`，100 次） | 中位数 0.43ms，p95 0.56ms，最大 0.69ms | < 100ms | 通过（余量极大） |
| GUI 冷启动 X11（WSLg，单字体文件，12 次） | `first_ui` 中位数 159.8ms；`second_ui`（首帧绘制后重绘往返）中位数 194.2ms，最大 213.9ms | < 1s | 通过 |
| GUI 冷启动 Wayland（WSLg，单字体文件，12 次） | `first_ui` 中位数 149.5ms；`second_ui` 中位数 209.7ms，最大 229.8ms | < 1s | 通过 |
| GUI 首次混合批次（15 次，含冷缓存首轮） | `second_ui` 最大 678.9ms | < 1s | 通过 |
| 单个 CJK 字体文件读取（Noto CJK TTC，约 18.4MB） | 约 6.7–6.8ms（`egui::Context::set_fonts` 调用返回） | 不扫描全量系统字体 | 通过（见 §4 说明） |

- `first_ui`：进程启动到 `eframe::App::ui` 首次被调用。
- `second_ui`：首次 `request_repaint` 往返后的第二次 `ui` 调用，包含首帧绘制路径，作为“首帧已呈现”的近似指标（不含窗口合成器最终上屏延迟）。
- 所有 GUI 测量通过环境变量 `TRANSGO_M1_BENCH=1` 自动退出；每次运行会在 WSLg 桌面短暂出现一个窗口。后续基准应减少重复次数或改在专用环境运行。

---

## 2. CLI 骨架

- 构建产物 `target/release/transgo`：约 **671 KB**，strip 后仅动态依赖 `libc` / `libgcc_s` / `libm`（无 GUI、GTK/WebKit、X11/Wayland 依赖）。
- 启动路径仅解析参数并立即返回，不初始化 GUI、网络或异步运行时。
- 已实现最小 `gui [--clip]` 分发：在可执行文件同目录查找 `transgo-gui` 并启动，`--clip` 透传为参数；缺失时返回退出码 2 与明确提示。实测 `TRANSGO_M1_BENCH=1 transgo gui --clip` 能启动子进程并正常退出（退出码 0）。
- 测量命令：

```bash
python3 - <<'PY'
import subprocess, time, statistics
exe = './target/release/transgo'
for _ in range(10):
    subprocess.run([exe, '--version'], stdout=subprocess.DEVNULL, check=True)
times = []
for _ in range(100):
    t = time.perf_counter_ns()
    subprocess.run([exe, '--version'], stdout=subprocess.DEVNULL, check=True)
    times.append((time.perf_counter_ns() - t) / 1e6)
times.sort()
print(statistics.median(times), times[94], times[-1])
PY
```

---

## 3. GUI 骨架

- 依赖选择：`eframe = 0.38.1`，**显式 `default-features = false`**，仅启用 `glow`、`x11`、`wayland`、`default_fonts`。
  - 关键发现：eframe 0.38 默认特性包含 `system_fonts`（系统字体提供者）与 `wgpu`；必须关闭默认特性，避免引入非预期字体扫描与渲染后端开销。
  - `cargo tree -p transgo-gui -e features` 确认未启用 `system_fonts` / `egui_system_font_provider` / `wgpu`。
- 构建产物 `target/release/transgo-gui`：约 **7.3 MB**；ldd 仅见 `libc` / `libm` / `libgcc_s`（Wayland/X11 相关库通过动态加载，不链接 GTK/WebKit）。
- 最小窗口包含标题、中文/英文文本、输入框；字体加载只读取单个文件（默认候选路径或 `TRANSGO_M1_FONT=<path>`，`none` 为不加载 CJK 字体）。
- 自动加载策略：固定候选路径读到一个可用中文字体文件即停止，不调用 `fontdb::load_system_fonts` 或等价全量扫描。
- 测量结果（12 次/组）：

| 场景 | first_ui 中位数（范围） | second_ui 中位数（范围） | 字体读取中位数 |
|---|---|---|---|
| X11 + Noto CJK TTC | 159.8ms（150.6–178.5） | 194.2ms（184.4–213.9） | 6.8ms |
| Wayland + Noto CJK TTC | 149.5ms（144.6–159.8） | 209.7ms（203.9–229.8） | 6.7ms |
| X11 不加载 CJK 字体 | 155.9ms（145.2–168.1） | 188.0ms（178.4–201.2） | 0ms |

- 结论：在当前 WSLg 环境下 egui/eframe + Glow 冷启动远低于 1s 目标；读取单个 18.4MB CJK 字体文件耗时约 7ms，未出现旧版 Linux 3–7s 卡顿。字体字形解析/栅格化可能延迟到首次绘制文本时，后续仍需在原生 Linux 与 Windows 上复核首帧整体时间。

---

## 4. 遗留观察与待验证项

1. **TTC 字体索引**：M1 测试直接使用 `NotoSansCJK-Regular.ttc` 的 face 0；后续 GUI 实现已按字体名称表优先选择简体中文字面（如 Noto Sans CJK SC 索引 2），并保留单 face 字体/精简子集方案。
2. **WSLg 局限性**：本环境通过 WSLg 呈现窗口（测试时会在 Windows 桌面弹出窗口）；原生 Linux Wayland/X11 与 Windows 原生 GUI 启动、输入法、窗口合成延迟需另行验证。
3. **Windows 能力尚未实现/验证**：托盘、全局快捷键、单实例、开机自启、安装包等留待后续在 Windows 环境验证。
4. **`second_ui` 近似性**：测量的是应用层重绘往返，不包含 GPU/合成器最终上屏延迟；后续可加入真实上屏测量手段或人工体感验证。
5. **Linux 链接方式**：当前产物动态依赖 glibc/libgcc/libm；musl 静态或独立二进制打包方案未在本次验证。
6. **基准测试窗口干扰**：`TRANSGO_M1_BENCH=1` 会真实创建窗口并快速关闭，批量运行时会在桌面连续闪现；后续基准应默认单次执行或提供独立安静环境。

---

## 5. 本次新增骨架

- 根 `Cargo.toml`：workspace（`transgo-core` / `transgo-cli` / `transgo-gui`），release 使用 thin LTO、`panic = "abort"`、strip。
- `crates/transgo-core`：最小占位库（版本常量），无第三方依赖。
- `crates/transgo-cli`：`transgo` 二进制（clap 解析；最小 `gui [--clip]` 分发与版本输出）。
- `crates/transgo-gui`：`transgo-gui` 二进制（eframe/egui + Glow 最小窗口、单字体文件加载与启动计时开关）。
- `Cargo.lock` 已生成并纳入版本控制；`cargo fmt`、`cargo clippy --release --workspace -- -D warnings`、`cargo test --workspace` 均通过（当前无业务单元测试）。
