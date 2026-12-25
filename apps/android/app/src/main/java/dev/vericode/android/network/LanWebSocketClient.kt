package dev.vericode.android.network

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import java.util.UUID
import java.util.concurrent.TimeUnit

/**
 * On-demand short-lived TLS + WebSocket client.
 * Never maintains a permanent background socket connection: opens on demand,
 * exchanges one versioned envelope + response, and closes immediately.
 */
class LanWebSocketClient {
    data class ExchangeResult(
        val response: LanResponse,
        val observedFingerprint: String?,
    )

    suspend fun ping(
        host: String,
        port: Int,
        expectedFingerprint: String? = null,
    ): Result<ExchangeResult> {
        val messageId = "ping-${UUID.randomUUID()}"
        val frame = LanProtocol.buildPing(messageId)
        return exchangeSingle(host, port, expectedFingerprint, frame)
    }

    suspend fun pair(
        host: String,
        port: Int,
        pairingCode: String,
        deviceName: String,
        expectedFingerprint: String? = null,
    ): Result<ExchangeResult> {
        val messageId = "pair-${UUID.randomUUID()}"
        val frame = LanProtocol.buildPairRequest(
            messageId = messageId,
            pairingCode = pairingCode,
            deviceName = deviceName,
        )
        return exchangeSingle(host, port, expectedFingerprint, frame)
    }

    suspend fun sendSms(
        host: String,
        port: Int,
        expectedFingerprint: String,
        messageId: String,
        deviceId: String,
        rawToken: String,
        sender: String,
        smsBody: String,
        expiresAtEpochSec: Long,
    ): Result<ExchangeResult> {
        val frame = LanProtocol.buildSmsForward(
            messageId = messageId,
            deviceId = deviceId,
            rawToken = rawToken,
            sender = sender,
            smsBody = smsBody,
            expiresAtSec = expiresAtEpochSec,
        )
        return exchangeSingle(host, port, expectedFingerprint, frame)
    }

    private suspend fun exchangeSingle(
        host: String,
        port: Int,
        expectedFingerprint: String?,
        outgoingJson: String,
    ): Result<ExchangeResult> = withContext(Dispatchers.IO) {
        val tlsConfig = PinnedTlsSocketFactory.create(expectedFingerprint)
        val client = OkHttpClient.Builder()
            .sslSocketFactory(tlsConfig.sslSocketFactory, tlsConfig.trustManager)
            .hostnameVerifier(tlsConfig.hostnameVerifier)
            .connectTimeout(CONNECT_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            .readTimeout(IO_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            .writeTimeout(IO_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            .retryOnConnectionFailure(false)
            .build()

        val deferred = CompletableDeferred<Result<ExchangeResult>>()
        val request = Request.Builder()
            .url("wss://$host:$port/")
            .build()

        var activeSocket: WebSocket? = null
        try {
            activeSocket = client.newWebSocket(
                request,
                object : WebSocketListener() {
                    override fun onOpen(webSocket: WebSocket, response: Response) {
                        val sent = webSocket.send(outgoingJson)
                        if (!sent) {
                            deferred.complete(Result.failure(IllegalStateException("Failed to enqueue WebSocket message")))
                            webSocket.close(1000, "send_failed")
                        }
                    }

                    override fun onMessage(webSocket: WebSocket, text: String) {
                        try {
                            val parsed = LanProtocol.parseResponse(text)
                            deferred.complete(
                                Result.success(
                                    ExchangeResult(
                                        response = parsed,
                                        observedFingerprint = tlsConfig.observedFingerprint.get(),
                                    ),
                                ),
                            )
                        } catch (ex: Exception) {
                            deferred.complete(Result.failure(ex))
                        } finally {
                            webSocket.close(1000, "done")
                        }
                    }

                    override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                        deferred.complete(Result.failure(t))
                    }

                    override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                        if (!deferred.isCompleted) {
                            deferred.complete(Result.failure(IllegalStateException("Desktop closed connection before replying")))
                        }
                    }
                },
            )

            withTimeout(TOTAL_EXCHANGE_TIMEOUT_MS) {
                deferred.await()
            }
        } catch (ex: Exception) {
            Result.failure(ex)
        } finally {
            activeSocket?.cancel()
            client.dispatcher.executorService.shutdown()
            client.connectionPool.evictAll()
        }
    }

    companion object {
        private const val CONNECT_TIMEOUT_MS = 5_000L
        private const val IO_TIMEOUT_MS = 8_000L
        private const val TOTAL_EXCHANGE_TIMEOUT_MS = 10_000L
    }
}
