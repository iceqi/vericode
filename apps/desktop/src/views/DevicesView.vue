<script setup lang="ts">
import {
  ZAlert,
  ZButton,
  ZCard,
  ZDescriptions,
  ZDescriptionsItem,
  ZDialog,
  ZEmpty,
  ZPageHeader,
  ZPopconfirm,
  ZSpace,
  ZSwitch,
  ZTable,
  ZTag,
  type TableColumn,
} from '@codex-proxy/ui'
import { Copy, Plus, RefreshCw, Smartphone, Trash2 } from '@lucide/vue'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { normalizeAppError } from '@/services/errors'
import type { PairedDevice } from '@/services/ipc'
import { notification } from '@/services/notification'
import { useAppStore } from '@/stores/app'
import { useDevicesStore } from '@/stores/devices'
import { formatCountdown, formatOtpDisplay, remainingSecondsFor } from '@/stores/otps'

const { t } = useI18n()
const appStore = useAppStore()
const devicesStore = useDevicesStore()

const pairDialogVisible = ref(false)
const nowMs = ref(Date.now())
const togglingIds = ref<Record<string, boolean>>({})

let timer: ReturnType<typeof setInterval> | null = null

const columns = computed<TableColumn<PairedDevice>[]>(() => [
  { key: 'device', label: t('devices.colDevice'), kind: 'identity', minWidth: 180 },
  { key: 'lastIp', label: t('devices.colIp'), kind: 'mono', width: 140 },
  { key: 'online', label: t('devices.colOnline'), kind: 'status', width: 108 },
  { key: 'lastSeenAt', label: t('devices.colLastSeen'), kind: 'datetime', minWidth: 160 },
  { key: 'allowReceive', label: t('devices.colAllowReceive'), kind: 'status', width: 112, align: 'center' },
  { key: 'actions', label: t('devices.colActions'), kind: 'actions', width: 144, minWidth: 144, align: 'right' },
])

const pairRemainingSecs = computed(() => {
  if (!devicesStore.pairingSession) {
    return 0
  }
  return remainingSecondsFor({ expiresAt: devicesStore.pairingSession.expiresAt }, nowMs.value)
})

const shortFingerprint = computed(() => {
  const fp = devicesStore.lanStatus?.certFingerprint ?? ''
  if (fp.length <= 24) {
    return fp || '—'
  }
  return `${fp.slice(0, 12)}…${fp.slice(-12)}`
})

async function handleOpenPairing(): Promise<void> {
  try {
    await devicesStore.beginPairing()
    nowMs.value = Date.now()
    pairDialogVisible.value = true
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    notification.error({
      title: t('errors.title'),
      message: `[${appError.code}] ${appError.message}`,
    })
  }
}

async function handleClosePairing(): Promise<void> {
  pairDialogVisible.value = false
  await devicesStore.stopPairing()
}

async function handleCopyPairUri(): Promise<void> {
  const uri = devicesStore.pairingSession?.qrPayload
  if (!uri) {
    return
  }
  try {
    if (typeof navigator !== 'undefined' && navigator.clipboard) {
      await navigator.clipboard.writeText(uri)
    }
    notification.success({
      title: t('devices.pairDialogTitle'),
      message: t('devices.pairUriCopied'),
    })
  }
  catch {
    // Ignore clipboard fallback error.
  }
}

async function handleRestartLan(): Promise<void> {
  try {
    await devicesStore.restartServer()
    notification.success({
      title: t('devices.lanStatusTitle'),
      message: t('devices.lanRestarted'),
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

async function handleToggleReceive(device: PairedDevice, allow: boolean): Promise<void> {
  togglingIds.value = { ...togglingIds.value, [device.id]: true }
  try {
    await devicesStore.toggleReceive(device.id, allow)
    notification.info({
      title: device.name,
      message: t('devices.receiveUpdated'),
    })
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    notification.error({
      title: t('errors.title'),
      message: `[${appError.code}] ${appError.message}`,
    })
  }
  finally {
    const next = { ...togglingIds.value }
    delete next[device.id]
    togglingIds.value = next
  }
}

async function handleRevoke(device: PairedDevice): Promise<void> {
  try {
    await devicesStore.revoke(device.id)
    notification.success({
      title: t('devices.title'),
      message: t('devices.revokedSuccess', { name: device.name }),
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

onMounted(() => {
  void devicesStore.fetchAll()
  timer = setInterval(() => {
    nowMs.value = Date.now()
  }, 1000)
})

onUnmounted(() => {
  if (timer) {
    clearInterval(timer)
  }
})
</script>

<template>
  <section class="vc-page">
    <ZPageHeader :title="t('devices.title')" :description="t('devices.description')">
      <template #actions>
        <ZButton :icon="RefreshCw" :loading="devicesStore.loading" @click="devicesStore.fetchAll()">
          {{ t('common.refresh') }}
        </ZButton>
        <ZButton
          :disabled="!appStore.desktopRuntime"
          @click="handleRestartLan"
        >
          {{ t('devices.restartLan') }}
        </ZButton>
        <ZButton
          type="primary"
          :icon="Plus"
          :disabled="!appStore.desktopRuntime"
          :loading="devicesStore.pairingLoading"
          @click="handleOpenPairing"
        >
          {{ t('devices.add') }}
        </ZButton>
      </template>
    </ZPageHeader>

    <ZAlert
      v-if="!appStore.desktopRuntime"
      type="info"
      :title="t('otp.ipcBrowserHint')"
      show-icon
      :closable="false"
    />

    <ZCard :header="t('devices.lanStatusTitle')">
      <template #actions>
        <div class="vc-tag-group">
          <ZTag
            :type="devicesStore.lanStatus?.running ? 'success' : 'warning'"
            size="small"
            effect="light"
            round
          >
            {{ devicesStore.lanStatus?.running ? t('devices.lanRunning') : t('devices.lanStopped') }}
          </ZTag>
          <ZTag
            :type="devicesStore.lanStatus?.mdnsActive ? 'primary' : 'default'"
            size="small"
            effect="light"
            round
          >
            {{ devicesStore.lanStatus?.mdnsActive ? t('devices.mdnsActive') : t('devices.mdnsInactive') }}
          </ZTag>
          <ZTag
            v-if="devicesStore.lanStatus?.udpDiscoveryActive"
            type="info"
            size="small"
            effect="light"
            round
          >
            {{ t('devices.udpActive') }}
          </ZTag>
        </div>
      </template>

      <ZDescriptions :column="3" size="small">
        <ZDescriptionsItem :label="t('devices.fieldAddresses')">
          <span class="vc-mono">
            {{ devicesStore.lanStatus?.advertisedIps.join(', ') || '—' }}
          </span>
        </ZDescriptionsItem>
        <ZDescriptionsItem :label="t('devices.fieldPort')">
          <span class="vc-mono">{{ devicesStore.lanStatus?.port ?? 18765 }}</span>
        </ZDescriptionsItem>
        <ZDescriptionsItem :label="t('devices.fieldFingerprint')">
          <span class="vc-mono">{{ shortFingerprint }}</span>
        </ZDescriptionsItem>
      </ZDescriptions>
    </ZCard>

    <ZCard padding="none">
      <ZTable
        :columns="columns"
        :data="devicesStore.devices"
        row-key="id"
        :loading="devicesStore.loading"
      >
        <template #device="{ row }">
          <div class="vc-cell-stack">
            <span class="vc-module-name">{{ row.name }}</span>
            <span class="vc-module-detail">{{ row.platform }}</span>
          </div>
        </template>

        <template #lastIp="{ row }">
          <span class="vc-mono">{{ row.lastIp ?? '—' }}</span>
        </template>

        <template #online="{ row }">
          <ZTag :type="row.online ? 'success' : 'default'" size="small" effect="light" round>
            {{ row.online ? t('devices.statusOnline') : t('devices.statusOffline') }}
          </ZTag>
        </template>

        <template #lastSeenAt="{ row }">
          <span class="vc-mono">{{ row.lastSeenAt ?? '—' }}</span>
        </template>

        <template #allowReceive="{ row }">
          <ZSwitch
            :model-value="row.allowReceive"
            :disabled="Boolean(togglingIds[row.id])"
            @update:model-value="value => handleToggleReceive(row, Boolean(value))"
          />
        </template>

        <template #actions="{ row }">
          <ZPopconfirm
            :title="t('devices.revokeConfirm')"
            confirm-button-type="danger"
            @confirm="handleRevoke(row)"
          >
            <template #reference>
              <ZButton size="small" text type="danger" :icon="Trash2">
                {{ t('devices.revoke') }}
              </ZButton>
            </template>
          </ZPopconfirm>
        </template>

        <template #empty>
          <ZEmpty
            :title="t('devices.emptyTitle')"
            :description="t('devices.emptyDescription')"
            :icon="Smartphone"
            surface="none"
          >
            <template #action>
              <ZButton
                type="primary"
                :icon="Plus"
                :disabled="!appStore.desktopRuntime"
                @click="handleOpenPairing"
              >
                {{ t('devices.add') }}
              </ZButton>
            </template>
          </ZEmpty>
        </template>
      </ZTable>
    </ZCard>

    <ZDialog
      v-model="pairDialogVisible"
      :title="t('devices.pairDialogTitle')"
      :description="t('devices.pairDialogDescription')"
      width="480px"
      @update:model-value="open => { if (!open) void handleClosePairing() }"
    >
      <div v-if="devicesStore.pairingSession" class="vc-setting-group">
        <div class="vc-pair-code-box">
          <span class="vc-kpi-label">{{ t('devices.pairCodeLabel') }}</span>
          <span class="vc-otp-hero__code">
            {{ formatOtpDisplay(devicesStore.pairingSession.pairingCode) }}
          </span>
          <span class="vc-module-detail">
            {{ t('devices.pairExpiresIn', { time: formatCountdown(pairRemainingSecs) }) }}
          </span>
        </div>

        <ZDescriptions :column="1" size="small">
          <ZDescriptionsItem :label="t('devices.fieldAddresses')">
            <span class="vc-mono">
              {{ devicesStore.pairingSession.ipAddresses.join(', ') }}:{{ devicesStore.pairingSession.port }}
            </span>
          </ZDescriptionsItem>
          <ZDescriptionsItem :label="t('devices.fieldFingerprint')">
            <span class="vc-mono">
              {{ devicesStore.pairingSession.certFingerprint.slice(0, 16) }}…
            </span>
          </ZDescriptionsItem>
        </ZDescriptions>

        <div class="vc-version-card">
          <span class="vc-kpi-label">{{ t('devices.pairUriLabel') }}</span>
          <span class="vc-mono vc-break-all">{{ devicesStore.pairingSession.qrPayload }}</span>
        </div>
      </div>

      <template #footer>
        <ZSpace :size="8">
          <ZButton :icon="Copy" @click="handleCopyPairUri">
            {{ t('devices.copyPairUri') }}
          </ZButton>
          <ZButton :loading="devicesStore.pairingLoading" @click="handleOpenPairing">
            {{ t('devices.regenerateCode') }}
          </ZButton>
          <ZButton type="primary" @click="handleClosePairing">
            {{ t('common.cancel') }}
          </ZButton>
        </ZSpace>
      </template>
    </ZDialog>
  </section>
</template>
