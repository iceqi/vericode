# Vericode 数据库设计

每台桌面电脑独立维护本地 SQLite 数据库（通过 SQLx 迁移管理，时间字段统一使用 UTC ISO-8601 或 Unix UTC 时间戳，P2 阶段落地完整迁移脚本）。

## 1. 表结构规划

| 表名 | 用途 | 关键索引 / 约束 |
|---|---|---|
| `app_settings` | 应用全局配置（键值或结构化配置：保留时长、局域网端口、网卡模式、开机启动、日志级别等） | `PRIMARY KEY (key)` |
| `email_accounts` | 邮箱账号配置（不含密码明文，仅保存系统凭证存储引用键 `secret_ref`） | `UNIQUE (email_address)`、`INDEX (enabled)` |
| `email_cursors` | 邮箱监听游标（`account_id`、`folder`、`uidvalidity`、`last_uid`、`updated_at`） | `UNIQUE (account_id, folder)` |
| `otp_records` | 短期验证码记录（来源类型、来源名、发送方、主题、接收时间、过期时间、复制状态、关联邮箱/规则） | `INDEX (expires_at)`、`INDEX (received_at DESC)` |
| `ai_providers` | AI 提供商配置（类型、Base URL、Model、超时、重试、学习开关、自动启用开关；不含 API Key 明文） | `INDEX (enabled)` |
| `ai_learning_logs` | AI 学习调用统计与审计（脱敏摘要、结果状态、耗时、错误码、关联规则与版本） | `INDEX (created_at DESC)`、`INDEX (status)` |
| `parsing_rules` | 本地解析规则主表（规则名、来源标识、状态、当前版本号、命中/失败/学习计数、最近命中时间） | `INDEX (status)`、`UNIQUE (rule_name)` |
| `parsing_rule_versions` | 解析规则历史版本（不可变快照：匹配条件 JSON、提取配置 JSON、有效期、置信度、来源） | `UNIQUE (rule_id, version)` |
| `parsing_rule_tests` | 规则回测与人工测试记录（验证状态、提取结果摘要、测试时间） | `INDEX (rule_id, created_at DESC)` |
| `devices` | 已配对设备信息（设备 ID、名称、平台、最后 IP、最后连接时间、是否允许接收） | `PRIMARY KEY (id)` |
| `device_tokens` | 设备认证 Token 哈希与撤销状态（仅存哈希或引用，支持独立吊销） | `UNIQUE (token_hash)`、`INDEX (device_id)` |
| `message_delivery_logs` | 局域网消息去重与投递记录（`message_id`、`device_id`、`received_at`、`expires_at`） | `UNIQUE (message_id)`、`INDEX (expires_at)` |

## 2. 数据安全与生命周期规则

1. **零明文凭证**：邮箱授权密码、AI API Key、设备私钥/原始 Token 均存入系统凭证库（macOS Keychain / Windows Credential Manager / Linux Secret Service），SQLite 仅保存非敏感元数据或引用键。
2. **短期留存**：`otp_records` 默认保留 10 分钟（邮件明确给出有效期时在合理上下限内优先采用）；启动时与运行期间定时清理过期记录。
3. **正文不落盘**：默认不长期保存完整邮件正文或短信正文。
4. **级联与保留策略**：
   - 删除邮箱时清理其游标与系统凭证，并明确处理关联的 `otp_records` 外键（`ON DELETE SET NULL`）。
   - 删除设备时立即吊销其所有 `device_tokens`。
   - 更新规则时新增 `parsing_rule_versions` 记录，不覆盖历史版本，支持随时回滚。
