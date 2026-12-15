# RTaskManager

[English](README.md) · [中文](README-zh.md)

Windows 11 风格的任务管理器, 全部由Rust实现，支持应用与后台进程、CPU / 内存 / 磁盘 / 网络 / GPU 占用、开机启动项、Windows 服务与网络连接操作。

## 功能

- **进程**：应用与后台进程分区显示，按可执行文件分组并标注 `(N)`，支持效率模式标识、内存/磁盘热力着色、真实应用图标、GPU 占用，可按列排序、右键菜单与“结束任务”。
- **性能**：CPU / 内存 / 磁盘 / 网络 / GPU 五个资源视图，实时 60 秒折线图与详情卡（核心数、提交量、内存池、磁盘响应时间、显卡与驱动）。
- **应用历史记录**：按应用统计最近 24 小时 / 7 天 / 30 天的累计 CPU 时间、网络与按流量计费网络用量，数据直接来自 Windows 任务管理器所用的 SRUM 存储。
- **启动应用**：随 Windows 启动的程序、发布者信息，以及逐个启用/禁用开关。
- **服务**：全部 Windows 服务，含 PID、描述、服务组、启动类型与状态，可直接启动 / 停止 / 重启。
- **用户**：每个会话及其进程，汇总 CPU / 内存 / 磁盘占用；支持断开连接与注销，但不会作用于当前会话。
- **连接**：TCP / UDP 端点，显示所属进程、本地与远程地址。
- **详细信息**：全量进程宽表（PID、状态、用户、CPU、内存、虚拟内存、磁盘、GPU、线程数、句柄、启动时间），可按列排序。
- **逐进程网络**：每个进程的接收 / 发送速率，来自内核 ETW 提供程序（需要管理员权限；设置页可一键重启提权）。
- **设置**：主题、界面语言（英语、德语、西语、法语、日语、韩语、简繁中文）、起始页与刷新频率、管理员权限（单次重启提权或登录时自动提权），以及自更新（用下一个版本替换应用本身）。

标题栏搜索框可过滤每个表格，汉堡按钮展开带标签的侧栏，导航栏上设置始终一键可达。

## 运行方式

在 GitHub Release 页面下载最新版本：

- **单文件版**：`RTaskManager-v<version>.exe`，单个可执行文件，不提供 zip 或安装包。

## 编译

需要 Windows 10/11 (x64)、Rust stable 与 [nsh](https://nsh.dev)：

```powershell
# 安装 nsh
irm https://nsh.dev/install.ps1 | iex

# 检查、测试、运行
nsh check ui
nsh test ui
nsh run ui

# 打包发布（生成 .nsh/out/RTaskManager/RTaskManager.exe）
nsh package ui --target windows
```

发布流程会把 `.nsh/out/RTaskManager/RTaskManager.exe` 复制为 `RTaskManager-v<version>.exe` 并直接发布（不再压缩）。更多构建细节见 [AGENTS.md](AGENTS.md)。
