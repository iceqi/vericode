package dev.vericode.android.network

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.net.wifi.WifiManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.SocketTimeoutException
import java.nio.charset.StandardCharsets
import java.util.concurrent.ConcurrentHashMap

/**
 * Discovers desktop Vericode nodes on the local Wi-Fi network via:
 * 1. Android NsdManager (mDNS `_vericode._tcp.`)
 * 2. Fallback UDP broadcast probe (`VERICODE_DISCOVER_V1` on port 18766)
 */
class LanDiscoveryManager(private val context: Context) {

    suspend fun discover(durationMs: Long = 2_500L): List<DiscoveredDesktop> = coroutineScope {
        val results = ConcurrentHashMap<String, DiscoveredDesktop>()
        val mdnsJob = async(Dispatchers.IO) { scanMdns(durationMs, results) }
        val udpJob = async(Dispatchers.IO) { scanUdpBroadcast(durationMs, results) }
        awaitAll(mdnsJob, udpJob)
        results.values.sortedBy { it.nodeName.lowercase() }
    }

    private suspend fun scanMdns(
        durationMs: Long,
        results: ConcurrentHashMap<String, DiscoveredDesktop>,
    ) = withContext(Dispatchers.IO) {
        val nsdManager = context.getSystemService(Context.NSD_SERVICE) as? NsdManager ?: return@withContext
        val wifiManager = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
        val multicastLock = wifiManager?.createMulticastLock("vericode-mdns")?.apply {
            setReferenceCounted(false)
            runCatching { acquire() }
        }

        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(regType: String?) = Unit
            override fun onDiscoveryStopped(serviceType: String?) = Unit
            override fun onStartDiscoveryFailed(serviceType: String?, errorCode: Int) = Unit
            override fun onStopDiscoveryFailed(serviceType: String?, errorCode: Int) = Unit
            override fun onServiceLost(serviceInfo: NsdServiceInfo?) = Unit

            override fun onServiceFound(serviceInfo: NsdServiceInfo) {
                @Suppress("DEPRECATION")
                nsdManager.resolveService(
                    serviceInfo,
                    object : NsdManager.ResolveListener {
                        override fun onResolveFailed(info: NsdServiceInfo?, errorCode: Int) = Unit

                        override fun onServiceResolved(info: NsdServiceInfo) {
                            @Suppress("DEPRECATION")
                            val hostAddr = info.host?.takeIf { it is Inet4Address }?.hostAddress
                                ?: info.host?.hostAddress
                                ?: return
                            val port = info.port
                            val attrs = info.attributes
                            val nodeName = attrs["node"]?.toString(StandardCharsets.UTF_8)
                                ?: info.serviceName
                                ?: hostAddr
                            val fp = attrs["fp"]?.toString(StandardCharsets.UTF_8)?.lowercase().orEmpty()
                            val key = fp.ifBlank { "$hostAddr:$port" }
                            results[key] = DiscoveredDesktop(
                                nodeName = nodeName,
                                host = hostAddr,
                                port = port,
                                certFingerprint = fp,
                                source = "mdns",
                            )
                        }
                    },
                )
            }
        }

        try {
            nsdManager.discoverServices(LanProtocol.MDNS_SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
            delay(durationMs)
        } catch (_: Exception) {
            // mDNS may be unavailable on some office networks; UDP fallback still runs in parallel
        } finally {
            runCatching { nsdManager.stopServiceDiscovery(listener) }
            runCatching {
                if (multicastLock?.isHeld == true) {
                    multicastLock.release()
                }
            }
        }
    }

    private fun scanUdpBroadcast(
        durationMs: Long,
        results: ConcurrentHashMap<String, DiscoveredDesktop>,
    ) {
        val probeBytes = LanProtocol.UDP_PROBE_PAYLOAD.toByteArray(StandardCharsets.UTF_8)
        val deadline = System.currentTimeMillis() + durationMs

        runCatching {
            DatagramSocket().use { socket ->
                socket.broadcast = true
                socket.soTimeout = 400
                val broadcastAddr = InetAddress.getByName("255.255.255.255")
                val packet = DatagramPacket(
                    probeBytes,
                    probeBytes.size,
                    broadcastAddr,
                    LanProtocol.UDP_DISCOVERY_PORT,
                )
                socket.send(packet)

                val buffer = ByteArray(1024)
                while (System.currentTimeMillis() < deadline) {
                    val reply = DatagramPacket(buffer, buffer.size)
                    try {
                        socket.receive(reply)
                        val raw = String(reply.data, 0, reply.length, StandardCharsets.UTF_8)
                        val senderIp = reply.address?.hostAddress.orEmpty()
                        val beacon = LanProtocol.parseUdpBeacon(raw, senderIp) ?: continue
                        val key = beacon.certFingerprint.ifBlank { "${beacon.host}:${beacon.port}" }
                        results.putIfAbsent(key, beacon)
                    } catch (_: SocketTimeoutException) {
                        // Continue waiting until scan window completes
                    }
                }
            }
        }
    }
}
