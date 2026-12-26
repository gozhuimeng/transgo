transgo — 轻量、快速的跨平台翻译工具（Linux x64）

本目录包含两个可执行文件：
  - transgo       命令行客户端（管道友好）
  - transgo-gui   图形界面（X11 / Wayland，按需启动，无常驻托盘）

快速开始
  1. 将本目录加入 PATH，或直接使用 ./transgo 与 ./transgo-gui。
  2. 运行 ./transgo-gui 启动图形界面；或在终端使用 ./transgo "你好"。
  3. 首次使用可在「设置 → 引擎」中填写 OpenAI 兼容 / 百度翻译密钥；
     不配置任何引擎时仍可使用 MyMemory（免注册，5 千字符/天，翻译质量一般）。
  4. 图形界面需要系统提供可用的 OpenGL 环境；Wayland 与 X11 均支持。

桌面快捷键（Wayland / X11）
  Linux 版本不监听全局按键，也不会常驻后台。请由桌面环境绑定命令：
    - 打开窗口：  transgo gui
    - 粘贴并翻译剪贴板：transgo gui --clip（需在 PATH 中能找到同目录的 transgo-gui）

  Hyprland 示例（~/.config/hypr/hyprland.conf）：
    bind = SUPER, T, exec, transgo gui
    bind = SUPER, V, exec, transgo gui --clip
  X11 桌面（GNOME/KDE/XFCE 等）在系统设置 → 键盘快捷键中绑定相同命令。
  单实例：重复执行会把消息交给已有窗口并聚焦，不会创建第二个窗口。

数据位置（只保存在本机，不上传、不同步）
  配置：${XDG_CONFIG_HOME:-~/.config}/transgo/config.toml
        （若设置了环境变量 TRANSGO_CONFIG，则使用其指定的配置文件路径）
  历史：${XDG_DATA_HOME:-~/.local/share}/transgo/history.db
  字体包推荐目录：${XDG_DATA_HOME:-~/.local/share}/transgo/fonts/

构建变体
  - 标准版：不内嵌中文字体；自动查找常见固定路径（Noto Sans CJK、文泉驿等），
    也可在「设置 → 外观与字体」选择自备字体文件。
  - 内嵌字体版：内嵌 Noto Sans CJK SC 精简子集（OFL 许可），开箱即用。
    字体许可文本见本目录 OFL.txt（如随包提供）。

说明
  Linux x64（glibc 动态链接；不依赖 GTK/WebKit）。配置与密钥只保存在用户目录；
  不做遥测、不自动更新。
