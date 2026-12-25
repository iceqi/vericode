package dev.vericode.android.data

import android.content.Context
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase

@Database(
    entities = [
        PairedDesktopEntity::class,
        PendingOtpDeliveryEntity::class,
    ],
    version = 1,
    exportSchema = false,
)
abstract class VericodeDatabase : RoomDatabase() {
    abstract fun pairedDesktopDao(): PairedDesktopDao
    abstract fun pendingOtpDeliveryDao(): PendingOtpDeliveryDao

    companion object {
        private const val DB_NAME = "vericode_android.db"

        fun create(context: Context): VericodeDatabase =
            Room.databaseBuilder(
                context.applicationContext,
                VericodeDatabase::class.java,
                DB_NAME,
            ).build()
    }
}
