package dev.vericode.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.vericode.android.AppContainer
import dev.vericode.android.data.PairedDesktopEntity
import dev.vericode.android.data.PendingOtpDeliveryEntity
import dev.vericode.android.network.DiscoveredDesktop
import dev.vericode.android.network.LanProtocol
import dev.vericode.android.network.LanResponse
import kotlinx.coroutines.launch
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID
import kotlin.random.Random

private const val REPOSITORY_URL = "https://github.com/iceqi/vericode"

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VericodeHomeScreen(
    container: AppContainer,
    hasSmsPermission: Boolean,
    defaultDeviceName: String,
    onRequestSmsPermission: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val snackbarHostState = remember { SnackbarHostState() }
    val uriHandler = LocalUriHandler.current

    val desktops by container.database.pairedDesktopDao().observeAll().collectAsState(initial = emptyList())
    val pendingCount by container.database.pendingOtpDeliveryDao().observePendingCount().collectAsState(initial = 0)
    val recentDeliveries by container.database.pendingOtpDeliveryDao().observeRecent().collectAsState(initial = emptyList())

    var showPairDialog by remember { mutableStateOf(false) }
    var debugDialogOpen by remember { mutableStateOf(false) }
    var debugTargetDesktop by remember { mutableStateOf<PairedDesktopEntity?>(null) }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("验码 Vericode") },
                actions = {
                    if (desktops.isNotEmpty()) {
                        TextButton(
                            onClick = {
                                debugTargetDesktop = null
                                debugDialogOpen = true
                            },
                        ) {
                            Text("模拟发送")
                        }
                    }
                    TextButton(onClick = { showPairDialog = true }) {
                        Text("添加电脑")
                    }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbarHostState) },
    ) { innerPadding ->
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item {
                SmsPermissionCard(
                    hasSmsPermission = hasSmsPermission,
                    onRequestPermission = onRequestSmsPermission,
                )
            }

            item {
                QueueStatusCard(
                    pendingCount = pendingCount,
                    onRetryNow = {
                        container.deliveryCoordinator.scheduleImmediateDelivery()
                        scope.launch { snackbarHostState.showSnackbar("已触发待发队列重试") }
                    },
                    onPurgeExpired = {
                        scope.launch {
                            val removed = container.deliveryCoordinator.purgeExpired()
                            snackbarHostState.showSnackbar("已清理 $removed 条过期记录")
                        }
                    },
                )
            }

            item {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "已配对电脑 (${desktops.size})",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                    FilledTonalButton(onClick = { showPairDialog = true }) {
                        Text("配对新电脑")
                    }
                }
            }

            if (desktops.isEmpty()) {
                item {
                    Card(
                        modifier = Modifier.fillMaxWidth(),
                        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
                    ) {
                        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text("尚未配对任何电脑", style = MaterialTheme.typography.titleSmall)
                            Text(
                                "在办公室同一 Wi-Fi 下打开桌面端“设备管理”并点击添加设备，然后在此扫描或输入配对码",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            } else {
                items(desktops, key = { it.id }) { desktop ->
                    PairedDesktopCard(
                        desktop = desktop,
                        onToggleEnabled = { enabled ->
                            scope.launch {
                                container.database.pairedDesktopDao().setEnabled(desktop.id, enabled)
                            }
                        },
                        onTestConnection = {
                            scope.launch {
                                val res = container.wsClient.ping(
                                    host = desktop.host,
                                    port = desktop.port,
                                    expectedFingerprint = desktop.certFingerprint.ifBlank { null },
                                )
                                res.fold(
                                    onSuccess = { exchange ->
                                        when (val resp = exchange.response) {
                                            is LanResponse.Pong -> {
                                                container.database.pairedDesktopDao().updateStatus(
                                                    id = desktop.id,
                                                    connectedAt = System.currentTimeMillis() / 1000L,
                                                    status = PairedDesktopEntity.STATUS_REACHABLE,
                                                    error = null,
                                                )
                                                snackbarHostState.showSnackbar("连接正常: ${resp.nodeName}")
                                            }
                                            is LanResponse.Error -> {
                                                container.database.pairedDesktopDao().updateStatus(
                                                    id = desktop.id,
                                                    connectedAt = null,
                                                    status = PairedDesktopEntity.STATUS_OFFLINE,
                                                    error = resp.message,
                                                )
                                                snackbarHostState.showSnackbar("连接异常: ${resp.message}")
                                            }
                                            else -> snackbarHostState.showSnackbar("桌面端返回未知响应")
                                        }
                                    },
                                    onFailure = { ex ->
                                        val msg = ex.message ?: "无法连接到局域网桌面端"
                                        container.database.pairedDesktopDao().updateStatus(
                                            id = desktop.id,
                                            connectedAt = null,
                                            status = PairedDesktopEntity.STATUS_OFFLINE,
                                            error = msg,
                                        )
                                        snackbarHostState.showSnackbar("连接失败: $msg")
                                    },
                                )
                            }
                        },
                        onDebugSend = {
                            debugTargetDesktop = desktop
                            debugDialogOpen = true
                        },
                        onUnpair = {
                            scope.launch {
                                container.tokenStore.deleteToken(desktop.id)
                                container.database.pairedDesktopDao().deleteById(desktop.id)
                                snackbarHostState.showSnackbar("已移除 ${desktop.nodeName}")
                            }
                        },
                    )
                }
            }

            if (recentDeliveries.isNotEmpty()) {
                item {
                    Text(
                        text = "近期推送状态",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
                items(recentDeliveries.take(8), key = { it.id }) { delivery ->
                    DeliveryRecordRow(delivery = delivery, desktops = desktops)
                }
            }

            item {
                Card(
                    modifier = Modifier.fillMaxWidth(),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 14.dp, vertical = 12.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(
                            modifier = Modifier.weight(1f),
                            verticalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            Text("开源仓库", style = MaterialTheme.typography.labelLarge)
                            Text(
                                text = REPOSITORY_URL,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        TextButton(
                            onClick = {
                                runCatching { uriHandler.openUri(REPOSITORY_URL) }
                                    .onFailure {
                                        scope.launch { snackbarHostState.showSnackbar("无法打开浏览器") }
                                    }
                            },
                        ) {
                            Text("打开")
                        }
                    }
                }
            }

            item { Spacer(modifier = Modifier.height(16.dp)) }
        }
    }

    if (showPairDialog) {
        PairDesktopDialog(
            container = container,
            defaultDeviceName = defaultDeviceName,
            onDismiss = { showPairDialog = false },
            onPaired = { nodeName ->
                showPairDialog = false
                scope.launch { snackbarHostState.showSnackbar("已成功配对: $nodeName") }
            },
        )
    }

    if (debugDialogOpen) {
        DebugSendSmsDialog(
            container = container,
            targetDesktop = debugTargetDesktop,
            allDesktops = desktops,
            onDismiss = { debugDialogOpen = false },
            onFinished = { summary ->
                scope.launch { snackbarHostState.showSnackbar(summary) }
            },
        )
    }
}

@Composable
private fun SmsPermissionCard(
    hasSmsPermission: Boolean,
    onRequestPermission: () -> Unit,
) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(
            containerColor = if (hasSmsPermission) {
                MaterialTheme.colorScheme.secondaryContainer
            } else {
                MaterialTheme.colorScheme.errorContainer
            },
        ),
    ) {
        Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                text = if (hasSmsPermission) "短信验证码监听已就绪" else "需要授予短信接收权限",
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = "收到短信后通过局域网 TLS 加密转发全文至已配对电脑，由电脑端规则引擎与 AI 负责提取验证码，不经过云端且不保持永久长连接",
                style = MaterialTheme.typography.bodySmall,
            )
            if (!hasSmsPermission) {
                Button(onClick = onRequestPermission) {
                    Text("授予短信权限")
                }
            }
        }
    }
}

@Composable
private fun QueueStatusCard(
    pendingCount: Int,
    onRetryNow: () -> Unit,
    onPurgeExpired: () -> Unit,
) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(14.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text("待发送队列", style = MaterialTheme.typography.labelLarge)
                Text(
                    text = if (pendingCount > 0) "$pendingCount 条待推送（过期自动清理）" else "当前无待发送消息",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(onClick = onPurgeExpired) {
                    Text("清理过期")
                }
                if (pendingCount > 0) {
                    FilledTonalButton(onClick = onRetryNow) {
                        Text("立即重试")
                    }
                }
            }
        }
    }
}

@Composable
private fun PairedDesktopCard(
    desktop: PairedDesktopEntity,
    onToggleEnabled: (Boolean) -> Unit,
    onTestConnection: () -> Unit,
    onDebugSend: () -> Unit,
    onUnpair: () -> Unit,
) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(desktop.nodeName, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                    Text(
                        text = "${desktop.host}:${desktop.port} · ${statusLabel(desktop.lastStatus)}",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Switch(
                    checked = desktop.enabled,
                    onCheckedChange = onToggleEnabled,
                )
            }

            if (desktop.lastConnectedAt != null) {
                Text(
                    text = "最近连接: ${formatTimestamp(desktop.lastConnectedAt)}",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            if (!desktop.lastError.isNullOrBlank()) {
                Text(
                    text = desktop.lastError,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                )
            }

            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalButton(onClick = onDebugSend) {
                    Text("模拟发送")
                }
                OutlinedButton(onClick = onTestConnection) {
                    Text("测试连接")
                }
                TextButton(onClick = onUnpair) {
                    Text("移除配对")
                }
            }
        }
    }
}

@Composable
private fun DeliveryRecordRow(
    delivery: PendingOtpDeliveryEntity,
    desktops: List<PairedDesktopEntity>,
) {
    val desktopName = desktops.firstOrNull { it.id == delivery.desktopId }?.nodeName ?: "已移除电脑"
    val statusText = when (delivery.status) {
        PendingOtpDeliveryEntity.STATUS_DELIVERED -> "已送达"
        PendingOtpDeliveryEntity.STATUS_FAILED -> "发送失败"
        else -> "等待重试 (${delivery.attemptCount}/${delivery.maxAttempts})"
    }

    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLowest),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = "${delivery.sender} → $desktopName",
                    style = MaterialTheme.typography.bodyMedium,
                )
                Text(
                    text = "${formatTimestamp(delivery.receivedAtEpochSec)} · $statusText",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@Composable
private fun PairDesktopDialog(
    container: AppContainer,
    defaultDeviceName: String,
    onDismiss: () -> Unit,
    onPaired: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var pairingUriInput by remember { mutableStateOf("") }
    var host by remember { mutableStateOf("") }
    var portText by remember { mutableStateOf(LanProtocol.DEFAULT_LAN_PORT.toString()) }
    var pairingCode by remember { mutableStateOf("") }
    var deviceName by remember { mutableStateOf(defaultDeviceName) }
    var expectedFingerprint by remember { mutableStateOf<String?>(null) }
    var discovered by remember { mutableStateOf<List<DiscoveredDesktop>>(emptyList()) }
    var scanning by remember { mutableStateOf(false) }
    var submitting by remember { mutableStateOf(false) }
    var statusMessage by remember { mutableStateOf<String?>(null) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("配对办公电脑") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("局域网发现 (mDNS / UDP)", style = MaterialTheme.typography.labelLarge)
                    TextButton(
                        enabled = !scanning,
                        onClick = {
                            scanning = true
                            statusMessage = "正在扫描局域网..."
                            scope.launch {
                                val list = container.discoveryManager.discover()
                                discovered = list
                                scanning = false
                                statusMessage = if (list.isEmpty()) {
                                    "未自动发现电脑，可手动输入 IP 或粘贴配对链接"
                                } else {
                                    "发现 ${list.size} 台电脑，点击即可填入"
                                }
                            }
                        },
                    ) {
                        Text(if (scanning) "扫描中..." else "扫描局域网")
                    }
                }

                discovered.forEach { node ->
                    OutlinedButton(
                        modifier = Modifier.fillMaxWidth(),
                        onClick = {
                            host = node.host
                            portText = node.port.toString()
                            expectedFingerprint = node.certFingerprint.ifBlank { null }
                            statusMessage = "已选择 ${node.nodeName} (${node.host}:${node.port})"
                        },
                    ) {
                        Text("${node.nodeName} · ${node.host}:${node.port}")
                    }
                }

                OutlinedTextField(
                    value = pairingUriInput,
                    onValueChange = { raw ->
                        pairingUriInput = raw
                        val parsed = LanProtocol.parsePairingUri(raw)
                        if (parsed != null) {
                            host = parsed.host
                            portText = parsed.port.toString()
                            pairingCode = parsed.pairingCode
                            expectedFingerprint = parsed.certFingerprint
                            statusMessage = "已解析 ${parsed.nodeName} 的配对信息"
                        }
                    },
                    label = { Text("粘贴配对链接（可选）") },
                    placeholder = { Text("vericode://pair?...") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = host,
                        onValueChange = { host = it.trim() },
                        label = { Text("电脑 IP") },
                        singleLine = true,
                        modifier = Modifier.weight(2f),
                    )
                    OutlinedTextField(
                        value = portText,
                        onValueChange = { portText = it.filter(Char::isDigit).take(5) },
                        label = { Text("端口") },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                }

                OutlinedTextField(
                    value = pairingCode,
                    onValueChange = { pairingCode = it.filter(Char::isDigit).take(6) },
                    label = { Text("6 位一次性配对码") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                OutlinedTextField(
                    value = deviceName,
                    onValueChange = { deviceName = it.take(40) },
                    label = { Text("本机名称") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                if (!statusMessage.isNullOrBlank()) {
                    Text(
                        text = statusMessage!!,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
            }
        },
        confirmButton = {
            Button(
                enabled = !submitting && host.isNotBlank() && pairingCode.length == 6,
                onClick = {
                    val port = portText.toIntOrNull() ?: LanProtocol.DEFAULT_LAN_PORT
                    submitting = true
                    statusMessage = "正在建立加密连接并验证配对码..."
                    scope.launch {
                        val res = container.wsClient.pair(
                            host = host,
                            port = port,
                            pairingCode = pairingCode,
                            deviceName = deviceName,
                            expectedFingerprint = expectedFingerprint,
                        )
                        submitting = false
                        res.fold(
                            onSuccess = { exchange ->
                                when (val resp = exchange.response) {
                                    is LanResponse.PairResponse -> {
                                        if (resp.accepted && resp.deviceId.isNotBlank() && resp.deviceToken.isNotBlank()) {
                                            val desktopLocalId = UUID.randomUUID().toString()
                                            val pinnedFp = resp.certFingerprint.ifBlank {
                                                exchange.observedFingerprint.orEmpty()
                                            }
                                            container.tokenStore.saveToken(desktopLocalId, resp.deviceToken)
                                            val nowSec = System.currentTimeMillis() / 1000L
                                            container.database.pairedDesktopDao().upsert(
                                                PairedDesktopEntity(
                                                    id = desktopLocalId,
                                                    nodeName = resp.nodeName,
                                                    host = host,
                                                    port = port,
                                                    certFingerprint = pinnedFp,
                                                    deviceId = resp.deviceId,
                                                    enabled = true,
                                                    lastConnectedAt = nowSec,
                                                    lastStatus = PairedDesktopEntity.STATUS_REACHABLE,
                                                    lastError = null,
                                                    createdAt = nowSec,
                                                ),
                                            )
                                            onPaired(resp.nodeName)
                                        } else {
                                            statusMessage = "桌面端拒绝了配对请求"
                                        }
                                    }
                                    is LanResponse.Error -> statusMessage = "配对失败: ${resp.message}"
                                    else -> statusMessage = "桌面端返回未知响应"
                                }
                            },
                            onFailure = { ex ->
                                statusMessage = "连接失败: ${ex.message ?: "请检查局域网和端口"}"
                            },
                        )
                    }
                },
            ) {
                Text(if (submitting) "配对中..." else "确认配对")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("取消")
            }
        },
    )
}

@Composable
private fun DebugSendSmsDialog(
    container: AppContainer,
    targetDesktop: PairedDesktopEntity?,
    allDesktops: List<PairedDesktopEntity>,
    onDismiss: () -> Unit,
    onFinished: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var sender by remember { mutableStateOf("10690001") }
    var smsBody by remember {
        mutableStateOf(buildSampleDebugSms(generateRandomSixDigits()))
    }
    var sending by remember { mutableStateOf(false) }
    var resultText by remember { mutableStateOf<String?>(null) }

    val enabledTargets = remember(targetDesktop, allDesktops) {
        if (targetDesktop != null) {
            listOf(targetDesktop)
        } else {
            allDesktops.filter { it.enabled }
        }
    }

    val targetLabel = if (targetDesktop != null) {
        "${targetDesktop.nodeName} (${targetDesktop.host}:${targetDesktop.port})"
    } else {
        "全部已启用电脑 (${enabledTargets.size} 台)"
    }

    AlertDialog(
        onDismissRequest = { if (!sending) onDismiss() },
        title = { Text("模拟调试发送短信") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = "发送目标：$targetLabel",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )

                OutlinedTextField(
                    value = sender,
                    onValueChange = { sender = it.take(40) },
                    label = { Text("模拟发件方") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                OutlinedTextField(
                    value = smsBody,
                    onValueChange = { smsBody = it.take(LanProtocol.MAX_SMS_BODY_CHARS) },
                    label = { Text("模拟短信全文（由电脑端提取验证码）") },
                    minLines = 3,
                    maxLines = 5,
                    modifier = Modifier.fillMaxWidth(),
                )

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    TextButton(
                        enabled = !sending,
                        onClick = {
                            smsBody = buildSampleDebugSms(generateRandomSixDigits())
                            resultText = null
                        },
                    ) {
                        Text("随机验证码")
                    }

                    TextButton(
                        enabled = !sending && smsBody.isNotBlank() && allDesktops.any { it.enabled },
                        onClick = {
                            sending = true
                            resultText = "正在写入待发队列并触发后台推送..."
                            scope.launch {
                                val count = container.deliveryCoordinator.enqueueSmsForAllEnabledDesktops(
                                    sender = sender,
                                    smsBody = smsBody,
                                )
                                sending = false
                                val summary = if (count > 0) {
                                    "已加入后台队列（$count 台电脑）"
                                } else {
                                    "当前没有已启用的配对电脑"
                                }
                                resultText = summary
                                onFinished(summary)
                            }
                        },
                    ) {
                        Text("走队列推送")
                    }
                }

                if (!resultText.isNullOrBlank()) {
                    Text(
                        text = resultText!!,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
            }
        },
        confirmButton = {
            Button(
                enabled = !sending && smsBody.isNotBlank() && enabledTargets.isNotEmpty(),
                onClick = {
                    sending = true
                    resultText = "正在通过 TLS 加密转发短信全文..."
                    scope.launch {
                        val nowSec = System.currentTimeMillis() / 1000L
                        val expiresAtSec = nowSec + PendingOtpDeliveryEntity.DEFAULT_QUEUE_TTL_MINUTES * 60L
                        val outcomes = mutableListOf<String>()

                        for (desktop in enabledTargets) {
                            val rawToken = container.tokenStore.getToken(desktop.id)
                            if (rawToken.isNullOrBlank()) {
                                outcomes.add("${desktop.nodeName}: 缺少本地凭证，请重新配对")
                                continue
                            }

                            val messageId = "debug-sms-${UUID.randomUUID()}"
                            val res = container.wsClient.sendSms(
                                host = desktop.host,
                                port = desktop.port,
                                expectedFingerprint = desktop.certFingerprint,
                                messageId = messageId,
                                deviceId = desktop.deviceId,
                                rawToken = rawToken,
                                sender = sender.ifBlank { "10690001" },
                                smsBody = smsBody,
                                expiresAtEpochSec = expiresAtSec,
                            )

                            res.fold(
                                onSuccess = { exchange ->
                                    when (val resp = exchange.response) {
                                        is LanResponse.Ack -> {
                                            container.database.pairedDesktopDao().updateStatus(
                                                id = desktop.id,
                                                connectedAt = System.currentTimeMillis() / 1000L,
                                                status = PairedDesktopEntity.STATUS_DELIVERED,
                                                error = null,
                                            )
                                            val detail = when (resp.matched) {
                                                true -> "电脑已提取验证码"
                                                false -> "电脑已接收，未匹配验证码"
                                                null -> "电脑已确认接收"
                                            }
                                            outcomes.add("${desktop.nodeName}: $detail")
                                        }
                                        is LanResponse.Error -> {
                                            val desktopStatus = when (resp.code) {
                                                "UNAUTHORIZED" -> PairedDesktopEntity.STATUS_UNAUTHORIZED
                                                "DEVICE_DISABLED" -> PairedDesktopEntity.STATUS_DISABLED_BY_DESKTOP
                                                else -> PairedDesktopEntity.STATUS_OFFLINE
                                            }
                                            container.database.pairedDesktopDao().updateStatus(
                                                id = desktop.id,
                                                connectedAt = null,
                                                status = desktopStatus,
                                                error = resp.message,
                                            )
                                            outcomes.add("${desktop.nodeName}: 失败 (${resp.code})")
                                        }
                                        else -> outcomes.add("${desktop.nodeName}: 返回未知响应")
                                    }
                                },
                                onFailure = { ex ->
                                    val reason = ex.message?.take(80) ?: "连接失败"
                                    container.database.pairedDesktopDao().updateStatus(
                                        id = desktop.id,
                                        connectedAt = null,
                                        status = PairedDesktopEntity.STATUS_OFFLINE,
                                        error = reason,
                                    )
                                    outcomes.add("${desktop.nodeName}: $reason")
                                },
                            )
                        }

                        sending = false
                        val summary = outcomes.joinToString("；")
                        resultText = summary
                        onFinished(summary)
                    }
                },
            ) {
                Text(if (sending) "发送中..." else "立即发送")
            }
        },
        dismissButton = {
            TextButton(enabled = !sending, onClick = onDismiss) {
                Text("关闭")
            }
        },
    )
}

private fun generateRandomSixDigits(): String =
    String.format(Locale.US, "%06d", Random.nextInt(100_000, 1_000_000))

private fun buildSampleDebugSms(code: String): String =
    "【验码调试】您的登录验证码为：$code，5分钟内有效，请勿泄露给他人。"

private fun statusLabel(status: String): String = when (status) {
    PairedDesktopEntity.STATUS_DELIVERED -> "已送达"
    PairedDesktopEntity.STATUS_REACHABLE -> "在线可达"
    PairedDesktopEntity.STATUS_OFFLINE -> "离线或不可达"
    PairedDesktopEntity.STATUS_UNAUTHORIZED -> "凭证失效"
    PairedDesktopEntity.STATUS_DISABLED_BY_DESKTOP -> "桌面端已停用"
    else -> "待命"
}

private fun formatTimestamp(epochSec: Long): String {
    val formatter = SimpleDateFormat("HH:mm:ss", Locale.getDefault())
    return formatter.format(Date(epochSec * 1000L))
}
