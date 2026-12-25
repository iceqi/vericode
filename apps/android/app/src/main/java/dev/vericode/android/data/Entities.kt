package dev.vericode.android.data

import androidx.room.ColumnInfo
import androidx.room.Entity
import androidx.room.ForeignKey
import androidx.room.Index
import androidx.room.PrimaryKey

/**
 * Paired desktop node metadata.
 * Raw device tokens are NEVER stored in Room/SQLite; they live in Android Keystore via [DeviceTokenStore].
 */
@Entity(
    tableName = "paired_desktops",
    indices = [
        Index(value = ["device_id"], unique = true),
    ],
)
data class PairedDesktopEntity(
    @PrimaryKey
    val id: String,
    @ColumnInfo(name = "node_name")
    val nodeName: String,
    val host: String,
    val port: Int,
    @ColumnInfo(name = "cert_fingerprint")
    val certFingerprint: String,
    @ColumnInfo(name = "device_id")
    val deviceId: String,
    val enabled: Boolean = true,
    @ColumnInfo(name = "last_connected_at")
    val lastConnectedAt: Long? = null,
    @ColumnInfo(name = "last_status")
    val lastStatus: String = STATUS_IDLE,
    @ColumnInfo(name = "last_error")
    val lastError: String? = null,
    @ColumnInfo(name = "created_at")
    val createdAt: Long,
) {
    companion object {
        const val STATUS_IDLE = "idle"
        const val STATUS_DELIVERED = "delivered"
        const val STATUS_REACHABLE = "reachable"
        const val STATUS_OFFLINE = "offline"
        const val STATUS_UNAUTHORIZED = "unauthorized"
        const val STATUS_DISABLED_BY_DESKTOP = "disabled_by_desktop"
    }
}

/**
 * Short-lived pending SMS forwarding entry targeting a single paired desktop.
 * Android forwards the full SMS text over encrypted LAN TLS+WebSocket so the desktop
 * client runs local rules and optional AI learning to extract verification codes.
 * Each paired desktop gets an independent row so one offline PC never blocks others,
 * and rows expire and auto-delete after [DEFAULT_QUEUE_TTL_MINUTES].
 */
@Entity(
    tableName = "pending_otp_deliveries",
    foreignKeys = [
        ForeignKey(
            entity = PairedDesktopEntity::class,
            parentColumns = ["id"],
            childColumns = ["desktop_id"],
            onDelete = ForeignKey.CASCADE,
        ),
    ],
    indices = [
        Index(value = ["desktop_id"]),
        Index(value = ["expires_at"]),
        Index(value = ["status"]),
    ],
)
data class PendingOtpDeliveryEntity(
    @PrimaryKey
    val id: String,
    @ColumnInfo(name = "message_id")
    val messageId: String,
    @ColumnInfo(name = "desktop_id")
    val desktopId: String,
    val sender: String,
    @ColumnInfo(name = "sms_body")
    val smsBody: String,
    @ColumnInfo(name = "received_at")
    val receivedAtEpochSec: Long,
    @ColumnInfo(name = "expires_at")
    val expiresAtEpochSec: Long,
    @ColumnInfo(name = "attempt_count")
    val attemptCount: Int = 0,
    @ColumnInfo(name = "max_attempts")
    val maxAttempts: Int = DEFAULT_MAX_ATTEMPTS,
    val status: String = STATUS_PENDING,
    @ColumnInfo(name = "last_error")
    val lastError: String? = null,
) {
    companion object {
        const val DEFAULT_MAX_ATTEMPTS = 5
        const val DEFAULT_QUEUE_TTL_MINUTES = 10
        const val STATUS_PENDING = "pending"
        const val STATUS_DELIVERED = "delivered"
        const val STATUS_FAILED = "failed"
    }
}
