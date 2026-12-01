<div align="center">
  <img src="docs/images/banner.svg" alt="NextBoot Banner" width="880" />

  <br /><br />

  [![Latest Release](https://img.shields.io/github/v/release/zhengbaiyang/nextboot?style=flat-square&logo=github&color=2952FF&label=最新版本)](https://github.com/zhengbaiyang/nextboot/releases/latest)
  [![Build & Test](https://img.shields.io/github/actions/workflow/status/zhengbaiyang/nextboot/build.yml?branch=main&style=flat-square&logo=githubactions&label=三端构建)](https://github.com/zhengbaiyang/nextboot/actions)
  [![Platforms](https://img.shields.io/badge/支持平台-Windows%2010%2F11%20%7C%2020%2B%20Linux%20%7C%20macOS%20(Hackintosh)-0e1116?style=flat-square)](#支持-20-主流-linux-与-macos-hackintosh-识别)
  [![Stack](https://img.shields.io/badge/技术栈-Rust%20%2B%20Tauri%20v2-10b981?style=flat-square&logo=rust)](#工作原理与架构)
  [![License](https://img.shields.io/github/license/zhengbaiyang/nextboot?style=flat-square&color=6366f1&label=协议)](LICENSE)

  <p>
    <strong>在系统内直接决定下一次重启进入 Windows、任意 Linux 发行版或 macOS (Hackintosh OpenCore / Clover)，告别远控重启失联。</strong>
  </p>

  <p>
    <a href="#界面演示">界面演示</a> ·
    <a href="#v02-核心升级亮点">v0.2 亮点</a> ·
    <a href="#支持-20-主流-linux-与-macos-hackintosh-识别">系统支持</a> ·
    <a href="#应用内自动更新">自动更新</a> ·
    <a href="#下载与安装">下载安装</a> ·
    <a href="#命令行cli用法">CLI 用法</a> ·
    <a href="#工作原理与架构">架构原理</a>
  </p>
</div>

---

## 界面演示

### 动态交互预览

> 展示全新 **Bento 精密触感桌面界面** 的完整交互流程：浅色 Bento 总览 → 一键写入 `BootNext`（深邃曜石主卡片实时亮起） → 浅/深色主题一键切换 → 重启二次确认与强制重启开关 → 应用内 GitHub Releases 实时进度更新：

<div align="center">
  <img src="docs/images/ui-demo.gif" alt="NextBoot v0.2 Bento UI 交互演示" width="760" />
</div>

### 功能界面截图

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/ui-main.png" alt="NextBoot 浅色 Bento 主界面" width="100%" />
      <br />
      <strong>① 浅色 Bento 主界面与曜石状态卡</strong>
      <br />
      <sub>实时展示 <code>当前运行 → 下次重启目标</code>，支持搜索、分类筛选与 29 种系统专属图标</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/ui-dark.png" alt="NextBoot 深色 Obsidian 主题" width="100%" />
      <br />
      <strong>② 一键切换深色 Obsidian 主题</strong>
      <br />
      <sub>顶栏 Appearance 开关即时切换并持久化，夜间远控维护同样清晰舒适</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/ui-modal.png" alt="重启二次确认与强制重启开关" width="100%" />
      <br />
      <strong>③ 精密二次确认与强制重启开关</strong>
      <br />
      <sub>清晰区分「仅下次生效 (BootNext)」与「设为长期默认 (BootOrder)」，内置远控防卡死开关</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/ui-update.png" alt="应用内 GitHub Releases 自动更新" width="100%" />
      <br />
      <strong>④ 应用内 GitHub Releases 自动更新</strong>
      <br />
      <sub>启动静默检测新版本、匹配当前平台安装包、流式下载进度条并一键拉起安装</sub>
    </td>
  </tr>
</table>

---

## v0.2 核心升级亮点

1. **全新 Bento 精密触感桌面界面（Light / Dark 双主题）**
   - 浅色默认 Bento 卡片美学 + 标志性深邃曜石黑 Hero 状态卡片，顶部一键切换浅/深色主题并自动记忆。
   - 内置启动项实时搜索框、快速分类筛选胶囊（`全部` / `操作系统` / `高级项`）与触感 Toggle 开关。
2. **20+ 主流 Linux 发行版 UEFI 识别与专属矢量图标**
   - `boot-core` 分类引擎全面升级至 29 种 `OsKind` 类型与中文/标准 `os_label`，自动从 EFI 路径与启动描述中精准识别常见发行版，CLI 与 GUI 均支持按发行版名称快速检索与切换。
3. **黑苹果 (Hackintosh) 双向切换与 OpenCore / Clover 自动探测**
   - 原生支持 **Windows / Linux ↔ macOS (x86_64 Hackintosh)** 双向 UEFI 引导切换：支持 OpenCore `RequestBootVarRouting = true` 与 `/usr/sbin/nvram` + `osascript` / `shutdown` 重启流程。
   - 即使 OpenCore 配置了 `LauncherOption = Disabled`（未向主板注册独立 `BootXXXX`），NextBoot 也能自动扫描本机 EFI 分区（含独立 `MACEFI` 分区的 `\EFI\BOOT\BOOTX64.EFI` / `\EFI\OC\OpenCore.efi` / `\EFI\CLOVER\CLOVERX64.efi`），按 GPT 分区 GUID 合成可引导路径并安全切换。
4. **内置 GitHub Releases 应用内自动更新**
   - 自动对接 `github.com/zhengbaiyang/nextboot/releases/latest`，支持启动时静默检查、版本日志预览、白名单域名安全校验、流式实时下载进度条，以及 Windows 安装包自动拉起 / Linux `.deb` `pkexec apt-get install` 一键更新 / macOS `.dmg` 下载。

---

## 支持 20+ 主流 Linux 与 macOS (Hackintosh) 识别

`boot-core` 通过 UEFI `EFI_LOAD_OPTION` 路径（如 `\EFI\arch\grubx64.efi`、`\EFI\deepin\shimx64.efi`、`\EFI\OC\OpenCore.efi`）与分区 EFI 特征自动识别并匹配专属 SVG 图标与系统标签：

| 分类 | 支持识别的系统与发行版 |
| :--- | :--- |
| **主流桌面 / 服务器 Linux** | **Ubuntu** · **Debian** · **Fedora** · **Arch Linux** · **Manjaro** · **Linux Mint** · **Pop!_OS** · **openSUSE** · **Kali Linux** |
| **企业级与红帽系** | **Red Hat (RHEL)** · **Rocky Linux** · **AlmaLinux** · **CentOS** |
| **国产桌面发行版** | **Deepin / UOS (统信)** · **银河麒麟 (Kylin / OpenKylin)** |
| **极客 / 游戏 / 虚拟化发行版** | **NixOS** · **Gentoo** · **EndeavourOS / CachyOS / Garuda** · **Zorin OS** · **elementary OS** · **SteamOS / Bazzite** · **Proxmox VE** · **Alpine Linux** · **Void Linux** |
| **黑苹果 / macOS** | **macOS (OpenCore)** · **macOS (Clover)** · **macOS** · **macOS Recovery**（支持 `LauncherOption = Disabled` 下的 `MACEFI` / `\EFI\BOOT\BOOTX64.EFI` GPT GUID 自动探测） |
| **通用引导与其他系统** | **Windows** · 通用 **Linux**（GRUB / systemd-boot / rEFInd / Solus / MX Linux / Nobara / Slackware） |
| **智能隔离的高级风险项** | **网络启动 (PXE / HTTP)** · **USB 设备** · **光驱设备** · **主板固件 / UEFI Shell**（默认隐藏，展开后带醒目风险提醒） |

---

## 应用内自动更新

切换到顶部导航栏的 **「版本更新」**（或点击标题栏版本号徽章）即可完成全流程升级：

- **启动自动检查**：默认开启静默检查（可在「版本更新」面板中通过开关关闭，配置持久化在本地）。
- **安全通道与平台匹配**：仅允许从官方 GitHub Releases 域名下载，并自动匹配当前平台安装包（Windows 优先 `*-setup.exe` / `*.msi`，Linux 优先 `*.deb`）。
- **实时进度与一键安装**：通过 Tauri 事件流实时展示已下载字节数、总大小与百分比进度条；下载完成后 Windows 自动拉起安装向导并退出主程序，Linux 通过 `pkexec apt-get install -y` 提权安装 `.deb`。

---

## 为什么需要 NextBoot？

当你的工作电脑安装了 **Windows + Linux + macOS (Hackintosh) 多系统**，又经常通过 **RustDesk / ToDesk / 向日葵 / RDP / SSH** 远程操作时：

| 常见痛点 | NextBoot 的解决方案 |
| :--- | :--- |
| 远控重启时无法在主板 / GRUB / OpenCore 菜单按键选系统 | 在当前系统内直接指定下一次重启进入目标系统（写入 UEFI `BootNext`） |
| 切到 Windows 后，系统更新或意外重启又自动掉回 Linux / macOS | 支持一键「**设为长期默认**」（置顶 UEFI `BootOrder`），多次重启仍稳稳进目标系统 |
| 远控点击重启时，后台未保存程序或抑制锁卡住关机界面 | 重启确认框内置「**强制重启**」开关（Windows 强制关闭阻塞程序 / Linux 忽略 systemd 抑制锁 / macOS 强制立即重启） |
| OpenCore 开启 `LauncherOption = Disabled` 后主板列表找不到黑苹果项 | 自动探测独立 `MACEFI` 等 FAT32 ESP 分区（`\EFI\BOOT\BOOTX64.EFI` / `\EFI\OC\OpenCore.efi`），按 GPT 分区 GUID 合成或匹配启动项 |
| 跨系统修改对方磁盘分区的 GRUB / OpenCore 配置容易出错 | 直接读写主板 **UEFI NVRAM**（macOS 下配合 `RequestBootVarRouting = true` 路由），各系统互不触碰对方系统分区 |
| 主板 UEFI 列表混杂 PXE 网卡、U 盘、EFI Shell，误点会导致远程失联 | 智能解析 UEFI Device Path，默认仅展示操作系统项，并对非系统项给出醒目警告 |
| 后台常驻服务占资源，或 Linux Wayland 下无法直接用 root 启动 GUI | **按需打开、用完即关**：Windows 嵌入 UAC 清单；Linux GUI 普通用户运行，仅写入/重启时 `pkexec` 单次授权；macOS 按需提权写入 NVRAM |

---

## 下载与安装

前往 [**GitHub Releases 页面**](https://github.com/zhengbaiyang/nextboot/releases/latest) 直接下载对应平台安装包（已安装 v0.2+ 后可直接在应用内一键更新）：

| 目标系统 | 推荐下载文件 | 说明 |
| :--- | :--- | :--- |
| **Windows 10 / 11 (桌面版)** | `NextBoot_*_x64-setup.exe` 或 `*.msi` | 正式安装包，打开自动请求一次 UAC 管理员权限 |
| **Windows 10 / 11 (免安装绿色版)** | `NextBoot-portable-windows-x64.exe` | 单文件双击即用，无需安装 |
| **Windows 10 / 11 (命令行版)** | `nextboot-cli.exe` | 适合脚本调用，请在管理员终端运行 |
| **Ubuntu / Debian 系 (桌面+CLI)** | `NextBoot_*_amd64.deb` | 执行 `sudo apt install ./NextBoot_*_amd64.deb`，同时安装桌面图标与 `/usr/bin/nextboot-cli` |
| **Linux (独立命令行版)** | `nextboot-cli-linux-x64` | `chmod +x` 后配合 `sudo` 运行，适用于 Arch / Fedora / Deepin / SSH 等任意 UEFI Linux 环境 |
| **macOS / 黑苹果 (x64 桌面版)** | `NextBoot_*_x64.dmg` | 适用于 Intel x86_64 黑苹果 (OpenCore / Clover)，拖入「应用程序」后运行 |
| **macOS / 黑苹果 (独立命令行版)** | `nextboot-cli-macos-x64` | `chmod +x` 后配合 `sudo` 运行，通过 `/usr/sbin/nvram` 读写 OpenCore 引导变量 |

> **前提要求**：目标电脑需工作在 **UEFI 引导模式**（黑苹果需为 x86_64 OpenCore / Clover 并启用 NVRAM 写入）。NextBoot 启动时会自动检测固件环境，若为传统 Legacy BIOS (MBR) 会给出明确提示。

---

## 命令行（CLI）用法

除了桌面图形界面，NextBoot 还内置同源命令行工具 `nextboot-cli`，支持按 `BootXXXX` 编号、启动项描述或关键词（`windows` / `ubuntu` / `arch` / `deepin` / `opencore` / `黑苹果` 等）快速切换：

```bash
# 查看当前运行系统、长期默认、下次指定与 OpenCore/Clover 探测状态
nextboot-cli status

# 列出启动项（含「系统类型」列，默认过滤 PXE/U盘/固件；加 --all 查看主板全部 UEFI 项）
nextboot-cli list
nextboot-cli list --all

# 设置「仅下一次重启」进入目标系统（支持编号 0003 或关键词 windows / arch / opencore / 黑苹果）
sudo nextboot-cli next arch
sudo nextboot-cli next opencore
sudo nextboot-cli next 黑苹果 --reboot

# 设置下次重启进入 Windows 并立即重启（加 --force 忽略未保存程序/阻止关机锁）
sudo nextboot-cli next windows --reboot
sudo nextboot-cli next windows --reboot --force

# 取消已设置的下次重启指定 (BootNext)，恢复按默认顺序启动
sudo nextboot-cli clear-next

# 将 Windows 设为「长期默认启动项」（置顶 BootOrder，防多次自动重启掉回其他系统）
sudo nextboot-cli default windows
sudo nextboot-cli default windows --reboot

# 安全体验：所有命令均支持 --mock（含模拟数据）与 --json 输出
nextboot-cli --mock status
nextboot-cli --mock list --all
nextboot-cli --mock list --json
```

---

## 工作原理与架构

NextBoot 在 Windows、Linux 与 macOS (x86_64 Hackintosh) 三端共享同一套纯 Rust 编写的 UEFI `EFI_LOAD_OPTION` 二进制解析、EFI 分区自动探测与多发行版分类引擎（`boot-core`）：

```mermaid
flowchart LR
    UI["桌面 GUI (Tauri v2 + React Bento UI)"] --> Core["boot-core (Rust 统一 UEFI 解析与 29 种 OS 智能分类)"]
    UI --> Updater["updater (GitHub Releases 校验 / 流式下载 / 安装)"]
    CLI["命令行 nextboot-cli"] --> Core

    Core -->|Windows| WinAPI["Win32 Firmware API + Shutdown API<br/>(UAC requireAdministrator)"]
    Core -->|Linux 读取| EfiRead["/sys/firmware/efi/efivars (普通用户只读)"]
    UI -->|Linux 写入 / 重启| Pkexec["pkexec nextboot-cli (单次密码授权)"]
    Pkexec --> EfiWrite["/sys/firmware/efi/efivars (解除 immutable) + systemctl reboot"]
    Core -->|macOS 读取 / 写入| MacNvram["/usr/sbin/nvram + osascript / shutdown<br/>(OpenCore RequestBootVarRouting)"]

    WinAPI --> NVRAM[("主板 UEFI NVRAM<br/>BootCurrent / BootOrder / BootNext")]
    EfiRead --> NVRAM
    EfiWrite --> NVRAM
    MacNvram --> NVRAM
```

### 工程目录结构

```text
.
├── crates/
│   ├── boot-core/          # 跨平台 UEFI NVRAM 解析/写入、29 种 OS 智能分类、重启控制、Mock 引擎
│   └── boot-cli/           # 独立命令行工具 nextboot-cli（兼任 Linux GUI 的 pkexec 提权执行器）
├── src-tauri/              # Tauri v2 桌面宿主（UAC 清单、Linux pkexec 桥接、GitHub Releases 自动更新器）
├── src/                    # React + TypeScript + Vite 桌面前端（Bento 浅/深色主题、发行版图标、更新面板）
├── docs/images/            # README 与 Release 展示用 UI 演示动图及高清截图
└── .github/workflows/      # GitHub Actions 双端自动测试、打包与 Release 发布工作流
```

---

## 本地开发与构建

<details>
<summary><strong>点击展开：环境依赖、模拟调试与双端打包命令</strong></summary>

### 1. 环境准备
- **Rust**（1.80+，stable 工具链）
- **Node.js**（20+）与 `npm`
- **Ubuntu 22.04 / 24.04 系统构建依赖**：
  ```bash
  sudo apt-get update
  sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libssl-dev build-essential
  ```

### 2. 单元测试与模拟模式调试（不改动本机 UEFI）
```bash
# 运行核心库、CLI 与桌面更新器单元测试
cargo test -p boot-core -p boot-cli
cargo test -p nextboot

# 模拟模式测试 CLI
cargo run -p boot-cli -- --mock list --all
cargo run -p boot-cli -- --mock next arch
cargo run -p boot-cli -- --mock status

# 安装前端依赖并启动模拟模式桌面开发窗口
npm install
NEXTBOOT_MOCK=1 npm run tauri dev
# Windows PowerShell:
# $env:NEXTBOOT_MOCK="1"; npm run tauri dev
```

### 3. 本地正式打包
```bash
# 1. 先构建 Release 版 CLI（Linux 打 .deb 时会自动将 nextboot-cli 打包到 /usr/bin/nextboot-cli）
cargo build --release -p boot-cli

# 2. 打包桌面端与安装程序（Windows 产出 .exe/.msi，Linux 产出 .deb）
npm run tauri build
```

</details>

<details>
<summary><strong>点击展开：常见问题排查 (FAQ)</strong></summary>

1. **提示当前电脑不是 UEFI 引导模式**
   - Windows 下按 `Win + R` 输入 `msinfo32`，查看「BIOS 模式」是否为 `UEFI`；
   - Linux 下检查 `/sys/firmware/efi/efivars` 目录是否存在；
   - macOS (Hackintosh) 仅支持 x86_64 UEFI 模式下的 OpenCore / Clover，并需开启 `NVRAM -> WriteFlash = true`。
   - NextBoot 专注 UEFI NVRAM 方案，暂不支持传统 Legacy BIOS (MBR)。
2. **黑苹果 OpenCore 设置了 `LauncherOption = Disabled` 也能切换吗？**
   - 可以。NextBoot 会自动扫描本机已挂载或未分配盘符的 FAT32 ESP 分区（例如独立 `MACEFI` 分区），检测 `\EFI\BOOT\BOOTX64.EFI`（配合 `.contentFlavour = "OpenCore"`）、`\EFI\OC\OpenCore.efi` 与 `\EFI\CLOVER\CLOVERX64.efi`。
   - 当主板 NVRAM 中不存在对应条目时，NextBoot 会利用该分区的 **GPT Partition GUID** 自动合成并注册 `BootXXXX` 引导项，再通过 `BootNext` / `BootOrder` 完成切换。
3. **黑苹果 `config.plist` 需要开启哪些配置才能双向切换？**
   - 请在 OpenCore `config.plist` 中确保配置：
     - `NVRAM -> WriteFlash = true`（允许向主板闪存持久写入 NVRAM 变量）
     - `UEFI -> Quirks -> RequestBootVarRouting = true`（将 macOS 下的 `/usr/sbin/nvram` 启动变量读写正确路由至主板真实 UEFI `BootNext` / `BootOrder`，避免仅停留在 OpenCore 沙盒变量）
   - 满足以上配置后，在 macOS 端即可使用 `NextBoot` GUI 或 `sudo nextboot-cli next windows --reboot` 直接切回 Windows / Linux。
4. **Linux 下源码运行 GUI 点击切换提示找不到 `nextboot-cli`**
   - 通过官方 `.deb` 安装时会自动安装 `/usr/bin/nextboot-cli`；
   - 本地开发调试时请先执行 `cargo build -p boot-cli`，确保 `nextboot-cli` 与主程序位于同一输出目录或已加入 `PATH`。
5. **如何安全验证本机主板是否支持修改 UEFI NVRAM**
   - 在 Linux / macOS 下执行 `sudo nextboot-cli next <id>` 后运行 `nextboot-cli status` 查看「下次指定」是否生效，验证完成后执行 `sudo nextboot-cli clear-next` 复原即可。

</details>

---

## License

本项目基于 [MIT License](LICENSE) 开源。
