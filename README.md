# DisplayDeck

跨平台（**Windows** + **macOS**）轻量级多显示器控制与检测桌面工具，基于 **Rust + Tauri v2 + React** 构建。

## 核心能力

- **底层硬件信息与实时控制**
  - 物理/逻辑分辨率、DPI 缩放、精确刷新率（Hz）、屏幕比例、方向、接口类型（DisplayPort / HDMI / eDP / USB-C）
  - 解析显示器原始 **EDID** 计算物理尺寸（mm / 英寸）、PPI，并基于 CIE 1931 色度坐标精确计算 **sRGB / DCI-P3 / Adobe RGB / Rec.2020** 覆盖率与色域图
  - 色深（8/10/12-bit）、色彩编码（RGB/YCbCr）、HDR/WCG 状态与 SDR 白电平
  - 音频接口检测（EDID CEA-861 + WASAPI / CoreAudio 端点）与实时音量/静音控制
  - 亮度调节（Windows：外接屏 DDC/CI、笔记本内屏 WMI；macOS：DisplayServices / DDC/CI）与对比度调节
  - 触摸屏与手写笔支持检测（Windows `GetPointerDevices` 按屏幕精确映射含最大触控点数；macOS HID Digitizer 检测）
  - **扩展 DDC/CI 控制**（Windows）：读取显示器 MCCS 能力串并按屏提供输入源 `0x60`、色温预设 `0x14`、锐度 `0x87`、电源模式 `0xD6` 开关；输入源与电源模式带二次确认
- **EHOMEWEI Q3 Pro 面板 OSD（私有 HID 0xEE / 0xEF，Windows）**
  - 依据 `EHomeWei-Desktop-Kit` 的 `OSD-PROTOCOL.md`（2026-12 固件升级后实测）接入 USB HID 私有通道（`VID_056A&PID_8191`，usagePage `0xFF00` / usage `1`）
  - 支持亮度/对比度/音量/静音、色调/饱和度、DCR、准星（6 种样式）、UltraHDR（关/开/自动与生效状态）、显示比例、FreeSync、画面模式
  - 实验性区域（二次确认后可用）：180° 旋转、输入端口切换、键盘/自动端口、音乐/护眼/文本模式、恢复默认
  - 写入前自动解锁亮度，写后回读确认；HDR/比例切换造成 USB 短暂重连时自动重新枚举、等待恢复并回读确认；USB 拔插后重新探测
  - **UltraHDR 说明**：协议中 `hdrSwitch` 为 `0=关、1=开、2=自动`，实际是否生效以 `hdrStatus=1` 为准；本机 Q3 Pro 固件实测写入 `0`（关）会触发面板短暂重启并回退到旧值，软件只发送一次、不会自动重试，且写入前需要二次确认；界面实际状态始终按 `hdrStatus` 显示
- **每屏独立壁纸**
  - Windows 原生 `IDesktopWallpaper` COM 接口 / macOS `NSWorkspace` 按屏幕独立设置壁纸与适配模式
- **每屏独立屏保**
  - 支持每块屏幕独立配置：**纯黑息屏 / 极简时钟（防烧屏漂移）/ 单张图片 / 相册轮播 / 氛围动效（极光·星空·网格）/ Windows `.scr` 屏保托管**
  - 支持**空闲自动触发**与**单屏独立手动启动**（手动启动单屏息屏/时钟不影响其他屏幕操作）
- **鼠标跨屏隔离（分组围栏）**
  - 将显示器自由编入不同分组（例如：屏 1 + 屏 2 为组 1 互通，屏 3 为组 2 隔离）
  - 按住可配置修饰键（`Ctrl` / `Alt(Option)` / `Shift` / `Win(Cmd)` 等）临时跨组放行
  - 支持全局快捷键一键开关隔离（默认 `Ctrl+Alt+B`）及每屏快捷瞬移（如 `Ctrl+Alt+1/2/3`）
  - 最小化至系统托盘后台常驻运行

## 开发与构建

### 环境依赖
- [Node.js](https://nodejs.org/) >= 18
- [Rust](https://www.rust-lang.org/) >= 1.78
- **Windows**：Visual Studio Build Tools (MSVC) + WebView2（Windows 10/11 默认内置）
- **macOS**：Xcode Command Line Tools（`xcode-select --install`）

### 本地运行与打包

```bash
npm install
npm run tauri dev      # 开发模式启动
npm run tauri build    # 构建当前平台原生安装包（.exe/.msi 或 .app/.dmg）
```

### 平台权限说明

- **Windows**：外接显示器亮度调节需在显示器机身 OSD 菜单中开启 **DDC/CI**。
- **macOS**：鼠标跨屏隔离依赖 `CGEventTap`，首次启用需在 **系统设置 → 隐私与安全性 → 辅助功能** 中允许 DisplayDeck。
