# Vericode 系统架构设计

## 1. 总体架构

Vericode 采用**本地优先、去中心化节点**架构：每台桌面电脑是完全独立的运行节点，Android 手机通过局域网将短信验证码推送给一台或多台已配对的电脑，不依赖任何中央业务服务器或公网中继。

```text
                       Vericode
                           |
              +------------+------------+
              |                         |
       桌面端 (Tauri 2)            Android (Kotlin)
              |                         |
   +----------+----------+         短信接收 / 本地提取
   |          |          |              |
 Email     Rule/AI    Network     短期暂存 + 有限重试
 Engine    Engine     Engine            |
   |          |          |              |
   +----------+----------+              |
              |                         |
       Storage (SQLite +                |
       System Keychain)                 |
              |                         |
       OTP Manager &                    |
       Desktop Notification <---- TLS/WebSocket ----+
```

## 2. 分层与模块边界

### 2.1 Rust Workspace（`crates/`）

| Crate | 包名 | 核心职责 |
|---|---|---|
| `crates/core` | `vericode-core` | 统一错误类型（`VericodeError`）、领域值对象、配置模型、时间与脱敏工具 |
| `crates/storage` | `vericode-storage` | SQLite/SQLx 迁移与仓储实现、系统凭证存储（Keychain/Credential Manager/Secret Service）抽象 |
| `crates/email-engine` | `vericode-email-engine` | 多邮箱 IMAP IDLE 监听、轮询兜底、自动重连、UID/UIDVALIDITY 游标、MIME 解析与正文规范化 |
| `crates/rule-engine` | `vericode-rule-engine` | 本地规则匹配、基础候选识别、正则安全检查（防灾难性回溯）、回测校验、规则版本与回滚 |
| `crates/ai-engine` | `vericode-ai-engine` | AI Provider 抽象（OpenAI 兼容 / Ollama）、Prompt 隔离构造、结构化规则输出解析与 Schema 校验 |
| `crates/network-engine` | `vericode-network-engine` | 局域网 TCP + TLS + WebSocket 服务端、mDNS 服务注册、UDP 备用发现、网卡与 IP 变更重绑定 |
| `crates/device-manager` | `vericode-device-manager` | 设备配对流程（一次性配对码/二维码）、设备身份、Token 颁发与撤销、防重放与频率限制 |

### 2.2 Tauri 桌面端（`apps/desktop`）

- **`apps/desktop/src-tauri`**：
  - `commands/`：仅作 IPC 适配层，负责参数校验、调用后端 service/crate 并将 `VericodeError` 转换为前端可消费的结构化错误响应，不堆积业务逻辑。
  - `services/`：应用级编排与后台生命周期管理（邮箱监听调度、验证码定时清理、局域网服务启停）。
  - `email/`、`ai/`、`rules/`、`network/`、`device/`、`notification/`、`storage/`：面向桌面宿主的状态与桥接适配层。
- **`apps/desktop/src`（Vue 3 + TypeScript + `codex-proxy-ui`）**：
  - `router/`：6 个主业务路由（验证码中心、邮箱管理、AI 配置、AI 解析规则库、设备管理、系统设置）。
  - `stores/`：Pinia 状态管理（主题、语言、应用信息、后续各业务模块状态），业务数据与 UI 状态分离。
  - `services/`：Tauri `invoke` 封装与统一错误映射，禁止前端直接访问数据库。
  - `views/` & `components/`：基于 `@codex-proxy/ui` 的页面与少量业务组件。
  - `i18n/`：Vue I18n Composition API，与 `ZConfigProvider` 同步语言。

## 3. 核心解耦原则

1. **AI 与规则引擎解耦**：`vericode-rule-engine` 不依赖 `vericode-ai-engine`。本地规则与基础识别器在无网络或未配置 AI 时均可完整工作。
2. **后台服务与前端解耦**：邮箱监听、验证码过期清理与局域网通信运行在 Rust Tokio 后台任务中，不依赖前端窗口是否打开。
3. **统一错误契约**：所有 Rust 业务错误映射为带有稳定 `code`（如 `INVALID_INPUT`、`STORAGE_ERROR`、`IPC_UNAVAILABLE`）与安全 `message` 的 `ErrorEnvelope`，不向前端或日志泄露敏感信息。
