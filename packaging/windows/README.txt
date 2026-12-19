transgo — 轻量、快速的跨平台翻译工具（Windows x64）

本目录包含两个可执行文件：
  - transgo-gui.exe  图形界面（托盘常驻、全局快捷键、剪贴板翻译）
  - transgo.exe       命令行客户端（管道友好）

快速开始
  1. 双击 transgo-gui.exe 启动图形界面。
  2. 首次使用可在「设置 → 引擎」中填写 OpenAI 兼容 / 百度翻译密钥；
     不配置任何引擎时仍可使用 MyMemory（免注册，5 千字符/天，翻译质量一般）。
  3. 默认全局快捷键：Ctrl+Alt+T 唤出/收起，Ctrl+Alt+V 唤出并粘贴（可在设置中修改或停用）。
  4. 关闭窗口默认最小化到托盘；托盘右键菜单可退出。

命令行
  直接双击 transgo.exe 不便于输入参数，请将本目录添加到用户 PATH 环境变量后，
  在新终端中运行：
      transgo "你好"
      transgo --help
  添加 PATH 方法（Windows 10/11）：
  设置 → 系统 → 关于 → 高级系统设置 → 环境变量 → 用户变量 Path → 编辑 → 新建，
  填入本目录路径（安装版默认：%LOCALAPPDATA%\Programs\transgo）。

数据位置（只保存在本机，不上传、不同步）
  配置：%APPDATA%\transgo\config.toml（API Key 保存在此文件，请勿分享或提交）
  历史：%APPDATA%\transgo\history.db

构建变体
  - 标准版：不内嵌中文字体；自动查找常见系统字体（微软雅黑等），也可在
    「设置 → 外观与字体」选择自备字体文件或下载发布页字体包。
  - 内嵌字体版：内嵌 Noto Sans CJK SC 精简子集（OFL 许可），开箱即用。
    字体许可文本见发布页/内嵌版压缩包中的 OFL.txt。

说明
  Windows 10/11 x64。配置与密钥只保存在当前用户目录；不做遥测、不自动更新。
