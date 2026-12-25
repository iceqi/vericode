<script setup lang="ts">
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { Check, Copy, Mail, Smartphone, X } from '@lucide/vue'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  copyOtpCode,
  getNotchOtp,
  hideNotchHud,
  isDesktopRuntime,
  openMainWindow,
  type OtpRecord,
} from '@/services/ipc'
import {
  formatCountdown,
  formatOtpDisplay,
  remainingPercentFor,
  remainingSecondsFor,
} from '@/stores/otps'

const { t } = useI18n()

const otp = ref<OtpRecord | null>(null)
const copied = ref(false)
const nowMs = ref<number>(Date.now())

let clockTimer: ReturnType<typeof setInterval> | null = null
let hideTimer: ReturnType<typeof setTimeout> | null = null
const unlisteners: UnlistenFn[] = []

const remainingSecs = computed(() =>
  otp.value ? remainingSecondsFor(otp.value, nowMs.value) : 0,
)

const remainingPercent = computed(() =>
  otp.value ? remainingPercentFor(otp.value, nowMs.value) : 0,
)

const formattedCode = computed(() =>
  otp.value ? formatOtpDisplay(otp.value.code) : '',
)

const formattedTime = computed(() => formatCountdown(remainingSecs.value))

async function handleCopy(): Promise<void> {
  if (!otp.value) {
    return
  }
  try {
    if (isDesktopRuntime()) {
      await copyOtpCode(otp.value.id)
    }
    else if (typeof navigator !== 'undefined' && navigator.clipboard) {
      await navigator.clipboard.writeText(otp.value.code)
    }
    copied.value = true
    if (hideTimer) {
      clearTimeout(hideTimer)
    }
    hideTimer = setTimeout(() => {
      void handleDismiss()
    }, 850)
  }
  catch {
    // Keep capsule open so user can still read or retry.
  }
}

async function handleDismiss(): Promise<void> {
  copied.value = false
  if (isDesktopRuntime()) {
    await hideNotchHud().catch(() => {})
  }
  else {
    otp.value = null
  }
}

async function handleOpenMain(): Promise<void> {
  if (isDesktopRuntime()) {
    await openMainWindow().catch(() => {})
  }
}

onMounted(async () => {
  clockTimer = setInterval(() => {
    nowMs.value = Date.now()
    if (otp.value && remainingSecondsFor(otp.value, nowMs.value) <= 0) {
      void handleDismiss()
    }
  }, 1000)

  if (isDesktopRuntime()) {
    const initial = await getNotchOtp().catch(() => null)
    if (initial) {
      otp.value = initial
      copied.value = initial.copied
      nowMs.value = Date.now()
    }

    const unlistenShow = await listen<OtpRecord>('notch:show', (event) => {
      if (hideTimer) {
        clearTimeout(hideTimer)
        hideTimer = null
      }
      otp.value = event.payload
      copied.value = false
      nowMs.value = Date.now()
    })
    const unlistenHide = await listen('notch:hide', () => {
      otp.value = null
      copied.value = false
    })
    unlisteners.push(unlistenShow, unlistenHide)
  }
  else {
    // Browser preview sample so /#/notch can be inspected visually outside Tauri too.
    const now = Date.now()
    otp.value = {
      id: 'preview',
      code: '583921',
      sourceType: 'email',
      sourceName: 'Vericode',
      sender: 'security@vericode.local',
      subject: null,
      receivedAt: new Date(now).toISOString(),
      expiresAt: new Date(now + 60_000).toISOString(),
      copied: false,
      emailAccountId: null,
      ruleId: null,
    }
  }
})

onUnmounted(() => {
  if (clockTimer) {
    clearInterval(clockTimer)
  }
  if (hideTimer) {
    clearTimeout(hideTimer)
  }
  while (unlisteners.length > 0) {
    unlisteners.pop()?.()
  }
})
</script>

<template>
  <div class="vc-notch-stage">
    <div v-if="otp" class="vc-notch-capsule" role="status" aria-live="polite">
      <div class="vc-notch-ears">
        <span class="vc-notch-ear vc-notch-ear--left">
          <Mail v-if="otp.sourceType === 'email'" :size="12" aria-hidden="true" />
          <Smartphone v-else :size="12" aria-hidden="true" />
          <span>{{ otp.sourceType === 'email' ? t('otp.sourceEmail') : t('otp.sourceSms') }}</span>
        </span>

        <button
          type="button"
          class="vc-notch-address vc-notch-mono"
          :title="otp.sourceName"
          @click="handleOpenMain"
        >
          {{ otp.sourceName }}
        </button>

        <span class="vc-notch-ear vc-notch-ear--right vc-notch-mono">
          {{ formattedTime }}
        </span>
      </div>

      <div class="vc-notch-body">
        <button
          type="button"
          class="vc-notch-meta"
          :title="otp.subject ? `${otp.subject} · ${otp.sender}` : otp.sender"
          @click="handleOpenMain"
        >
          <span class="vc-notch-source">{{ otp.subject || otp.sender }}</span>
          <span v-if="otp.subject" class="vc-notch-sender">{{ otp.sender }}</span>
        </button>

        <span class="vc-notch-code vc-notch-mono">{{ formattedCode }}</span>

        <div class="vc-notch-actions">
          <button
            type="button"
            class="vc-notch-copy-btn"
            :class="{ 'is-copied': copied }"
            @click="handleCopy"
          >
            <Check v-if="copied" :size="13" aria-hidden="true" />
            <Copy v-else :size="13" aria-hidden="true" />
            <span>{{ copied ? t('otp.copied') : t('otp.copyCode') }}</span>
          </button>

          <button
            type="button"
            class="vc-notch-close-btn"
            :aria-label="t('common.cancel')"
            @click="handleDismiss"
          >
            <X :size="13" aria-hidden="true" />
          </button>
        </div>
      </div>

      <div class="vc-notch-progress-track" aria-hidden="true">
        <div
          class="vc-notch-progress-fill"
          :style="{ width: `${remainingPercent}%` }"
        />
      </div>
    </div>
  </div>
</template>
