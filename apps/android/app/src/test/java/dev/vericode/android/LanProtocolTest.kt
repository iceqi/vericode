package dev.vericode.android

import dev.vericode.android.network.LanProtocol
import dev.vericode.android.network.LanResponse
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LanProtocolTest {

    @Test
    fun buildsFullSmsForwardEnvelopeForDesktopExtraction() {
        val fullSms = "【云服务】您的登录验证码为：583921，5分钟内有效，请勿泄露给他人。"
        val raw = LanProtocol.buildSmsForward(
            messageId = "sms-msg-1",
            deviceId = "dev-01",
            rawToken = "secret-token",
            sender = "10690001",
            smsBody = fullSms,
            expiresAtSec = 1_800_000_600L,
            timestampSec = 1_800_000_000L,
        )

        val root = JSONObject(raw)
        assertEquals(1, root.getInt("version"))
        assertEquals("sms-msg-1", root.getString("message_id"))
        assertEquals("dev-01", root.getString("device_id"))
        assertEquals("secret-token", root.getString("token"))
        assertEquals("otp.received", root.getString("type"))
        assertEquals(1_800_000_000L, root.getLong("timestamp"))
        assertEquals(1_800_000_600L, root.getLong("expires_at"))

        val payload = root.getJSONObject("payload")
        assertEquals("sms", payload.getString("source"))
        assertEquals("10690001", payload.getString("sender"))
        assertEquals(fullSms, payload.getString("sms_body"))
        // Extraction is delegated to desktop client
        assertFalse(payload.has("code"))
    }

    @Test
    fun parsesDesktopPairingUriWithEncodedNodeName() {
        val uri = "vericode://pair?v=1&code=654321&host=192.168.1.50&port=18765&fp=AABBCCDD&name=Office%20Mac"
        val parsed = LanProtocol.parsePairingUri(uri)

        assertNotNull(parsed)
        assertEquals("654321", parsed!!.pairingCode)
        assertEquals("192.168.1.50", parsed.host)
        assertEquals(18765, parsed.port)
        assertEquals("aabbccdd", parsed.certFingerprint)
        assertEquals("Office Mac", parsed.nodeName)
    }

    @Test
    fun rejectsMalformedOrUnsupportedVersionPairingUri() {
        assertNull(LanProtocol.parsePairingUri("vericode://pair?v=2&code=123456&host=192.168.1.50"))
        assertNull(LanProtocol.parsePairingUri("vericode://pair?v=1&code=123&host=192.168.1.50"))
        assertNull(LanProtocol.parsePairingUri("https://example.com/pair"))
    }

    @Test
    fun parsesAckWithMatchedFlagAndErrorResponses() {
        val ackJson = """
            {"version":1,"message_id":"sms-1","type":"ack","timestamp":1800000001,"payload":{"message_id":"sms-1","deduplicated":false,"matched":true}}
        """.trimIndent()
        val ack = LanProtocol.parseResponse(ackJson) as LanResponse.Ack
        assertEquals("sms-1", ack.messageId)
        assertFalse(ack.deduplicated)
        assertEquals(true, ack.matched)

        val errJson = """
            {"version":1,"message_id":"sms-2","type":"error","timestamp":1800000002,"payload":{"code":"UNAUTHORIZED","message":"Device revoked"}}
        """.trimIndent()
        val err = LanProtocol.parseResponse(errJson) as LanResponse.Error
        assertEquals("UNAUTHORIZED", err.code)
        assertTrue(LanProtocol.isPermanentErrorCode(err.code))
        assertFalse(LanProtocol.isPermanentErrorCode("RATE_LIMITED"))
    }

    @Test
    fun parsesUdpDiscoveryBeacon() {
        val beaconJson = """
            {"service":"vericode","version":1,"node_name":"Studio-PC","ip":"192.168.1.88","port":18765,"cert_fingerprint":"0123ABCD"}
        """.trimIndent()
        val discovered = LanProtocol.parseUdpBeacon(beaconJson, "192.168.1.88")
        assertNotNull(discovered)
        assertEquals("Studio-PC", discovered!!.nodeName)
        assertEquals("192.168.1.88", discovered.host)
        assertEquals(18765, discovered.port)
        assertEquals("0123abcd", discovered.certFingerprint)
    }
}
