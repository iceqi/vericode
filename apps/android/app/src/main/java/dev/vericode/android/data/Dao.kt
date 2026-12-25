package dev.vericode.android.data

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.Query
import kotlinx.coroutines.flow.Flow

@Dao
interface PairedDesktopDao {
    @Query("SELECT * FROM paired_desktops ORDER BY created_at DESC")
    fun observeAll(): Flow<List<PairedDesktopEntity>>

    @Query("SELECT * FROM paired_desktops ORDER BY created_at DESC")
    suspend fun listAll(): List<PairedDesktopEntity>

    @Query("SELECT * FROM paired_desktops WHERE enabled = 1")
    suspend fun listEnabled(): List<PairedDesktopEntity>

    @Query("SELECT * FROM paired_desktops WHERE id = :id LIMIT 1")
    suspend fun findById(id: String): PairedDesktopEntity?

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun upsert(desktop: PairedDesktopEntity)

    @Query("UPDATE paired_desktops SET enabled = :enabled WHERE id = :id")
    suspend fun setEnabled(id: String, enabled: Boolean)

    @Query("UPDATE paired_desktops SET host = :host, port = :port WHERE id = :id")
    suspend fun updateEndpoint(id: String, host: String, port: Int)

    @Query(
        "UPDATE paired_desktops " +
            "SET last_connected_at = COALESCE(:connectedAt, last_connected_at), " +
            "last_status = :status, last_error = :error " +
            "WHERE id = :id",
    )
    suspend fun updateStatus(id: String, connectedAt: Long?, status: String, error: String?)

    @Query("DELETE FROM paired_desktops WHERE id = :id")
    suspend fun deleteById(id: String)
}

@Dao
interface PendingOtpDeliveryDao {
    @Query("SELECT COUNT(*) FROM pending_otp_deliveries WHERE status = 'pending'")
    fun observePendingCount(): Flow<Int>

    @Query("SELECT * FROM pending_otp_deliveries ORDER BY received_at DESC LIMIT 20")
    fun observeRecent(): Flow<List<PendingOtpDeliveryEntity>>

    @Query(
        "SELECT * FROM pending_otp_deliveries " +
            "WHERE status = 'pending' AND expires_at > :nowEpochSec " +
            "ORDER BY received_at ASC",
    )
    suspend fun listActivePending(nowEpochSec: Long): List<PendingOtpDeliveryEntity>

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insertAll(items: List<PendingOtpDeliveryEntity>)

    @Query("UPDATE pending_otp_deliveries SET status = 'delivered', last_error = NULL WHERE id = :id")
    suspend fun markDelivered(id: String)

    @Query(
        "UPDATE pending_otp_deliveries " +
            "SET attempt_count = :attemptCount, status = :status, last_error = :error " +
            "WHERE id = :id",
    )
    suspend fun updateAttempt(id: String, attemptCount: Int, status: String, error: String?)

    @Query("DELETE FROM pending_otp_deliveries WHERE expires_at <= :nowEpochSec")
    suspend fun deleteExpired(nowEpochSec: Long): Int

    @Query("DELETE FROM pending_otp_deliveries WHERE status IN ('delivered', 'failed') AND received_at <= :cutoffEpochSec")
    suspend fun deleteOldCompleted(cutoffEpochSec: Long): Int

    @Query("DELETE FROM pending_otp_deliveries WHERE id = :id")
    suspend fun deleteById(id: String)
}
