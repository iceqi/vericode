# Vericode Android 客户端（Kotlin 原生）

Vericode Android 端负责在手机本地监听新短信，并通过办公室局域网将完整短信内容加密推送到已配对的办公电脑，由桌面端统一运行本地解析规则、内置识别引擎与可选 AI 自学习提取验证码。

## 核心设计原则

- **不保持永久长连接**：仅在收到短信、执行配对或连接测试时按需建立短连接（`TCP + TLS + WebSocket`），完成后立即断开。
- **全文加密转发、桌面端统一提取**：`SmsBroadcastReceiver` 重组长短信后通过局域网 TLS 加密发送完整 `sms_body` 与发送方，由桌面端完成验证码提取、规则沉淀与通知；全程不经过任何云端服务器，也不在普通日志中记录短信内容或凭证。
- **独立多电脑推送**：每台已配对电脑拥有独立的 `PendingOtpDeliveryEntity` 队列条目与启停开关，单台电脑离线不影响其他电脑接收。
- **证书指纹钉扎与加密凭证**：每台电脑的自签名 ECDSA 证书 SHA-256 指纹固定校验；设备原始 Token 存放在 Android Keystore 保护的 `EncryptedSharedPreferences`，不写入明文 SQLite。
- **过期停止重试与自动清理**：待发短信默认仅在本地队列短期保留 10 分钟，WorkManager 在网络恢复后有限次指数退避重试，超过有效期即刻停止发送并删除；桌面端 DHCP 变更 IP 时，支持按已钉扎证书指纹自动重新发现并更新地址。

## 目录结构

```text
apps/android/
├── settings.gradle.kts
├── build.gradle.kts
├── gradle.properties
├── gradle/wrapper/gradle-wrapper.properties
└── app/
    ├── build.gradle.kts
    ├── proguard-rules.pro
    └── src/
        ├── main/
        │   ├── AndroidManifest.xml
        │   ├── res/values/{strings.xml,themes.xml}
        │   └── java/dev/vericode/android/
        │       ├── VericodeApp.kt
        │       ├── sms/SmsBroadcastReceiver.kt
        │       ├── data/{Entities.kt,Dao.kt,VericodeDatabase.kt,DeviceTokenStore.kt}
        │       ├── network/{LanProtocol.kt,PinnedTlsSocketFactory.kt,LanWebSocketClient.kt,LanDiscoveryManager.kt}
        │       ├── worker/{PendingDeliveryCoordinator.kt,OtpDeliveryWorker.kt}
        │       └── ui/{MainActivity.kt,VericodeScreens.kt}
        └── test/java/dev/vericode/android/
            └── LanProtocolTest.kt
```

## 权限与发布政策评估（PRD 9.4）

Android 端严格遵循最小权限原则：

- `RECEIVE_SMS`：用于接收系统 `SMS_RECEIVED` 广播并转发至已配对办公电脑，不申请 `READ_SMS`、`SEND_SMS` 或通讯录等无关权限。
- `INTERNET` / `ACCESS_NETWORK_STATE` / `ACCESS_WIFI_STATE` / `CHANGE_WIFI_MULTICAST_STATE`：用于局域网 mDNS / UDP 发现与 TLS WebSocket 推送。
- `POST_NOTIFICATIONS`：仅用于可选本地通知提醒。

**分发策略说明**：

- **个人侧载 / 企业内部分发（APK）**：直接安装并在首次打开时授予运行时 `RECEIVE_SMS` 权限即可使用，不绕过任何 Android 系统安全机制。
- **Google Play 商店分发**：`RECEIVE_SMS` 属于 Google Play 受限敏感权限，若计划上架 Play 商店，需单独提交 Core Functionality 审核说明（或提供基于 `NotificationListenerService` 的商店兼容变体）；V1 优先面向个人侧载与局域网自部署场景。

## 本地构建与单元测试

前置要求：**JDK 17+** 与 **Android SDK（API 35）**（或直接使用 Android Studio Ladybug+ 打开 `apps/android` 目录）。

```bash
cd apps/android

# 运行本地 Kotlin 单元测试（局域网 v1 短信全文转发协议与配对解析）
gradle testDebugUnitTest

# 构建 Debug APK
gradle assembleDebug
```
