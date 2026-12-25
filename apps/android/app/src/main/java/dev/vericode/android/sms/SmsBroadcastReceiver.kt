package dev.vericode.android.sms

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.provider.Telephony
import dev.vericode.android.VericodeApp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

/**
 * Listens for incoming Android SMS broadcasts, reassembles multipart messages per sender,
 * and queues encrypted LAN forwarding of the full SMS text to all enabled paired desktops.
 * Verification code extraction (local rules + optional AI learning) is performed on the desktop.
 */
class SmsBroadcastReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Telephony.Sms.Intents.SMS_RECEIVED_ACTION) {
            return
        }

        val messages = Telephony.Sms.Intents.getMessagesFromIntent(intent)
        if (messages.isNullOrEmpty()) {
            return
        }

        // Reassemble multipart SMS bodies per sender
        val groupedBySender = linkedMapOf<String, StringBuilder>()
        for (sms in messages) {
            val sender = sms.displayOriginatingAddress?.trim().orEmpty().ifBlank { "SMS" }
            val body = sms.displayMessageBody.orEmpty()
            groupedBySender.getOrPut(sender) { StringBuilder() }.append(body)
        }

        val nonEmptyMessages = groupedBySender
            .mapNotNull { (sender, bodyBuilder) ->
                val fullBody = bodyBuilder.toString().trim()
                if (fullBody.isEmpty()) null else sender to fullBody
            }
        if (nonEmptyMessages.isEmpty()) {
            return
        }

        val pendingResult = goAsync()
        val app = context.applicationContext as? VericodeApp
        if (app == null) {
            pendingResult.finish()
            return
        }

        CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
            try {
                for ((sender, fullBody) in nonEmptyMessages) {
                    app.container.deliveryCoordinator.enqueueSmsForAllEnabledDesktops(
                        sender = sender,
                        smsBody = fullBody,
                    )
                }
            } finally {
                pendingResult.finish()
            }
        }
    }
}
