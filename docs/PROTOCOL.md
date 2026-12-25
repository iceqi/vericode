# Vericode 局域网通信协议

## 1. 传输与发现

- **传输层**：TCP + TLS 1.3 + WebSocket（默认端口 `18765`，支持用户自定义）
- **服务发现**：优先使用 mDNS（`_vericode._tcp.local.`），备用局域网 UDP 广播（端口 `18766`，探测载荷 `VERICODE_DISCOVER_V1`）；支持手动输入 IP + 端口或粘贴 `vericode://pair?...` 链接连接
- **连接模型**：Android 客户端不维持永久长连接，收到短信或配对时按需建立 TLS/WebSocket 连接，确认后立即关闭

## 2. 统一消息封装（Version 1）

所有消息均为 JSON，且限制单帧最大字节数（默认 16 KiB）以防资源滥用。Android 端转发完整短信正文（`sms_body`），由桌面端统一运行本地规则库、基础识别引擎与可选 AI 自学习完成验证码提取（同时向后兼容直接携带 `code` 的载荷）：

```json
{
  "version": 1,
  "message_id": "019412ab-1234-7abc-8def-0123456789ab",
  "device_id": "android-device-uuid",
  "token": "<device-token>",
  "type": "otp.received",
  "timestamp": 1798000000,
  "expires_at": 1798000600,
  "payload": {
    "source": "sms",
    "sender": "10690001",
    "sms_body": "【示例云】您的登录验证码为：583921，5分钟内有效，请勿泄露。"
  }
}
```

> 安全约束：短信全文与验证码仅在局域网 TLS 加密通道中传输，严禁写入普通日志，桌面端提取完成后不长期留存短信原文。

## 3. 消息类型规划

| Type | 方向 | 说明 |
|---|---|---|
| `pair.request` | Android → PC | 携带一次性 6 位配对码、设备名称与平台标识发起配对 |
| `pair.response` | PC → Android | 返回配对确认结果、设备 ID、独立访问 Token 与节点证书 SHA-256 指纹 |
| `otp.received` | Android → PC | 推送完整短信正文（`sms_body`）与发送方元数据，由桌面端提取验证码并入库通知 |
| `ack` | PC → Android | 针对指定 `message_id` 的确认响应（含 `deduplicated` 与可选 `matched` 标记） |
| `error` | PC → Android | 携带结构化错误码（如 `UNAUTHORIZED`、`DEVICE_DISABLED`、`INVALID_INPUT`、`RATE_LIMITED`） |
| `ping` / `pong` | Android ↔ PC | 手动连接测试与连通性校验 |

## 4. 幂等与防重放

1. 服务端校验 `timestamp` 与本地时钟偏移窗口（允许 ±300 秒）以及 `expires_at` 是否已过期。
2. 通过 `message_id` 执行幂等去重，重复送达返回 `ack`（`deduplicated: true`），不重复弹通知。
3. 除 `pair.request` 与 `ping` 外，所有业务消息必须在 TLS 握手后携带有效且未吊销的设备 Token 进行认证。
