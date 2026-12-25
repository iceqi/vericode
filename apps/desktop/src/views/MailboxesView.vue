<script setup lang="ts">
import {
  ZAlert,
  ZButton,
  ZCard,
  ZCol,
  ZDialog,
  ZEmpty,
  ZForm,
  ZFormItem,
  ZInput,
  ZInputNumber,
  ZPageHeader,
  ZPopconfirm,
  ZRow,
  ZSelect,
  ZSpace,
  ZSwitch,
  ZTable,
  ZTag,
  ZTooltip,
  type TableColumn,
} from '@codex-proxy/ui'
import { Activity, Mail, Pencil, Plus, RefreshCw, Trash2 } from '@lucide/vue'
import { computed, nextTick, onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { normalizeAppError } from '@/services/errors'
import type {
  EmailAccount,
  EmailProxyMode,
  EmailSecurityMode,
  EmailSyncStatus,
} from '@/services/ipc'
import { notification } from '@/services/notification'
import { useAppStore } from '@/stores/app'
import { useMailboxStore } from '@/stores/mailboxes'

const { t } = useI18n()
const appStore = useAppStore()
const mailboxStore = useMailboxStore()

const dialogVisible = ref(false)
const editingId = ref<string | null>(null)
const formError = ref<string | null>(null)
const formTestSuccess = ref<string | null>(null)
const testingForm = ref(false)
const togglingIds = ref<Record<string, boolean>>({})
const testingIds = ref<Record<string, boolean>>({})

interface MailboxFormState {
  name: string
  emailAddress: string
  imapHost: string
  imapPort: number
  securityMode: EmailSecurityMode
  proxyMode: EmailProxyMode
  proxyHost: string
  proxyPort: number
  username: string
  password: string
  enabled: boolean
}

const form = reactive<MailboxFormState>({
  name: '',
  emailAddress: '',
  imapHost: '',
  imapPort: 993,
  securityMode: 'tls',
  proxyMode: 'none',
  proxyHost: '127.0.0.1',
  proxyPort: 7890,
  username: '',
  password: '',
  enabled: true,
})

const KNOWN_IMAP_PRESETS: Record<string, { host: string, port: number, security: EmailSecurityMode }> = {
  'gmail.com': { host: 'imap.gmail.com', port: 993, security: 'tls' },
  'googlemail.com': { host: 'imap.gmail.com', port: 993, security: 'tls' },
  'qq.com': { host: 'imap.qq.com', port: 993, security: 'tls' },
  'foxmail.com': { host: 'imap.qq.com', port: 993, security: 'tls' },
  '163.com': { host: 'imap.163.com', port: 993, security: 'tls' },
  '126.com': { host: 'imap.126.com', port: 993, security: 'tls' },
  'outlook.com': { host: 'outlook.office365.com', port: 993, security: 'tls' },
  'hotmail.com': { host: 'outlook.office365.com', port: 993, security: 'tls' },
  'live.com': { host: 'outlook.office365.com', port: 993, security: 'tls' },
  'icloud.com': { host: 'imap.mail.me.com', port: 993, security: 'tls' },
  'aliyun.com': { host: 'imap.aliyun.com', port: 993, security: 'tls' },
  'sina.com': { host: 'imap.sina.com', port: 993, security: 'tls' },
}

const isEditing = computed(() => editingId.value !== null)
const usesProxy = computed(() => form.proxyMode !== 'none')

const securityOptions = computed(() => [
  { label: t('mailboxes.securityTls'), value: 'tls' as EmailSecurityMode },
  { label: t('mailboxes.securityStartTls'), value: 'start_tls' as EmailSecurityMode },
  { label: t('mailboxes.securityNone'), value: 'none' as EmailSecurityMode },
])

const proxyOptions = computed(() => [
  { label: t('mailboxes.proxyNone'), value: 'none' as EmailProxyMode },
  { label: t('mailboxes.proxyHttp'), value: 'http' as EmailProxyMode },
  { label: t('mailboxes.proxySocks5'), value: 'socks5' as EmailProxyMode },
])

const columns = computed<TableColumn<EmailAccount>[]>(() => [
  { key: 'account', label: t('mailboxes.colAccount'), kind: 'identity', minWidth: 180 },
  { key: 'server', label: t('mailboxes.colServer'), kind: 'mono', minWidth: 185 },
  { key: 'securityMode', label: t('mailboxes.colSecurity'), kind: 'status', width: 96 },
  { key: 'credential', label: t('mailboxes.colCredential'), kind: 'status', width: 124 },
  { key: 'listenStatus', label: t('mailboxes.colStatus'), kind: 'status', width: 88 },
  { key: 'enabled', label: t('mailboxes.colEnabled'), kind: 'status', width: 88, align: 'center' },
  { key: 'actions', label: t('mailboxes.colActions'), kind: 'actions', width: 344, minWidth: 344, align: 'right' },
])

function resetForm(): void {
  editingId.value = null
  formError.value = null
  formTestSuccess.value = null
  form.name = ''
  form.emailAddress = ''
  form.imapHost = ''
  form.imapPort = 993
  form.securityMode = 'tls'
  form.proxyMode = 'none'
  form.proxyHost = '127.0.0.1'
  form.proxyPort = 7890
  form.username = ''
  form.password = ''
  form.enabled = true
}

function openCreateDialog(): void {
  resetForm()
  dialogVisible.value = true
}

function openEditDialog(account: EmailAccount): void {
  editingId.value = account.id
  formError.value = null
  formTestSuccess.value = null
  form.name = account.name
  form.emailAddress = account.emailAddress
  form.imapHost = account.imapHost
  form.imapPort = account.imapPort
  form.securityMode = account.securityMode
  form.proxyMode = account.proxyMode ?? 'none'
  form.proxyHost = account.proxyHost ?? '127.0.0.1'
  form.proxyPort = account.proxyPort ?? 7890
  form.username = account.username
  form.password = ''
  form.enabled = account.enabled
  dialogVisible.value = true
}

function handleEmailBlur(): void {
  const email = form.emailAddress.trim()
  if (!email) {
    return
  }
  if (!form.username.trim()) {
    form.username = email
  }
  const atIndex = email.lastIndexOf('@')
  if (atIndex > 0) {
    const domain = email.slice(atIndex + 1).toLowerCase()
    const preset = KNOWN_IMAP_PRESETS[domain]
    if (preset && !form.imapHost.trim()) {
      form.imapHost = preset.host
      form.imapPort = preset.port
      form.securityMode = preset.security
    }
    if (!form.name.trim()) {
      form.name = domain.split('.')[0]?.toUpperCase() || email
    }
  }
}

function handleSecurityChange(mode: EmailSecurityMode): void {
  if (mode === 'tls' && form.imapPort === 143) {
    form.imapPort = 993
  }
  else if (mode !== 'tls' && form.imapPort === 993) {
    form.imapPort = 143
  }
}

function securityTagLabel(mode: EmailSecurityMode): string {
  if (mode === 'start_tls') {
    return 'STARTTLS'
  }
  if (mode === 'none') {
    return 'PLAIN'
  }
  return 'SSL/TLS'
}

function proxyTagLabel(account: EmailAccount): string | null {
  if (account.proxyMode === 'http') {
    return `HTTP ${account.proxyHost ?? ''}:${account.proxyPort ?? ''}`
  }
  if (account.proxyMode === 'socks5') {
    return `SOCKS5 ${account.proxyHost ?? ''}:${account.proxyPort ?? ''}`
  }
  return null
}

function statusTagType(status: EmailSyncStatus): 'success' | 'info' | 'warning' | 'danger' | 'default' {
  if (status === 'listening' || status === 'polling') {
    return 'success'
  }
  if (status === 'connecting') {
    return 'warning'
  }
  if (status === 'error') {
    return 'danger'
  }
  if (status === 'disabled') {
    return 'default'
  }
  return 'info'
}

function statusLabel(status: EmailSyncStatus): string {
  const map: Record<EmailSyncStatus, string> = {
    idle: t('mailboxes.statusIdle'),
    connecting: t('mailboxes.statusConnecting'),
    listening: t('mailboxes.statusListening'),
    polling: t('mailboxes.statusPolling'),
    error: t('mailboxes.statusError'),
    disabled: t('mailboxes.statusDisabled'),
  }
  return map[status]
}

async function flushPendingInput(): Promise<void> {
  if (typeof document !== 'undefined' && document.activeElement instanceof HTMLElement) {
    document.activeElement.blur()
  }
  await nextTick()
}

function resolvedProxyPayload(): {
  proxyMode: EmailProxyMode
  proxyHost: string | null
  proxyPort: number | null
} {
  if (form.proxyMode === 'none') {
    return {
      proxyMode: 'none',
      proxyHost: null,
      proxyPort: null,
    }
  }
  return {
    proxyMode: form.proxyMode,
    proxyHost: form.proxyHost.trim() || null,
    proxyPort: Number(form.proxyPort) || null,
  }
}

async function handleSubmit(): Promise<void> {
  await flushPendingInput()
  formError.value = null

  const email = form.emailAddress.trim()
  // Default IMAP username to the email address when left blank (most common case).
  const username = form.username.trim() || email
  const name = form.name.trim() || email
  const imapHost = form.imapHost.trim()

  if (!email) {
    formError.value = t('mailboxes.validationEmailRequired')
    return
  }
  if (!imapHost) {
    formError.value = t('mailboxes.validationHostRequired')
    return
  }
  if (!name || !username) {
    formError.value = t('mailboxes.validationRequired')
    return
  }

  const proxy = resolvedProxyPayload()
  if (proxy.proxyMode !== 'none' && (!proxy.proxyHost || !proxy.proxyPort || proxy.proxyPort < 1 || proxy.proxyPort > 65535)) {
    formError.value = t('mailboxes.validationProxyRequired')
    return
  }

  if (!isEditing.value && !form.password.trim()) {
    formError.value = t('mailboxes.validationPasswordRequired')
    return
  }

  // Keep visible form synced with defaulted values before saving.
  form.name = name
  form.username = username

  try {
    if (editingId.value) {
      const updated = await mailboxStore.updateAccount({
        id: editingId.value,
        name,
        emailAddress: email,
        imapHost,
        imapPort: form.imapPort,
        securityMode: form.securityMode,
        proxyMode: proxy.proxyMode,
        proxyHost: proxy.proxyHost,
        proxyPort: proxy.proxyPort,
        username,
        password: form.password.trim() ? form.password : undefined,
        enabled: form.enabled,
      })
      notification.success({
        title: t('mailboxes.title'),
        message: t('mailboxes.updatedSuccess', { name: updated.name }),
      })
    }
    else {
      const created = await mailboxStore.createAccount({
        name,
        emailAddress: email,
        imapHost,
        imapPort: form.imapPort,
        securityMode: form.securityMode,
        proxyMode: proxy.proxyMode,
        proxyHost: proxy.proxyHost,
        proxyPort: proxy.proxyPort,
        username,
        password: form.password,
        enabled: form.enabled,
      })
      notification.success({
        title: t('mailboxes.title'),
        message: t('mailboxes.createdSuccess', { name: created.name }),
      })
    }
    dialogVisible.value = false
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    formError.value = `[${appError.code}] ${appError.message}`
  }
}

async function handleToggle(account: EmailAccount, enabled: boolean): Promise<void> {
  togglingIds.value = { ...togglingIds.value, [account.id]: true }
  try {
    await mailboxStore.toggleAccount(account.id, enabled)
    notification.info({
      title: t('mailboxes.title'),
      message: t('mailboxes.toggledSuccess'),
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
    delete next[account.id]
    togglingIds.value = next
  }
}

async function handleDelete(account: EmailAccount): Promise<void> {
  try {
    await mailboxStore.removeAccount(account.id)
    notification.success({
      title: t('mailboxes.title'),
      message: t('mailboxes.deletedSuccess', { name: account.name }),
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

async function handleTestFormConnection(): Promise<void> {
  await flushPendingInput()
  formError.value = null
  formTestSuccess.value = null

  const proxy = resolvedProxyPayload()
  if (proxy.proxyMode !== 'none' && (!proxy.proxyHost || !proxy.proxyPort || proxy.proxyPort < 1 || proxy.proxyPort > 65535)) {
    formError.value = t('mailboxes.validationProxyRequired')
    return
  }

  testingForm.value = true
  try {
    const username = form.username.trim() || form.emailAddress.trim()
    const result = await mailboxStore.testConnection({
      accountId: editingId.value ?? undefined,
      imapHost: form.imapHost.trim(),
      imapPort: form.imapPort,
      securityMode: form.securityMode,
      proxyMode: proxy.proxyMode,
      proxyHost: proxy.proxyHost,
      proxyPort: proxy.proxyPort,
      username,
      password: form.password.trim() ? form.password : undefined,
    })
    const modeText = result.supportsIdle ? t('mailboxes.modeIdle') : t('mailboxes.modePolling')
    formTestSuccess.value = t('mailboxes.testSuccess', {
      latency: result.latencyMs,
      mode: modeText,
    })
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    formError.value = `[${appError.code}] ${appError.message}`
  }
  finally {
    testingForm.value = false
  }
}

async function handleTestRowConnection(account: EmailAccount): Promise<void> {
  testingIds.value = { ...testingIds.value, [account.id]: true }
  try {
    const result = await mailboxStore.testConnection({ accountId: account.id })
    const modeText = result.supportsIdle ? t('mailboxes.modeIdle') : t('mailboxes.modePolling')
    notification.success({
      title: account.name,
      message: t('mailboxes.testSuccess', {
        latency: result.latencyMs,
        mode: modeText,
      }),
    })
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    notification.error({
      title: account.name,
      message: `[${appError.code}] ${appError.message}`,
    })
  }
  finally {
    const next = { ...testingIds.value }
    delete next[account.id]
    testingIds.value = next
  }
}

async function handleSyncNow(account: EmailAccount): Promise<void> {
  try {
    await mailboxStore.syncNow(account.id)
    notification.info({
      title: account.name,
      message: t('mailboxes.syncTriggered'),
    })
    void mailboxStore.fetchAccounts()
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
  void mailboxStore.fetchAccounts()
})
</script>

<template>
  <section class="vc-page">
    <ZPageHeader :title="t('mailboxes.title')" :description="t('mailboxes.description')">
      <template #actions>
        <ZButton
          :icon="RefreshCw"
          :loading="mailboxStore.loading"
          @click="mailboxStore.fetchAccounts()"
        >
          {{ t('common.refresh') }}
        </ZButton>
        <ZButton
          type="primary"
          :icon="Plus"
          :disabled="!appStore.desktopRuntime"
          @click="openCreateDialog"
        >
          {{ t('mailboxes.add') }}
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

    <ZAlert
      v-else-if="mailboxStore.lastError"
      type="error"
      :title="mailboxStore.lastError.code"
      :description="mailboxStore.lastError.message"
      show-icon
      :closable="false"
    />

    <ZCard padding="none">
      <ZTable
        :columns="columns"
        :data="mailboxStore.accounts"
        row-key="id"
        :loading="mailboxStore.loading"
      >
        <template #account="{ row }">
          <div class="vc-cell-stack">
            <span class="vc-module-name">{{ row.name }}</span>
            <span class="vc-module-detail">{{ row.emailAddress }}</span>
          </div>
        </template>

        <template #server="{ row }">
          <div class="vc-cell-stack">
            <span class="vc-mono">{{ row.imapHost }}:{{ row.imapPort }}</span>
            <ZTag
              v-if="proxyTagLabel(row)"
              type="info"
              size="small"
              effect="light"
              round
            >
              {{ proxyTagLabel(row) }}
            </ZTag>
          </div>
        </template>

        <template #securityMode="{ row }">
          <ZTag
            :type="row.securityMode === 'none' ? 'warning' : 'default'"
            size="small"
            effect="light"
            round
          >
            {{ securityTagLabel(row.securityMode) }}
          </ZTag>
        </template>

        <template #credential="{ row }">
          <ZTag
            :type="row.hasPassword ? 'success' : 'danger'"
            size="small"
            effect="light"
            round
          >
            {{ row.hasPassword ? t('mailboxes.credentialStored') : t('mailboxes.credentialMissing') }}
          </ZTag>
        </template>

        <template #listenStatus="{ row }">
          <ZTooltip v-if="row.lastError" :content="row.lastError" placement="top">
            <ZTag :type="statusTagType(row.listenStatus)" size="small" effect="light" round>
              {{ statusLabel(row.listenStatus) }}
            </ZTag>
          </ZTooltip>
          <ZTag v-else :type="statusTagType(row.listenStatus)" size="small" effect="light" round>
            {{ statusLabel(row.listenStatus) }}
          </ZTag>
        </template>

        <template #enabled="{ row }">
          <ZSwitch
            :model-value="row.enabled"
            :disabled="Boolean(togglingIds[row.id])"
            @update:model-value="value => handleToggle(row, Boolean(value))"
          />
        </template>

        <template #actions="{ row }">
          <div class="vc-row-actions">
            <ZButton
              size="small"
              text
              :icon="Activity"
              :loading="Boolean(testingIds[row.id])"
              @click="handleTestRowConnection(row)"
            >
              {{ t('mailboxes.testConnection') }}
            </ZButton>
            <ZButton
              v-if="row.enabled"
              size="small"
              text
              :icon="RefreshCw"
              @click="handleSyncNow(row)"
            >
              {{ t('mailboxes.syncNow') }}
            </ZButton>
            <ZButton
              size="small"
              text
              :icon="Pencil"
              @click="openEditDialog(row)"
            >
              {{ t('common.edit') }}
            </ZButton>
            <ZPopconfirm
              :title="t('mailboxes.deleteConfirm')"
              confirm-button-type="danger"
              @confirm="handleDelete(row)"
            >
              <template #reference>
                <ZButton size="small" text type="danger" :icon="Trash2">
                  {{ t('common.delete') }}
                </ZButton>
              </template>
            </ZPopconfirm>
          </div>
        </template>

        <template #empty>
          <ZEmpty
            :title="t('mailboxes.emptyTitle')"
            :description="t('mailboxes.emptyDescription')"
            :icon="Mail"
            surface="none"
          >
            <template #action>
              <ZButton
                type="primary"
                :icon="Plus"
                :disabled="!appStore.desktopRuntime"
                @click="openCreateDialog"
              >
                {{ t('mailboxes.add') }}
              </ZButton>
            </template>
          </ZEmpty>
        </template>
      </ZTable>
    </ZCard>

    <ZDialog
      v-model="dialogVisible"
      :title="isEditing ? t('mailboxes.editTitle') : t('mailboxes.createTitle')"
      :description="t('mailboxes.dialogDescription')"
      width="540px"
    >
      <ZForm :model="form" label-position="top">
        <ZAlert
          v-if="formError"
          type="error"
          :title="formError"
          show-icon
          :closable="false"
          class="vc-form-alert"
        />

        <ZAlert
          v-if="formTestSuccess"
          type="success"
          :title="formTestSuccess"
          show-icon
          :closable="false"
          class="vc-form-alert"
        />

        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem :label="t('mailboxes.fieldEmail')" required>
              <ZInput
                v-model="form.emailAddress"
                :placeholder="t('mailboxes.fieldEmailPlaceholder')"
                @blur="handleEmailBlur"
              />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem :label="t('mailboxes.fieldName')">
              <ZInput
                v-model="form.name"
                :placeholder="t('mailboxes.fieldNamePlaceholder')"
              />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZRow :gutter="12">
          <ZCol :span="16">
            <ZFormItem :label="t('mailboxes.fieldHost')" required>
              <ZInput
                v-model="form.imapHost"
                :placeholder="t('mailboxes.fieldHostPlaceholder')"
              />
            </ZFormItem>
          </ZCol>
          <ZCol :span="8">
            <ZFormItem :label="t('mailboxes.fieldPort')" required>
              <ZInputNumber v-model="form.imapPort" :min="1" :max="65535" style="width: 100%" />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem :label="t('mailboxes.fieldSecurity')" required>
              <ZSelect
                v-model="form.securityMode"
                :options="securityOptions"
                @change="value => handleSecurityChange(value as EmailSecurityMode)"
              />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem :label="t('mailboxes.fieldUsername')">
              <ZInput
                v-model="form.username"
                :placeholder="t('mailboxes.fieldUsernamePlaceholder')"
              />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZFormItem
          :label="t('mailboxes.fieldPassword')"
          :description="isEditing ? t('mailboxes.fieldPasswordEditHint') : undefined"
          :required="!isEditing"
        >
          <ZInput
            v-model="form.password"
            type="password"
            show-password
            :placeholder="t('mailboxes.fieldPasswordPlaceholder')"
          />
        </ZFormItem>

        <ZFormItem :label="t('mailboxes.fieldProxyMode')">
          <ZSelect
            v-model="form.proxyMode"
            :options="proxyOptions"
          />
        </ZFormItem>

        <ZRow v-if="usesProxy" :gutter="12">
          <ZCol :span="16">
            <ZFormItem :label="t('mailboxes.fieldProxyHost')" required>
              <ZInput
                v-model="form.proxyHost"
                :placeholder="t('mailboxes.fieldProxyHostPlaceholder')"
              />
            </ZFormItem>
          </ZCol>
          <ZCol :span="8">
            <ZFormItem :label="t('mailboxes.fieldProxyPort')" required>
              <ZInputNumber v-model="form.proxyPort" :min="1" :max="65535" style="width: 100%" />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZFormItem>
          <ZSwitch v-model="form.enabled" :label="t('mailboxes.fieldEnabled')" />
        </ZFormItem>
      </ZForm>

      <template #footer>
        <ZSpace :size="8">
          <ZButton
            :icon="Activity"
            :loading="testingForm"
            @click="handleTestFormConnection"
          >
            {{ t('mailboxes.testConnection') }}
          </ZButton>
          <ZButton @click="dialogVisible = false">
            {{ t('common.cancel') }}
          </ZButton>
          <ZButton type="primary" :loading="mailboxStore.saving" @click="handleSubmit">
            {{ t('common.save') }}
          </ZButton>
        </ZSpace>
      </template>
    </ZDialog>
  </section>
</template>
