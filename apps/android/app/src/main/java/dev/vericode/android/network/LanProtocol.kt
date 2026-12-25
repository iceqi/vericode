package dev.vericode.android.network

import org.json.JSONObject
import java.net.URLDecoder
import java.nio.charset.StandardCharsets

/**
 * Shared v1 LAN protocol serializer/parser matching `shared/protocol/v1.schema.json`
 * and Rust `crates/core/src/protocol.rs`.
 */
object LanProtocol {
    const val PROTOCOL_VERSION = 1
    const val DEFAULT_LAN_PORT = 18765
    const val UDP_DISCOVERY_PORT = 18766
    const val UDP_PROBE_PAYLOAD = "VERICODE_DISCOVER_V1"
    const val MDNS_SERVICE_TYPE = "_vericode._tcp."
    const val MAX_SMS_BODY_CHARS = 2048

    fun buildPing(
        messageId: String,
        timestampSec: Long = nowEpochSec(),
    ): String =
        JSONObject()
            .put("version", PROTOCOL_VERSION)
            .put("message_id", messageId)
            .put("type", "ping")
            .put("timestamp", timestampSec)
            .put("payload", JSONObject())
            .toString()

    fun buildPairRequest(
        messageId: String,
        pairingCode: String,
        deviceName: String,
        timestampSec: Long = nowEpochSec(),
    ): String {
        val payload = JSONObject()
            .put("pairing_code", pairingCode.trim())
            .put("device_name", deviceName.trim().ifBlank { "Android Phone" })
            .put("platform", "android")

        return JSONObject()
            .put("version", PROTOCOL_VERSION)
            .put("message_id", messageId)
            .put("type", "pair.request")
            .put("timestamp", timestampSec)
            .put("payload", payload)
            .toString()
    }

    /**
     * Builds an `otp.received` envelope carrying the full SMS body for desktop-side extraction
     * (local rule engine + built-in recognizer + optional AI self-learning).
     */
    fun buildSmsForward(
        messageId: String,
        deviceId: String,
        rawToken: String,
        sender: String,
        smsBody: String,
        expiresAtSec: Long,
        timestampSec: Long = nowEpochSec(),
    ): String {
        val payload = JSONObject()
            .put("source", "sms")
            .put("sender", sender.trim().ifBlank { "SMS" })
            .put("sms_body", smsBody.trim().take(MAX_SMS_BODY_CHARS))

        return JSONObject()
            .put("version", PROTOCOL_VERSION)
            .put("message_id", messageId)
            .put("device_id", deviceId)
            .put("token", rawToken)
            .put("type", "otp.received")
            .put("timestamp", timestampSec)
            .put("expires_at", expiresAtSec)
            .put("payload", payload)
            .toString()
    }

    fun parseResponse(rawJson: String): LanResponse {
        val root = JSONObject(rawJson)
        val type = root.optString("type", "")
        val messageId = root.optString("message_id", "")
        val payload = root.optJSONObject("payload") ?: JSONObject()

        return when (type) {
            "pong" -> LanResponse.Pong(
                messageId = messageId,
                nodeName = payload.optString("node_name", "Vericode Desktop"),
                certFingerprint = payload.optString("cert_fingerprint", "").lowercase(),
            )
            "pair.response" -> LanResponse.PairResponse(
                messageId = messageId,
                accepted = payload.optBoolean("accepted", false),
                deviceId = payload.optString("device_id", ""),
                deviceToken = payload.optString("device_token", ""),
                nodeName = payload.optString("node_name", "Vericode Desktop"),
                certFingerprint = payload.optString("cert_fingerprint", "").lowercase(),
            )
            "ack" -> LanResponse.Ack(
                messageId = payload.optString("message_id", messageId),
                deduplicated = payload.optBoolean("deduplicated", false),
                matched = if (payload.has("matched")) payload.optBoolean("matched") else null,
            )
            "error" -> LanResponse.Error(
                messageId = messageId,
                code = payload.optString("code", "UNKNOWN"),
                message = payload.optString("message", "Unknown desktop error"),
            )
            else -> LanResponse.Error(
                messageId = messageId,
                code = "UNEXPECTED_RESPONSE",
                message = "Unexpected LAN response type: $type",
            )
        }
    }

    /**
     * Parses a desktop-generated pairing URI:
     * `vericode://pair?v=1&code=123456&host=192.168.1.50&port=18765&fp=<sha256>&name=<encoded>`
     */
    fun parsePairingUri(raw: String): PairingUriPayload? {
        val trimmed = raw.trim()
        if (!trimmed.startsWith("vericode://pair?", ignoreCase = true)) {
            return null
        }
        val query = trimmed.substringAfter('?', "")
        if (query.isBlank()) return null

        val params = mutableMapOf<String, String>()
        for (pair in query.split('&')) {
            val idx = pair.indexOf('=')
            if (idx <= 0) continue
            val key = pair.substring(0, idx)
            val value = URLDecoder.decode(pair.substring(idx + 1), StandardCharsets.UTF_8.name())
            params[key] = value
        }

        val version = params["v"]?.toIntOrNull() ?: return null
        if (version != PROTOCOL_VERSION) return null

        val code = params["code"]?.trim().orEmpty()
        val host = params["host"]?.trim().orEmpty()
        val port = params["port"]?.toIntOrNull() ?: DEFAULT_LAN_PORT
        val fp = params["fp"]?.trim()?.lowercase().orEmpty()
        val name = params["name"]?.trim().orEmpty().ifBlank { host }

        if (code.length != 6 || host.isBlank() || port !in 1..65535) {
            return null
        }

        return PairingUriPayload(
            pairingCode = code,
            host = host,
            port = port,
            certFingerprint = fp.ifBlank { null },
            nodeName = name,
        )
    }

    fun parseUdpBeacon(rawJson: String, fallbackHost: String): DiscoveredDesktop? {
        return try {
            val obj = JSONObject(rawJson)
            if (obj.optString("service") != "vericode") return null
            if (obj.optInt("version", 0) != PROTOCOL_VERSION) return null
            val host = obj.optString("ip", "").trim().ifBlank { fallbackHost }
            val port = obj.optInt("port", DEFAULT_LAN_PORT)
            val nodeName = obj.optString("node_name", host).trim().ifBlank { host }
            val fingerprint = obj.optString("cert_fingerprint", "").trim().lowercase()
            if (host.isBlank() || port !in 1..65535) return null
            DiscoveredDesktop(
                nodeName = nodeName,
                host = host,
                port = port,
                certFingerprint = fingerprint,
                source = "udp",
            )
        } catch (_: Exception) {
            null
        }
    }

    fun isPermanentErrorCode(code: String): Boolean =
        code in setOf(
            "UNAUTHORIZED",
            "DEVICE_DISABLED",
            "INVALID_INPUT",
            "INVALID_PAYLOAD",
            "UNSUPPORTED_TYPE",
            "PAYLOAD_TOO_LARGE",
        )

    private fun nowEpochSec(): Long = System.currentTimeMillis() / 1000L
}

data class PairingUriPayload(
    val pairingCode: String,
    val host: String,
    val port: Int,
    val certFingerprint: String?,
    val nodeName: String,
)

data class DiscoveredDesktop(
    val nodeName: String,
    val host: String,
    val port: Int,
    val certFingerprint: String,
    val source: String,
)

sealed interface LanResponse {
    val messageId: String

    data class Pong(
        override val messageId: String,
        val nodeName: String,
        val certFingerprint: String,
    ) : LanResponse

    data class PairResponse(
        override val messageId: String,
        val accepted: Boolean,
        val deviceId: String,
        val deviceToken: String,
        val nodeName: String,
        val certFingerprint: String,
    ) : LanResponse

    data class Ack(
        override val messageId: String,
        val deduplicated: Boolean,
        val matched: Boolean? = null,
    ) : LanResponse

    data class Error(
        override val messageId: String,
        val code: String,
        val message: String,
    ) : LanResponse
}
