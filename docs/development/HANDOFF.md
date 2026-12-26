# Vericode 开发交接文档

## 当前阶段

- **阶段**：P8 — 多平台测试和发布（V1.0 全阶段完成）
- **状态**：已完成
- **更新时间**：2026-12-26

## 近期迭代更新（v1.1.0 谷歌安全码 2FA、UI 精修与全平台发布）

- **谷歌安全码 / TOTP 2FA 功能（v1.1.0）**：
  - `vericode-core` 新增纯 Rust RFC 6238 TOTP / RFC 4226 HOTP 引擎（`crates/core/src/totp.rs`，零额外依赖，支持标准 16 位及任意 8+ 位 Base32 密钥与 `otpauth://totp/...` URI，支持 SHA1/SHA256/SHA512、6/8 位及自定义周期，通过 RFC 6238 官方测试向量校验）。
  - `vericode-storage` 新增迁移 `0003_totp_accounts.sql` 与 `totp_accounts.rs`，仅在 SQLite 保存账号元数据，原始 Base32 密钥严格存入系统凭证存储（`totp:{id}`），并通过 SQLite 二进制扫描测试验证零明文泄露；动态码在 Rust 端实时生成，密钥不外泄至前端。
  - 桌面端新增 `list/create/update/delete_totp_account` 与 `copy_totp_code` IPC 命令，侧栏新增「安全码 (2FA)」页面（`TotpView.vue`），支持粘贴 16 位密钥或 `otpauth://` URI 自动解析、实时倒计时进度条、周期翻转自动刷新、搜索筛选与一键复制，并补齐简中/繁中/英文三语国际化。
- **桌面端 UI 与排版精修**：统一改用组件库原生栅格与控件（`ZRow`/`ZCol`/`ZSpace`/`ZSwitch`）、修正侧栏收起宽度（`88px`）与真实应用 Logo 展示、修复带标题 `ZCard` 误设 `padding="none"` 导致的贴边问题、修正品牌配色中文名称读取与 4 等分布局、移除首页调试卡片、在无刘海平台完全隐藏刘海设置项并精简跨平台文案。
- **规则引擎与 AI 自学习增强**：修复发件人正则含 `^...$` 锚点或大小写差异导致的误拒（`matches_sender` + 大小写不敏感匹配）；验证码长度范围放宽至 `4..=12` 位且允许 `null`/`0` 不固定长度，全面支持纯数字、大小写混合字母数字与连字符分组验证码（如 `a7k9m2`、`AB12-CD34`、`9F4A7K2B8C`），并引导 AI 优先生成灵活上下文规则。
- **弹窗防阻断修复与开源仓库入口（v1.0.1）**：
  - 将 `otp-popup` 纳入 `capabilities/default.json`，全部浮窗显隐派发回主 UI 线程；启动及隐藏态强制不可抢焦 + 鼠标穿透，展示态 macOS 使用 `orderFrontRegardless` 非激活浮层、Windows 启用 `WS_EX_NOACTIVATE`，并开启 `acceptFirstMouse: true`，彻底解决弹窗影响桌面点击的问题。
  - 桌面端侧栏底部（中英文切换旁）新增 GitHub 图标按钮并在「系统设置 → 节点运行信息」新增开源仓库链接；Android 首页底部同步增加开源仓库跳转卡片（`https://github.com/iceqi/vericode`）。
- **GitHub Actions CI & 全平台发布**：
  - 仓库地址：`https://github.com/iceqi/vericode.git`
  - 新增 [.github/workflows/ci.yml](../../.github/workflows/ci.yml)（前端测试构建 + Rust 全 workspace 测试 + Android 单元测试与 APK 构建）。
  - 新增 [.github/workflows/release.yml](../../.github/workflows/release.yml)（单 macOS Runner 并行产物合并构建 `arm64 + x64` `.dmg`，与 Windows x64 `.msi`/`-setup.exe`、Linux x64 `.deb`/`.rpm`/`.AppImage`、Android `.apk` 及 `SHA256SUMS.txt` 一并自动发布到 GitHub Releases）。

## V1.0 全阶段累计完成项（P1–P8）

- **P1（基础工程）**：仓库初始化、`AGENTS.md`、架构/数据库/协议/安全/UI 规范文档、Rust Workspace（7 个核心 crate + Tauri 2 宿主）、Vue 3 + `@codex-proxy/ui@v0.19.1` 与主题持久化/国际化体系。
- **P2（数据库与配置）**：SQLite + SQLx 12 张核心数据表迁移、`keyring` 系统凭证库（Keychain / Credential Manager / Secret Service）、邮箱配置 CRUD 与应用配置持久化。
- **P3（邮件监听、独立代理与普通规则引擎）**：多邮箱 IMAP `IDLE` / 定时轮询兜底、按邮箱独立配置 HTTP CONNECT / SOCKS5 代理（迁移 `0002_mailbox_proxy.sql`）、指数退避自动重连、`UIDVALIDITY`/`UID` 去重游标、`mail-parser` MIME 与 HTML 规范化、本地基础识别与干扰项过滤；邮箱弹窗支持按常见域名自动补全 IMAP 服务器与默认用户名、中文输入法组合提交刷盘、精确定位缺失项提示与 WKWebView `ZSwitch` 对齐修复。
- **P4（AI 配置与自学习规则引擎）**：OpenAI 兼容 / Ollama 抽象层、`<untrusted_email>` 防注入提示词与 PII 脱敏、严格 JSON Schema 校验、线性时间正则安全检查与当前样本回测、不可变规则版本管理与回滚、AI 统计与规则库页面。
- **P5（桌面通知、提示音、悬浮提示弹窗与 macOS 硬件刘海胶囊）**：系统托盘后台驻留、系统通知、开机启动、剪贴板一键复制、实时倒计时与自动过期清理；通过 AppKit `NSScreen.safeAreaInsets.top` 动态检测 macOS 硬件刘海（有刘海才在刘海胶囊显示，无刘海设备自动跳过）；新增独立置顶无边框桌面提示弹窗（`otp-popup`，`/#/popup`，支持悬停暂停自动隐藏、一键复制与跨工作区浮现）及跨平台原生提示音（`sound_enabled` / `popup_enabled` 持久化开关与试听/预览入口）。
- **P6（局域网通信与设备配对）**：跨端 `v1` 协议、`rcgen` 节点持久化自签 ECDSA 证书（SHA-256 指纹绑定）、`tokio-rustls` + `tokio-tungstenite` WSS 服务端、IPv4 网卡自动/手动/全量监听与 IP 变更自动刷新、mDNS（`_vericode._tcp.local.`）+ UDP `18766` 备用发现、一次性 6 位配对码、256-bit 设备 Token 哈希鉴权、限流去重与设备管理页。
- **P7（Android 短信客户端，已按用户要求调整为全文转发 + 电脑端统一提取）**：
  - Kotlin 原生工程（Gradle KTS + Jetpack Compose Material 3 + Room + WorkManager + OkHttp TLS/WebSocket + AndroidX Security Crypto）。
  - Android 监听 `SMS_RECEIVED` 并重组长短信后，通过局域网 TLS 加密转发完整短信正文（`sms_body`）至所有已启用配对电脑（按需短连接、证书指纹钉扎、每电脑独立短期队列、过期自动清理、DHCP 换 IP 按指纹自动重寻）；配对页面与已配对电脑卡片内置**模拟调试发送**弹窗（支持自定义发件方与短信全文、一键随机验证码、单台/全部电脑直发及走 WorkManager 队列推送验证）。
  - 桌面端 [apps/desktop/src-tauri/src/network/mod.rs](../../apps/desktop/src-tauri/src/network/mod.rs) 统一运行本地规则库（精确/通用规则）、内置识别引擎与可选 AI 自学习完成短信验证码提取、品牌签名识别与通知分发；非验证码短信安全确认（`matched: false`）且不产生误报；同时向后兼容直接携带 `code` 的载荷。
- **P8（多平台测试和发布）**：
  - 新增并执行全维度自动化验证：多模板 OTP 识别准确率与干扰项基准（`crates/rule-engine`）、Prompt Injection 隔离与恶意输出拦截（`crates/ai-engine`）、邮箱密码/AI API Key/设备 Token 零明文落 SQLite 二进制扫描（`crates/storage`）、多轮断线与 `UIDVALIDITY` 变更游标恢复（`crates/email-engine`）、以及端到端局域网安全 + 短信全文提取 + 规则命中 + 去重 + 停用与吊销测试（`vericode-desktop`）。
  - 完善跨平台 Tauri 打包配置（[tauri.conf.json](../../apps/desktop/src-tauri/tauri.conf.json)：`1.0.0`、严格 WebView CSP、通过 Tauri CLI 生成全套 `.icns`/`.ico`/PNG 跨平台应用图标），并完成本机 macOS Release 安装包构建（`Vericode.app`）。
  - 补充一键验证脚本 [scripts/verify.sh](../../scripts/verify.sh)、多平台打包验收与更新机制评估文档 [docs/RELEASE.md](../RELEASE.md)，并全面更新根目录 [README.md](../../README.md) 与 [docs/PROTOCOL.md](../PROTOCOL.md)。

## 最终验证结果

所有测试与构建均在 2026-12-26 执行并通过（零编译警告、零错误）：

| 检查项 | 命令 | 结果 |
|---|---|---|
| Rust 全量单元测试（含 RFC 6238 TOTP 与零明文密钥扫描） | `cargo test --workspace --offline` | 通过（50 passed, 0 failed） |
| Rust 桌面二进制编译 | `cargo build --workspace --offline` | 通过（零警告） |
| 前端单元测试 | `npm --prefix apps/desktop test` | 通过（10 files, 16 passed，含 `totp.test.ts` 与全量 3 语言 i18n 编译回归测试） |
| 前端类型检查与生产构建 | `npm --prefix apps/desktop run build` | 通过（`vue-tsc --noEmit && vite build`） |
| macOS 正式版 `.app` 打包构建 | `npm --prefix apps/desktop run tauri -- build --bundles app -- --offline` | 通过（生成 `target/release/bundle/macos/Vericode.app`） |
| Android 单元测试与 Debug APK 构建 | `ANDROID_HOME=~/Library/Android/sdk JAVA_HOME=/opt/homebrew/opt/openjdk@21 /Users/iceqi/Downloads/gradle-9.9.4/bin/gradle -p apps/android testDebugUnitTest assembleDebug --no-daemon` | 通过（`LanProtocolTest` 5 passed, 0 failed） |
| GitHub Actions 全平台发布（macOS arm64/x64, Windows x64, Linux x64, Android APK） | `v1.1.0` Release Workflow | 自动构建并发布至 GitHub Releases |

## 待实机/目标环境确认项

1. 将生成的 `apps/android/app/build/outputs/apk/debug/app-debug.apk` 安装到 Android 真机，与运行中的 `Vericode.app` 在同一局域网 Wi-Fi 下执行实机配对与短信全文转发联调。
2. 在 Windows / Linux 宿主机或 GitHub Actions 多平台 Runner 上分别执行 `npm --prefix apps/desktop run tauri:build` 产出 `.msi`/`.exe`/`.deb`/`.AppImage` 安装包。
