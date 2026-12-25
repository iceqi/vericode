# Vericode（验码）

**本地优先、AI 辅助学习、规则持续积累的跨设备验证码助手。**

Vericode 自动监听多个邮箱与办公室局域网内已配对的 Android 手机短信，将验证码即时呈现在办公电脑（验证码中心、系统通知、系统托盘与 macOS 刘海胶囊）并支持一键复制。所有数据均保存在本机 SQLite 与系统安全凭证库，**不依赖任何中央业务服务器或云端存储**。

## 核心能力

- **多邮箱自动监听**：支持同时监听多个 IMAP 邮箱（SSL/TLS / STARTTLS），优先使用 IMAP `IDLE` 并在不支持时自动切换轮询兜底；具备指数退避断线重连与 `UIDVALIDITY`/`UID` 去重游标。
- **AI 自学习邮件/短信解析规则**：AI 仅作为结构化规则生成器，而非实时逐条解析器。首次遇到未知模板时生成结构化规则，经严格 JSON Schema 校验、线性时间正则安全检查、干扰项过滤与当前样本回测后沉淀至本地规则库，后续同类消息直接使用本地规则，不再调用 AI。支持 OpenAI 兼容 API 与本地 Ollama，支持规则版本管理与一键回滚。
- **Android 短信加密转发 + 桌面端统一提取**：Android 客户端不保持永久长连接，收到短信后通过局域网 `TCP + TLS + WebSocket`（mDNS + UDP 18766 备用发现、证书 SHA-256 指纹钉扎、每设备独立 Token）将完整短信正文加密转发至已配对电脑，由电脑端统一运行本地规则库、内置识别引擎与可选 AI 学习完成验证码提取。支持多部手机与多台独立电脑，单台电脑离线不影响其他电脑。
- **现代桌面体验与 macOS 刘海验证码胶囊**：基于 Rust + Tauri 2 + Vue 3 + `codex-proxy-ui`，提供浅色/深色/跟随系统与预置主题、多语言（简体中文 / 繁體中文 / English）、系统托盘后台驻留、开机启动、验证码实时倒计时、一键复制、到期自动清理，以及 macOS 顶部刘海区域胶囊弹窗提示。
- **严格隐私与安全边界**：邮箱密码、AI API Key、设备原始 Token 均由操作系统凭证库（macOS Keychain / Windows Credential Manager / Linux Secret Service / Android Keystore）保护，绝不以明文写入 SQLite 或普通日志。

## 项目结构

```text
vericode/
├── apps/
│   ├── desktop/              # Tauri 2 + Vue 3 桌面端（Windows / macOS / Linux）
│   └── android/              # Kotlin 原生 Android 短信转发客户端
├── crates/                   # Rust 模块化核心业务 crate
│   ├── core/                 # 领域模型、跨端协议封装与统一错误类型
│   ├── email-engine/         # IMAP IDLE/轮询监听、重连与 MIME 规范化
│   ├── rule-engine/          # 本地规则匹配、安全校验、回测与内置启发式识别
│   ├── ai-engine/            # OpenAI 兼容 / Ollama 抽象与防注入提示词
│   ├── network-engine/       # 局域网自签 TLS/WSS 服务端、网卡检测与 mDNS/UDP 发现
│   ├── device-manager/       # 一次性配对码、256-bit Token 哈希与限流防重放
│   └── storage/              # SQLite + SQLx 12 表迁移与 OS 凭证存储抽象
├── shared/
│   └── protocol/             # 局域网 v1 消息协议 JSON Schema
├── docs/                     # PRD、架构、数据库、协议、安全、UI、发布与交接文档
└── scripts/                  # 多平台验证脚本
```

## 快速开始

### 1. 环境准备

- **桌面端**：Rust (`cargo` / `rustc`)、Node.js 22+ & npm、对应平台的 Tauri 2 系统构建依赖
- **Android 端**：JDK 17+、Android SDK（API 35）或 Android Studio Ladybug+

### 2. 开发与运行

```bash
# 安装桌面前端依赖
npm --prefix apps/desktop install

# 启动桌面端开发模式（Tauri + Vite）
npm --prefix apps/desktop run tauri:dev

# 运行一键全量测试与构建检查
./scripts/verify.sh
```

### 3. 打包发布

```bash
# 构建当前平台桌面安装包（macOS .dmg/.app、Windows .msi/.exe、Linux .deb/.AppImage）
npm --prefix apps/desktop run tauri:build

# 构建 Android 客户端 APK（需 JDK 17+ 与 Android SDK）
cd apps/android && gradle testDebugUnitTest assembleDebug
```

## 使用指引

1. **添加邮箱**：在桌面端「邮箱管理」填写 IMAP 信息并测试连接，开启监听后即可在后台自动接收验证码邮件。
2. **配置 AI（可选）**：在「AI 配置」添加 OpenAI 兼容服务或本地 Ollama 并测试连接；未配置 AI 时内置规则与手动规则仍完全可用。
3. **配对 Android 手机**：确保手机与电脑处于同一局域网 Wi-Fi，在桌面端「设备管理」点击「添加设备」获取一次性 6 位配对码或 `vericode://pair?...` 配对链接；在 Android 端扫描局域网或粘贴链接完成配对并授予短信接收权限即可。
4. **规则管理与回滚**：在「解析规则库」查看 AI 学习与手动维护的规则、在线回测、启用/停用或回滚至任意历史版本。

## 文档导航

- [产品需求与技术开发规格 (PRD V1.2)](docs/PRD.md)
- [系统架构设计](docs/ARCHITECTURE.md)
- [数据库设计](docs/DATABASE.md)
- [局域网通信协议](docs/PROTOCOL.md)
- [安全设计规范](docs/SECURITY.md)
- [UI 与主题规范](docs/UI_THEME.md)
- [多平台测试、打包与更新机制评估](docs/RELEASE.md)
- [Android 客户端说明](apps/android/README.md)
- [开发交接文档](docs/development/HANDOFF.md)
- [开发规范 (AGENTS.md)](AGENTS.md)
