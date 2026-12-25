package dev.vericode.android.network

import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.atomic.AtomicReference
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocketFactory
import javax.net.ssl.X509TrustManager

/**
 * TLS trust configuration for desktop nodes using self-signed ECDSA certificates.
 * - For already-paired desktops: enforces exact SHA-256 leaf certificate fingerprint pinning.
 * - For initial pairing / manual ping: captures the peer leaf SHA-256 fingerprint (and pins it if provided via QR/mDNS).
 */
object PinnedTlsSocketFactory {
    data class TlsPinningConfig(
        val sslSocketFactory: SSLSocketFactory,
        val trustManager: X509TrustManager,
        val hostnameVerifier: HostnameVerifier,
        val observedFingerprint: AtomicReference<String?>,
    )

    fun create(expectedFingerprint: String?): TlsPinningConfig {
        val normalizedExpected = expectedFingerprint?.trim()?.lowercase()?.takeIf { it.isNotBlank() }
        val observed = AtomicReference<String?>(null)

        val trustManager = object : X509TrustManager {
            override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit

            override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
                val leaf = chain?.firstOrNull()
                    ?: throw CertificateException("Desktop node presented an empty TLS certificate chain")
                val actualFingerprint = sha256Hex(leaf.encoded)
                observed.set(actualFingerprint)

                if (normalizedExpected != null && !actualFingerprint.equals(normalizedExpected, ignoreCase = true)) {
                    throw CertificateException("Desktop TLS certificate fingerprint mismatch")
                }
            }

            override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
        }

        val sslContext = SSLContext.getInstance("TLS")
        sslContext.init(null, arrayOf(trustManager), SecureRandom())

        // LAN nodes are authenticated by exact leaf certificate SHA-256 fingerprint pinning + device token,
        // not by public CA SAN hostname matching (since LAN IPv4 addresses can change via DHCP).
        val hostnameVerifier = HostnameVerifier { _, session ->
            val peerCert = session.peerCertificates.firstOrNull() as? X509Certificate ?: return@HostnameVerifier false
            val actual = sha256Hex(peerCert.encoded)
            observed.set(actual)
            normalizedExpected == null || actual.equals(normalizedExpected, ignoreCase = true)
        }

        return TlsPinningConfig(
            sslSocketFactory = sslContext.socketFactory,
            trustManager = trustManager,
            hostnameVerifier = hostnameVerifier,
            observedFingerprint = observed,
        )
    }

    fun sha256Hex(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        val sb = StringBuilder(digest.size * 2)
        for (b in digest) {
            sb.append(String.format("%02x", b))
        }
        return sb.toString()
    }
}
