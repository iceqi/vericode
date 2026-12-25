<script setup lang="ts">
import {
  ZButton,
  ZCard,
  ZEmpty,
  ZPageHeader,
  ZProgress,
  ZSegmented,
  ZTable,
  ZTag,
  type TableColumn,
} from '@codex-proxy/ui'
import {
  BellRing,
  Check,
  Clock,
  Copy,
  Mail,
  RefreshCw,
  ShieldCheck,
  Smartphone,
  Sparkles,
  Trash2,
} from '@lucide/vue'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { normalizeAppError } from '@/services/errors'
import type { OtpRecord } from '@/services/ipc'
import { notification } from '@/services/notification'
import { useAppStore } from '@/stores/app'
import {
  formatCountdown,
  formatOtpDisplay,
  type OtpSourceFilter,
  remainingPercentFor,
  remainingSecondsFor,
  useOtpStore,
} from '@/stores/otps'

const { t } = useI18n()
const appStore = useAppStore()
const otpStore = useOtpStore()

const copiedFlashId = ref<string | null>(null)

const filterOptions = computed(() => [
  { label: t('otp.filterAll'), value: 'all' },
  { label: t('otp.filterEmail'), value: 'email' },
  { label: t('otp.filterSms'), value: 'sms' },
])

const filterModel = computed<string>({
  get: () => otpStore.sourceFilter,
  set: (value: string) => {
    otpStore.sourceFilter = value as OtpSourceFilter
  },
})

const columns = computed<TableColumn<OtpRecord>[]>(() => [
  { key: 'code', label: t('otp.colCode'), kind: 'mono', width: 136 },
  { key: 'source', label: t('otp.colSource'), kind: 'identity', minWidth: 196 },
  { key: 'sender', label: t('otp.colSender'), kind: 'identity', minWidth: 200 },
  { key: 'remaining', label: t('otp.colRemaining'), kind: 'mono', width: 112 },
  { key: 'status', label: t('otp.colStatus'), kind: 'status', width: 96 },
  { key: 'actions', label: t('otp.colActions'), kind: 'actions', width: 180, minWidth: 180, align: 'right' },
])

async function handleCopy(record: OtpRecord): Promise<void> {
  try {
    await otpStore.copyRecord(record)
    copiedFlashId.value = record.id
    notification.success({
      title: record.sourceName,
      message: t('otp.copiedToast'),
    })
    setTimeout(() => {
      if (copiedFlashId.value === record.id) {
        copiedFlashId.value = null
      }
    }, 1500)
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    notification.error({
      title: t('errors.title'),
      message: `[${appError.code}] ${appError.message}`,
    })
  }
}

async function handleDelete(record: OtpRecord): Promise<void> {
  try {
    await otpStore.removeRecord(record.id)
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    notification.error({
      title: t('errors.title'),
      message: `[${appError.code}] ${appError.message}`,
    })
  }
}

async function handlePreviewPopup(): Promise<void> {
  try {
    await otpStore.triggerPopupPreview()
    notification.info({
      title: t('otp.previewPopup'),
      message: t('otp.previewPopupToast'),
    })
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    notification.error({
      title: t('errors.title'),
      message: `[${appError.code}] ${appError.message}`,
    })
  }
}

async function handlePreviewNotch(): Promise<void> {
  try {
    await otpStore.triggerNotchPreview()
    notification.info({
      title: t('otp.previewNotch'),
      message: t('otp.previewNotchToast'),
    })
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    notification.error({
      title: t('errors.title'),
      message: `[${appError.code}] ${appError.message}`,
    })
  }
}

async function handleCleanupExpired(): Promise<void> {
  try {
    const count = await otpStore.purgeExpired()
    notification.info({
      title: t('otp.cleanupExpired'),
      message: t('otp.cleanupDone', { count }),
    })
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    notification.error({
      title: t('errors.title'),
      message: `[${appError.code}] ${appError.message}`,
    })
  }
}

async function handleRefresh(): Promise<void> {
  await Promise.all([appStore.refreshBootstrap(), otpStore.fetchRecords()])
}

onMounted(() => {
  otpStore.startClock()
  void otpStore.fetchRecords()
  void otpStore.subscribeDesktopEvents()
})

onUnmounted(() => {
  otpStore.stopClock()
})
</script>

<template>
  <section class="vc-page">
    <ZPageHeader :title="t('otp.title')" :description="t('otp.description')">
      <template #actions>
        <ZSegmented v-model="filterModel" :options="filterOptions" size="small" />
        <ZButton
          size="small"
          :icon="BellRing"
          :disabled="!appStore.desktopRuntime"
          @click="handlePreviewPopup"
        >
          {{ t('otp.previewPopup') }}
        </ZButton>
        <ZButton
          v-if="appStore.bootstrap?.hasNotch"
          size="small"
          :icon="Sparkles"
          :disabled="!appStore.desktopRuntime"
          @click="handlePreviewNotch"
        >
          {{ t('otp.previewNotch') }}
        </ZButton>
        <ZButton
          size="small"
          :icon="RefreshCw"
          :loading="otpStore.loading || appStore.loading"
          @click="handleRefresh"
        >
          {{ t('common.refresh') }}
        </ZButton>
      </template>
    </ZPageHeader>

    <ZCard v-if="otpStore.latestRecord" :header="t('otp.latestTitle')">
      <template #actions>
        <div class="vc-tag-group">
          <ZTag
            :type="otpStore.latestRecord.sourceType === 'email' ? 'primary' : 'success'"
            size="small"
            effect="light"
            round
          >
            {{
              otpStore.latestRecord.sourceType === 'email'
                ? t('otp.sourceEmail')
                : t('otp.sourceSms')
            }}
          </ZTag>
          <ZTag
            v-if="otpStore.latestRecord.copied"
            type="success"
            size="small"
            effect="light"
            round
          >
            {{ t('otp.statusCopied') }}
          </ZTag>
        </div>
      </template>

      <div class="vc-otp-hero">
        <div class="vc-otp-hero__main">
          <div class="vc-otp-hero__code">
            {{ formatOtpDisplay(otpStore.latestRecord.code) }}
          </div>
          <div class="vc-otp-hero__meta">
            <span class="vc-module-name">{{ otpStore.latestRecord.sourceName }}</span>
            <span class="vc-module-detail">{{ otpStore.latestRecord.sender }}</span>
            <span v-if="otpStore.latestRecord.subject" class="vc-module-detail">
              · {{ otpStore.latestRecord.subject }}
            </span>
          </div>
        </div>

        <div class="vc-otp-hero__actions">
          <span class="vc-otp-countdown">
            <Clock :size="14" aria-hidden="true" />
            {{
              t('otp.remaining', {
                time: formatCountdown(remainingSecondsFor(otpStore.latestRecord, otpStore.nowMs)),
              })
            }}
          </span>
          <ZButton
            type="primary"
            :icon="copiedFlashId === otpStore.latestRecord.id ? Check : Copy"
            @click="handleCopy(otpStore.latestRecord)"
          >
            {{
              copiedFlashId === otpStore.latestRecord.id
                ? t('otp.copied')
                : t('otp.copyCode')
            }}
          </ZButton>
        </div>
      </div>

      <div class="vc-otp-hero__progress">
        <ZProgress
          :percentage="remainingPercentFor(otpStore.latestRecord, otpStore.nowMs)"
          :stroke-width="6"
          :show-text="false"
        />
      </div>
    </ZCard>

    <ZCard v-else>
      <ZEmpty
        :title="t('otp.emptyTitle')"
        :description="t('otp.emptyDescription')"
        :icon="ShieldCheck"
        surface="subtle"
      >
        <template #action>
          <div class="vc-tag-group">
            <ZButton
              type="primary"
              :icon="BellRing"
              :disabled="!appStore.desktopRuntime"
              @click="handlePreviewPopup"
            >
              {{ t('otp.previewPopup') }}
            </ZButton>
            <ZButton
              v-if="appStore.bootstrap?.hasNotch"
              :icon="Sparkles"
              :disabled="!appStore.desktopRuntime"
              @click="handlePreviewNotch"
            >
              {{ t('otp.previewNotch') }}
            </ZButton>
          </div>
        </template>
      </ZEmpty>
    </ZCard>

    <ZCard
      v-if="otpStore.filteredRecords.length > 0"
      :header="t('otp.historyTitle')"
    >
      <template #actions>
        <ZButton
          size="small"
          text
          :disabled="!appStore.desktopRuntime"
          @click="handleCleanupExpired"
        >
          {{ t('otp.cleanupExpired') }}
        </ZButton>
      </template>

      <ZTable
        :columns="columns"
        :data="otpStore.filteredRecords"
        row-key="id"
        :loading="otpStore.loading"
      >
        <template #code="{ row }">
          <span class="vc-otp-table-code">{{ formatOtpDisplay(row.code) }}</span>
        </template>

        <template #source="{ row }">
          <div class="vc-source-cell">
            <Mail v-if="row.sourceType === 'email'" :size="14" class="vc-source-cell__icon" aria-hidden="true" />
            <Smartphone v-else :size="14" class="vc-source-cell__icon" aria-hidden="true" />
            <span class="vc-source-cell__text">{{ row.sourceName }}</span>
          </div>
        </template>

        <template #sender="{ row }">
          <div class="vc-cell-stack">
            <span class="vc-module-name">{{ row.sender }}</span>
            <span v-if="row.subject" class="vc-module-detail">{{ row.subject }}</span>
          </div>
        </template>

        <template #remaining="{ row }">
          <span class="vc-mono">
            {{ formatCountdown(remainingSecondsFor(row, otpStore.nowMs)) }}
          </span>
        </template>

        <template #status="{ row }">
          <ZTag
            :type="row.copied ? 'success' : 'primary'"
            size="small"
            effect="light"
            round
          >
            {{ row.copied ? t('otp.statusCopied') : t('otp.statusUncopied') }}
          </ZTag>
        </template>

        <template #actions="{ row }">
          <div class="vc-row-actions">
            <ZButton
              size="small"
              text
              type="primary"
              :icon="copiedFlashId === row.id ? Check : Copy"
              @click="handleCopy(row)"
            >
              {{ copiedFlashId === row.id ? t('otp.copied') : t('otp.copyCode') }}
            </ZButton>
            <ZButton
              size="small"
              text
              type="danger"
              :icon="Trash2"
              @click="handleDelete(row)"
            >
              {{ t('common.delete') }}
            </ZButton>
          </div>
        </template>
      </ZTable>
    </ZCard>
  </section>
</template>
