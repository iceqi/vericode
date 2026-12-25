package dev.vericode.android.worker

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import dev.vericode.android.data.PairedDesktopDao
import dev.vericode.android.data.PendingOtpDeliveryDao
import dev.vericode.android.data.PendingOtpDeliveryEntity
import dev.vericode.android.network.LanProtocol
import java.util.UUID
import java.util.concurrent.TimeUnit

/**
 * Coordinates short-lived full-SMS forwarding queue and schedules on-demand WorkManager delivery.
 * Each enabled paired desktop receives an independent queue entry so one offline PC
 * never delays or blocks delivery to other desktops.
 */
class PendingDeliveryCoordinator(
    private val context: Context,
    private val desktopDao: PairedDesktopDao,
    private val pendingDao: PendingOtpDeliveryDao,
) {
    suspend fun enqueueSmsForAllEnabledDesktops(sender: String, smsBody: String): Int {
        val cleanedBody = smsBody.trim().take(LanProtocol.MAX_SMS_BODY_CHARS)
        if (cleanedBody.isEmpty()) {
            return 0
        }

        val nowSec = System.currentTimeMillis() / 1000L
        purgeExpired(nowSec)

        val targets = desktopDao.listEnabled()
        if (targets.isEmpty()) {
            return 0
        }

        val cleanedSender = sender.trim().ifBlank { "SMS" }
        val expiresAtSec = nowSec + PendingOtpDeliveryEntity.DEFAULT_QUEUE_TTL_MINUTES * 60L
        val entries = targets.map { desktop ->
            val msgId = "sms-${UUID.randomUUID()}"
            PendingOtpDeliveryEntity(
                id = UUID.randomUUID().toString(),
                messageId = msgId,
                desktopId = desktop.id,
                sender = cleanedSender,
                smsBody = cleanedBody,
                receivedAtEpochSec = nowSec,
                expiresAtEpochSec = expiresAtSec,
                attemptCount = 0,
                maxAttempts = PendingOtpDeliveryEntity.DEFAULT_MAX_ATTEMPTS,
                status = PendingOtpDeliveryEntity.STATUS_PENDING,
                lastError = null,
            )
        }

        pendingDao.insertAll(entries)
        scheduleImmediateDelivery()
        return entries.size
    }

    suspend fun purgeExpired(nowSec: Long = System.currentTimeMillis() / 1000L): Int {
        val expiredCount = pendingDao.deleteExpired(nowSec)
        // Clean up delivered/failed audit items older than 30 minutes to keep local storage minimal
        pendingDao.deleteOldCompleted(nowSec - 1_800L)
        return expiredCount
    }

    fun scheduleImmediateDelivery() {
        val constraints = Constraints.Builder()
            .setRequiredNetworkType(NetworkType.CONNECTED)
            .build()

        val request = OneTimeWorkRequestBuilder<OtpDeliveryWorker>()
            .setConstraints(constraints)
            .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 15L, TimeUnit.SECONDS)
            .build()

        WorkManager.getInstance(context.applicationContext).enqueueUniqueWork(
            WORK_NAME,
            ExistingWorkPolicy.REPLACE,
            request,
        )
    }

    companion object {
        const val WORK_NAME = "vericode_otp_delivery"
    }
}
