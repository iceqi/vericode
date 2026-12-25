# AGENTS.md — Vericode 开发规范

本文件为所有在本仓库开展开发工作的 AI Agent 与开发者提供强制性工程规范。

## 一、任务执行流程

1. **开始任务前阅读文档**：优先阅读 [docs/PRD.md](docs/PRD.md)、相关技术设计文档（`ARCHITECTURE.md` / `DATABASE.md` / `PROTOCOL.md` / `SECURITY.md` / `UI_THEME.md`）以及交接文档 [docs/development/HANDOFF.md](docs/development/HANDOFF.md)。
2. **先检查现有代码**：修改前先核实已有目录结构、模块边界与实现细节，禁止盲目重写。
3. **交接文档更新**：每个阶段或功能任务开始前与结束后，必须更新 `docs/development/HANDOFF.md`，记录当前阶段、已完成项、验证结果、遗留问题与下一步计划。
4. **单一职责**：每次任务保持目标聚焦，小步迭代，避免把无关重构混入同一变更。
5. **测试验证**：修改完成后必须运行对应的 Rust / 前端单元测试与构建验证；**严禁为了通过测试而删除、注释或弱化有效测试**。

## 二、技术栈与依赖红线

6. **禁止擅自变更已确认的技术选型**：
   - 桌面端：Rust + Tauri 2 + Vue 3 + Vite + Pinia + Vue I18n + `codex-proxy-ui`
   - 数据库：SQLite + SQLx
   - 异步运行时：Tokio
   - 邮件：IMAP + `mail-parser`
   - 局域网通信：TCP + TLS + WebSocket + mDNS（UDP 广播备用）
   - Android：Kotlin 原生
7. **禁止随意增加依赖**：新增任何 Rust crate 或 npm 依赖前必须确认其必要性与长期维护性。
8. **严禁引入 Arco Design Vue**：前端统一使用 `codex-proxy-ui`（`@codex-proxy/ui`），不得混用第二套组件库，也不得自行拼装平行样式体系。
9. **以 `codex-proxy-ui` 实际源码与公开 API 为准**：
   - 固定其具体版本或 Git commit，不跟随不确定的主分支漂移。
   - 不确定组件名、Props、插槽或主题 API 时，先检查已安装包的源码和导出入口，严禁编造不存在的组件或属性。
   - 复用其主题系统与已有组件（按钮、输入框、表格、弹窗、通知、侧栏等），不重复造通用组件。
   - 业务专属组件必须遵循组件库的无边设计、Token 体系与视觉约定，严禁随意硬编码颜色。

## 三、架构与安全红线

10. **Rust 业务逻辑模块化**：
    - 核心能力拆分至 `crates/` 下各独立 crate（`core` / `email-engine` / `rule-engine` / `ai-engine` / `network-engine` / `device-manager` / `storage`）。
    - `apps/desktop/src-tauri/src/commands/` 仅做 Tauri IPC 入参校验、服务调用与错误序列化，不堆积业务逻辑。
    - 前端不得直接访问 SQLite 数据库。
11. **AI 引擎与规则引擎解耦**：
    - 本地规则引擎必须能够脱离 AI 独立运行。
    - 邮件正文属于不可信输入；AI 输出必须经过本地 JSON Schema 校验、正则安全检查与当前邮件回测，严禁直接执行 AI 输出代码或无条件覆盖既有规则。
12. **敏感数据保护**：
    - 严禁在普通日志（stdout/stderr/文件日志）中记录验证码、邮箱密码、AI API Key、设备 Token 或完整邮件/短信正文。
    - 敏感凭证必须使用系统凭证存储（macOS Keychain / Windows Credential Manager / Linux Secret Service），不得明文落库。
13. **架构边界（V1 严守）**：
    - 严禁引入中央业务服务器或云端验证码存储。
    - 严禁将 Tailscale 设为必需依赖。
    - 不提前实现 V1 明确排除的功能（如完整邮件客户端、云账号体系、iPhone 客户端、公网中继等）。

## 四、界面与文案规范

14. **简洁、现代、紧凑**：页面尽快进入数据、筛选与操作，避免大字报、装饰边框和无意义分隔线。
15. **文案规范**：界面文案简洁易懂，标题、标签、按钮、提示和错误文案结尾不加句号；遵守 `docs/UI_THEME.md` 与 `codex-proxy-ui` 国际化约定。
16. **无障碍与动态效果**：保留键盘焦点与错误提示，尊重 `prefers-reduced-motion`。
