package dev.vericode.android

import android.app.Application
import dev.vericode.android.data.DeviceTokenStore
import dev.vericode.android.data.VericodeDatabase
import dev.vericode.android.network.LanDiscoveryManager
import dev.vericode.android.network.LanWebSocketClient
import dev.vericode.android.worker.PendingDeliveryCoordinator
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

class VericodeApp : Application() {
    lateinit var container: AppContainer
        private set

    private val appScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun onCreate() {
        super.onCreate()
        container = AppContainer(this)
        // Purge any expired OTP deliveries on cold start
        appScope.launch {
            container.deliveryCoordinator.purgeExpired()
        }
    }
}

class AppContainer(app: Application) {
    val database: VericodeDatabase = VericodeDatabase.create(app)
    val tokenStore: DeviceTokenStore = DeviceTokenStore(app)
    val wsClient: LanWebSocketClient = LanWebSocketClient()
    val discoveryManager: LanDiscoveryManager = LanDiscoveryManager(app)
    val deliveryCoordinator: PendingDeliveryCoordinator = PendingDeliveryCoordinator(
        context = app,
        desktopDao = database.pairedDesktopDao(),
        pendingDao = database.pendingOtpDeliveryDao(),
    )
}
