# Vericode V1.0 多平台测试、打包与更新机制评估

## 0. GitHub Actions 自动化构建与发布（推荐）

仓库已内置两套 GitHub Actions 工作流：

- **持续集成**：[.github/workflows/ci.yml](../.github/workflows/ci.yml) — 每次推送到 `main` 或发起 PR 时自动运行前端单元测试/构建、Rust 全 workspace 测试、Android 单元测试与 Debug APK 构建。
- **全平台发布打包**：[.github/workflows/release.yml](../.github/workflows/release.yml) — 推送 `v*` 标签（例如 `git tag v1.0.0 && git push origin v1.0.0`）或在 Actions 页面手动点击 `Run workflow` 时，并行构建全平台安装包并自动发布到 GitHub Releases（附 `SHA256SUMS.txt`）：
  - **macOS Apple Silicon**：`*_aarch64.dmg`
  - **macOS Intel**：`*_x64.dmg`
  - **Windows x64**：`*-setup.exe` / `*.msi`
  - **Linux x64**：`*.deb` / `*.rpm` / `*.AppImage`
  - **Android**：`Vericode_<version>_android.apk`（未配置签名 Secret 时自动使用调试签名以便直接侧载安装；配置 `ANDROID_KEYSTORE_BASE64`、`ANDROID_KEYSTORE_PASSWORD`、`ANDROID_KEY_ALIAS`、`ANDROID_KEY_PASSWORD` 后自动切换为正式签名）

## 1. 本地多平台打包指南

### macOS（Apple Silicon / Intel）

前置依赖：Xcode Command Line Tools、Rust toolchain、Node.js 22+。

```bash
cd apps/desktop
npm install
npm run tauri:build
```

产物位于 `target/release/bundle/macos/Vericode.app` 与 `target/release/bundle/dmg/`。

> macOS 特性说明：桌面端内置无边框透明顶栏窗口（`notch-hud`），收到新验证码时在屏幕顶部居中（刘海区域两侧）展示来源、验证码、倒计时与一键复制按钮，可在「系统设置」中开关或预览。

### Windows（10 / 11）

前置依赖：Visual Studio Build Tools（MSVC）、WebView2 Runtime、Rust toolchain、Node.js 22+。

```powershell
cd apps/desktop
npm install
npm run tauri:build
```

产物位于 `target\release\bundle\msi\` 与 `target\release\bundle\nsis\`。邮箱密码与 AI API Key 自动存储于 Windows Credential Manager。

### Linux（Ubuntu / Fedora / Arch）

前置依赖：Tauri 2 Linux 系统库（`libwebkit2gtk-4.1-dev`、`libayatana-appindicator3-dev`、`libsecret-1-dev`、`pkg-config` 等）、Rust toolchain、Node.js 22+。

```bash
cd apps/desktop
npm install
npm run tauri:build
```

产物位于 `target/release/bundle/deb/` 与 `target/release/bundle/appimage/`。凭据通过系统 Secret Service（GNOME Keyring / KWallet）保存。

### Android（Kotlin 原生）

前置依赖：JDK 17+、Android SDK（API 35）或 Android Studio Ladybug+。

```bash
cd apps/android
gradle testDebugUnitTest
gradle assembleRelease
```

签名发布 APK 需在本地配置 keystore（切勿将签名私钥提交至版本库）。

## 2. V1.0 多平台验收测试清单

| 类别 | 验收项 | 验证方式 |
|---|---|---|
| **基础启动与 UI** | macOS / Windows / Linux 正常启动，浅色/深色/跟随系统/预置主题重启恢复，中英文切换正常 | 桌面端构建 + 前端 Vitest (`theme.test.ts`) + 手动实机确认 |
| **邮箱监听与断线恢复** | 多邮箱独立监听，IMAP IDLE + 轮询兜底，网络中断指数退避重连，重启后恢复游标且不重复处理 | `vericode-email-engine` 单元测试（含断线恢复与 `UIDVALIDITY` 变更）+ 真实邮箱测试 |
| **AI 规则学习与准确率** | 首次未知模板调用 AI 生成结构化规则 -> Schema 校验 -> 安全检查 -> 回测 -> 保存；同类邮件直接走本地规则且不再调用 AI；支持版本回滚；AI 不可用时本地规则照常运行 | `vericode-ai-engine`、`vericode-rule-engine` 准确率基准与防注入测试、`vericode-storage` 版本回滚测试 |
| **短信全文转发与桌面提取** | Android 监听 `SMS_RECEIVED`，局域网 TLS 加密转发完整短信正文至已配对电脑；电脑端依次匹配本地规则、内置识别引擎与可选 AI 学习提取验证码；非验证码短信安全确认且不产生误报；多电脑独立队列互不影响 | `vericode-desktop` `network::tests` 端到端安全与全文提取测试 + Android `LanProtocolTest` |
| **局域网通信与稳定性** | TCP + TLS + WebSocket 加密通道、mDNS + UDP 18766 备用发现、DHCP 换 IP 自动刷新与重新发现、未配对/已吊销设备严格拒绝、消息防重放与 `message_id` 去重 | `vericode-network-engine` 真实 TLS+WSS 回环集成测试 + `vericode-device-manager` 限流与配对码测试 |
| **安全与隐私** | 邮箱密码、AI API Key、设备原始 Token 零明文落 SQLite、零明文输出普通日志；验证码到期自动清理 | `vericode-storage` SQLite 二进制扫描零明文泄露测试 + 日志审计 + Tauri 严格 CSP |

## 3. 更新机制评估

为严守 Vericode **“本地优先、无中央业务服务器”** 的产品定位，对桌面端与 Android 端更新方案评估如下：

| 方案 | 优点 | 缺点 / 风险 | V1 结论 |
|---|---|---|---|
| **静态签名发布清单（GitHub Releases + Tauri Updater Ed25519 公钥验签）** | 无需自建业务服务器；离线构建与离线签名；客户端仅在用户主动点击“检查更新”时请求静态 JSON 与签名包，不收集任何用户数据或设备指纹 | 需维护离线 Ed25519 发布私钥与 CI 发布流程 | **推荐用于 V1.1+**（默认关闭静默自动联网，提供手动触发的签名更新检查） |
| **GitHub Releases 手动下载安装包 + SHA-256 校验** | 零后台联网行为、零额外依赖、适合内网/离线办公环境 | 需用户手动下载覆盖安装 | **V1.0 采用** |
| **自建中央更新/推送服务器** | 控制力强 | 违背“不引入中央业务服务器”红线，增加运维与隐私风险 | **明确不采用** |

Android 端 V1 面向个人侧载与局域网自部署场景，通过签名 APK 与 SHA-256 校验分发；若后续计划上架 Google Play，需按 Google Play SMS 权限政策单独评估并提交核心功能说明。
