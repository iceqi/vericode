package dev.vericode.android.worker

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import dev.vericode.android.VericodeApp
import dev.vericode.android.data.PairedDesktopEntity
import dev.vericode.android.data.PendingOtpDeliveryEntity
import dev.vericode.android.network.DiscoveredDesktop
import dev.vericode.android.network.LanProtocol
import dev.vericode.android.network.LanResponse

/**
 * Background WorkManager worker that forwards short-lived incoming SMS messages
 * over LAN TLS+WebSocket so each paired desktop extracts verification codes locally.
 * - Immediately purges expired queue entries before and after dispatch.
 * - Processes each paired desktop independently so one unreachable PC does not block others.
 * - Attempts automatic LAN re-discovery by pinned certificate fingerprint when a desktop's IP changes.
 * - Stops retrying on permanent auth/policy errors or once [PendingOtpDeliveryEntity.maxAttempts] is reached.
 */
class OtpDeliveryWorker(
    appContext: Context,
    params: WorkerParameters,
) : CoroutineWorker(appContext, params) {

    override suspend fun doWork(): Result {
        val container = (applicationContext as VericodeApp).container
        val desktopDao = container.database.pairedDesktopDao()
        val pendingDao = container.database.pendingOtpDeliveryDao()
        val tokenStore = container.tokenStore
        val wsClient = container.wsClient
        val discoveryManager = container.discoveryManager

        val nowSec = System.currentTimeMillis() / 1000L
        container.deliveryCoordinator.purgeExpired(nowSec)

        val pendingItems = pendingDao.listActivePending(nowSec)
        if (pendingItems.isEmpty()) {
            return Result.success()
        }

        var discoveredCache: List<DiscoveredDesktop>? = null
        var needsRetry = false

        for (item in pendingItems) {
            val currentSec = System.currentTimeMillis() / 1000L
            if (item.expiresAtEpochSec <= currentSec) {
                pendingDao.deleteById(item.id)
                continue
            }

            val desktop = desktopDao.findById(item.desktopId)
            if (desktop == null || !desktop.enabled) {
                pendingDao.deleteById(item.id)
                continue
            }

            val rawToken = tokenStore.getToken(desktop.id)
            if (rawToken.isNullOrBlank()) {
                pendingDao.updateAttempt(
                    id = item.id,
                    attemptCount = item.attemptCount + 1,
                    status = PendingOtpDeliveryEntity.STATUS_FAILED,
                    error = "Missing local device token; please re-pair",
                )
                desktopDao.updateStatus(
                    id = desktop.id,
                    connectedAt = null,
                    status = PairedDesktopEntity.STATUS_UNAUTHORIZED,
                    error = "本地凭证缺失，请重新配对",
                )
                continue
            }

            var targetHost = desktop.host
            var targetPort = desktop.port

            var result = wsClient.sendSms(
                host = targetHost,
                port = targetPort,
                expectedFingerprint = desktop.certFingerprint,
                messageId = item.messageId,
                deviceId = desktop.deviceId,
                rawToken = rawToken,
                sender = item.sender,
                smsBody = item.smsBody,
                expiresAtEpochSec = item.expiresAtEpochSec,
            )

            // If direct LAN connect failed, try re-discovering the node by pinned cert fingerprint (DHCP IP change)
            if (result.isFailure && desktop.certFingerprint.isNotBlank()) {
                if (discoveredCache == null) {
                    discoveredCache = discoveryManager.discover(durationMs = 1_800L)
                }
                val relocated = discoveredCache.firstOrNull {
                    it.certFingerprint.equals(desktop.certFingerprint, ignoreCase = true) &&
                        (it.host != targetHost || it.port != targetPort)
                }
                if (relocated != null) {
                    targetHost = relocated.host
                    targetPort = relocated.port
                    desktopDao.updateEndpoint(desktop.id, targetHost, targetPort)
                    result = wsClient.sendSms(
                        host = targetHost,
                        port = targetPort,
                        expectedFingerprint = desktop.certFingerprint,
                        messageId = item.messageId,
                        deviceId = desktop.deviceId,
                        rawToken = rawToken,
                        sender = item.sender,
                        smsBody = item.smsBody,
                        expiresAtEpochSec = item.expiresAtEpochSec,
                    )
                }
            }

            val nextAttempt = item.attemptCount + 1
            result.fold(
                onSuccess = { exchange ->
                    when (val resp = exchange.response) {
                        is LanResponse.Ack -> {
                            pendingDao.markDelivered(item.id)
                            desktopDao.updateStatus(
                                id = desktop.id,
                                connectedAt = System.currentTimeMillis() / 1000L,
                                status = PairedDesktopEntity.STATUS_DELIVERED,
                                error = null,
                            )
                        }
                        is LanResponse.Error -> {
                            val isPermanent = LanProtocol.isPermanentErrorCode(resp.code) ||
                                nextAttempt >= item.maxAttempts
                            val newStatus = if (isPermanent) {
                                PendingOtpDeliveryEntity.STATUS_FAILED
                            } else {
                                needsRetry = true
                                PendingOtpDeliveryEntity.STATUS_PENDING
                            }
                            pendingDao.updateAttempt(
                                id = item.id,
                                attemptCount = nextAttempt,
                                status = newStatus,
                                error = "${resp.code}: ${resp.message}",
                            )
                            val desktopStatus = when (resp.code) {
                                "UNAUTHORIZED" -> PairedDesktopEntity.STATUS_UNAUTHORIZED
                                "DEVICE_DISABLED" -> PairedDesktopEntity.STATUS_DISABLED_BY_DESKTOP
                                else -> PairedDesktopEntity.STATUS_OFFLINE
                            }
                            desktopDao.updateStatus(
                                id = desktop.id,
                                connectedAt = null,
                                status = desktopStatus,
                                error = resp.message,
                            )
                        }
                        else -> {
                            handleTransientFailure(item, desktop, nextAttempt, "Unexpected desktop reply", pendingDao, desktopDao)
                            if (nextAttempt < item.maxAttempts) needsRetry = true
                        }
                    }
                },
                onFailure = { ex ->
                    val reason = ex.message?.take(160) ?: "Desktop unreachable on LAN"
                    handleTransientFailure(item, desktop, nextAttempt, reason, pendingDao, desktopDao)
                    if (nextAttempt < item.maxAttempts) needsRetry = true
                },
            )
        }

        container.deliveryCoordinator.purgeExpired()
        return if (needsRetry) Result.retry() else Result.success()
    }

    private suspend fun handleTransientFailure(
        item: PendingOtpDeliveryEntity,
        desktop: PairedDesktopEntity,
        nextAttempt: Int,
        reason: String,
        pendingDao: dev.vericode.android.data.PendingOtpDeliveryDao,
        desktopDao: dev.vericode.android.data.PairedDesktopDao,
    ) {
        val exhausted = nextAttempt >= item.maxAttempts
        pendingDao.updateAttempt(
            id = item.id,
            attemptCount = nextAttempt,
            status = if (exhausted) PendingOtpDeliveryEntity.STATUS_FAILED else PendingOtpDeliveryEntity.STATUS_PENDING,
            error = reason,
        )
        desktopDao.updateStatus(
            id = desktop.id,
            connectedAt = null,
            status = PairedDesktopEntity.STATUS_OFFLINE,
            error = reason,
        )
    }
}
