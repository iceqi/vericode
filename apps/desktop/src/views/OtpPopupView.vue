<script setup lang="ts">
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { Check, Copy, Mail, Smartphone, X } from '@lucide/vue'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  copyOtpCode,
  getPopupOtp,
  hideOtpPopup,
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
import { useThemeStore } from '@/stores/theme'

const AUTO_DISMISS_MS = 15_000

const { t } = useI18n()
// Ensure floating popup inherits persisted light/dark/preset theme tokens.
useThemeStore()

const otp = ref<OtpRecord | null>(null)
const copied = ref(false)
const hovered = ref(false)
const nowMs = ref<number>(Date.now())

let clockTimer: ReturnType<typeof setInterval> | null = null
let dismissTimer: ReturnType<typeof setTimeout> | null = null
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

function clearDismissTimer(): void {
  if (dismissTimer) {
    clearTimeout(dismissTimer)
    dismissTimer = null
  }
}

function scheduleAutoDismiss(delayMs = AUTO_DISMISS_MS): void {
  clearDismissTimer()
  dismissTimer = setTimeout(() => {
    if (!hovered.value) {
      void handleDismiss()
    }
  }, delayMs)
}

function handleMouseEnter(): void {
  hovered.value = true
  clearDismissTimer()
}

function handleMouseLeave(): void {
  hovered.value = false
  if (otp.value && !copied.value) {
    scheduleAutoDismiss(6_000)
  }
}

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
    clearDismissTimer()
    dismissTimer = setTimeout(() => {
      void handleDismiss()
    }, 850)
  }
  catch {
    // Keep popup open so user can still read or retry copy.
  }
}

async function handleDismiss(): Promise<void> {
  clearDismissTimer()
  copied.value = false
  if (isDesktopRuntime()) {
    await hideOtpPopup().catch(() => {})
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
    const initial = await getPopupOtp().catch(() => null)
    if (initial) {
      otp.value = initial
      copied.value = initial.copied
      nowMs.value = Date.now()
      scheduleAutoDismiss()
    }

    const unlistenShow = await listen<OtpRecord>('popup:show', (event) => {
      otp.value = event.payload
      copied.value = false
      nowMs.value = Date.now()
      scheduleAutoDismiss()
    })
    const unlistenHide = await listen('popup:hide', () => {
      clearDismissTimer()
      otp.value = null
      copied.value = false
    })
    unlisteners.push(unlistenShow, unlistenHide)
  }
  else {
    const now = Date.now()
    otp.value = {
      id: 'preview',
      code: '583921',
      sourceType: 'sms',
      sourceName: 'Vericode',
      sender: '10690001',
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
  clearDismissTimer()
  while (unlisteners.length > 0) {
    unlisteners.pop()?.()
  }
})
</script>

<template>
  <div class="vc-popup-stage">
    <div
      v-if="otp"
      class="vc-popup-card"
      role="status"
      aria-live="polite"
      @mouseenter="handleMouseEnter"
      @mouseleave="handleMouseLeave"
    >
      <div class="vc-popup-header">
        <button
          type="button"
          class="vc-popup-source-btn"
          :title="otp.sender"
          @click="handleOpenMain"
        >
          <span class="vc-popup-badge">
            <Mail v-if="otp.sourceType === 'email'" :size="12" aria-hidden="true" />
            <Smartphone v-else :size="12" aria-hidden="true" />
            <span>{{ otp.sourceType === 'email' ? t('otp.sourceEmail') : t('otp.sourceSms') }}</span>
          </span>
          <span class="vc-popup-source">{{ otp.sourceName }}</span>
        </button>

        <div class="vc-popup-header-right">
          <span class="vc-popup-timer vc-notch-mono">{{ formattedTime }}</span>
          <button
            type="button"
            class="vc-popup-close-btn"
            :aria-label="t('common.cancel')"
            @click="handleDismiss"
          >
            <X :size="14" aria-hidden="true" />
          </button>
        </div>
      </div>

      <div class="vc-popup-body">
        <div class="vc-popup-code-group">
          <span class="vc-popup-code vc-notch-mono">{{ formattedCode }}</span>
          <span class="vc-popup-sender">{{ otp.sender }}</span>
        </div>

        <button
          type="button"
          class="vc-popup-copy-btn"
          :class="{ 'is-copied': copied }"
          @click="handleCopy"
        >
          <Check v-if="copied" :size="14" aria-hidden="true" />
          <Copy v-else :size="14" aria-hidden="true" />
          <span>{{ copied ? t('otp.copied') : t('otp.copyCode') }}</span>
        </button>
      </div>

      <div class="vc-popup-progress-track" aria-hidden="true">
        <div
          class="vc-popup-progress-fill"
          :style="{ width: `${remainingPercent}%` }"
        />
      </div>
    </div>
  </div>
</template>
