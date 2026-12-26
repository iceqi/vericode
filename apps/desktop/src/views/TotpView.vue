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
  ZProgress,
  ZRow,
  ZSelect,
  ZSpace,
  ZTag,
} from '@codex-proxy/ui'
import { Check, Clock, Copy, KeyRound, Pencil, Plus, RefreshCw, Search, Trash2 } from '@lucide/vue'
import { computed, onMounted, onUnmounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { normalizeAppError } from '@/services/errors'
import type { TotpAccount, TotpAlgorithm } from '@/services/ipc'
import { notification } from '@/services/notification'
import { useAppStore } from '@/stores/app'
import {
  formatTotpCode,
  parseClientOtpAuthUri,
  totpPercentFor,
  totpRemainingFor,
  useTotpStore,
} from '@/stores/totp'

const { t } = useI18n()
const appStore = useAppStore()
const totpStore = useTotpStore()

const searchQuery = ref('')
const dialogVisible = ref(false)
const editingId = ref<string | null>(null)
const formError = ref<string | null>(null)
const copiedFlashId = ref<string | null>(null)

const form = reactive({
  name: '',
  issuer: '',
  accountName: '',
  secret: '',
  digits: 6,
  periodSecs: 30,
  algorithm: 'SHA1' as TotpAlgorithm,
})

const isEditing = computed(() => editingId.value !== null)

const filteredAccounts = computed(() => {
  const kw = searchQuery.value.trim().toLowerCase()
  if (!kw) {
    return totpStore.accounts
  }
  return totpStore.accounts.filter(item =>
    item.name.toLowerCase().includes(kw)
    || item.issuer.toLowerCase().includes(kw)
    || item.accountName.toLowerCase().includes(kw),
  )
})

const digitsOptions = computed(() => [
  { label: t('totp.digits6'), value: 6 },
  { label: t('totp.digits8'), value: 8 },
])

const algorithmOptions = [
  { label: 'SHA1', value: 'SHA1' as TotpAlgorithm },
  { label: 'SHA256', value: 'SHA256' as TotpAlgorithm },
  { label: 'SHA512', value: 'SHA512' as TotpAlgorithm },
]

function resetForm(): void {
  editingId.value = null
  formError.value = null
  form.name = ''
  form.issuer = ''
  form.accountName = ''
  form.secret = ''
  form.digits = 6
  form.periodSecs = 30
  form.algorithm = 'SHA1'
}

function openCreateDialog(): void {
  resetForm()
  dialogVisible.value = true
}

function openEditDialog(account: TotpAccount): void {
  editingId.value = account.id
  formError.value = null
  form.name = account.name
  form.issuer = account.issuer
  form.accountName = account.accountName
  form.secret = ''
  form.digits = account.digits
  form.periodSecs = account.periodSecs
  form.algorithm = account.algorithm
  dialogVisible.value = true
}

function handleSecretInput(value: string): void {
  form.secret = value
  const parsed = parseClientOtpAuthUri(value)
  if (parsed) {
    if (!form.name.trim()) {
      form.name = parsed.name
    }
    if (!form.issuer.trim()) {
      form.issuer = parsed.issuer
    }
    if (!form.accountName.trim()) {
      form.accountName = parsed.accountName
    }
    form.digits = parsed.digits
    form.periodSecs = parsed.periodSecs
    form.algorithm = parsed.algorithm
  }
}

async function handleSubmit(): Promise<void> {
  formError.value = null
  const secretRaw = form.secret.trim()
  const parsedUri = secretRaw ? parseClientOtpAuthUri(secretRaw) : null
  const name = form.name.trim() || parsedUri?.name || ''

  if (!name) {
    formError.value = t('totp.validationNameRequired')
    return
  }
  if (!isEditing.value && !secretRaw) {
    formError.value = t('totp.validationSecretRequired')
    return
  }

  try {
    if (editingId.value) {
      const updated = await totpStore.updateAccount({
        id: editingId.value,
        name,
        issuer: form.issuer.trim(),
        accountName: form.accountName.trim(),
        secret: secretRaw || undefined,
        digits: form.digits,
        periodSecs: form.periodSecs,
        algorithm: form.algorithm,
      })
      notification.success({
        title: t('totp.title'),
        message: t('totp.updatedSuccess', { name: updated.name }),
      })
    }
    else {
      const created = await totpStore.createAccount({
        name,
        issuer: form.issuer.trim(),
        accountName: form.accountName.trim(),
        secret: secretRaw,
        digits: form.digits,
        periodSecs: form.periodSecs,
        algorithm: form.algorithm,
      })
      notification.success({
        title: t('totp.title'),
        message: t('totp.createdSuccess', { name: created.name }),
      })
    }
    dialogVisible.value = false
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    formError.value = `[${appError.code}] ${appError.message}`
  }
}

async function handleCopy(account: TotpAccount): Promise<void> {
  try {
    await totpStore.copyCode(account)
    copiedFlashId.value = account.id
    notification.success({
      title: account.name,
      message: t('totp.copiedToast'),
    })
    setTimeout(() => {
      if (copiedFlashId.value === account.id) {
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

async function handleDelete(account: TotpAccount): Promise<void> {
  try {
    await totpStore.removeAccount(account.id)
    notification.success({
      title: t('totp.title'),
      message: t('totp.deletedSuccess', { name: account.name }),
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
  totpStore.startClock()
  void totpStore.fetchAccounts()
})

onUnmounted(() => {
  totpStore.stopClock()
})
</script>

<template>
  <section class="vc-page">
    <ZPageHeader :title="t('totp.title')" :description="t('totp.description')">
      <template #actions>
        <ZSpace :size="8" wrap>
          <ZInput
            v-if="totpStore.accounts.length > 0"
            v-model="searchQuery"
            size="small"
            :prefix-icon="Search"
            :placeholder="t('totp.searchPlaceholder')"
            clearable
            style="width: 200px"
          />
          <ZButton
            size="small"
            :icon="RefreshCw"
            :loading="totpStore.loading"
            @click="totpStore.fetchAccounts()"
          >
            {{ t('common.refresh') }}
          </ZButton>
          <ZButton
            type="primary"
            size="small"
            :icon="Plus"
            :disabled="!appStore.desktopRuntime"
            @click="openCreateDialog"
          >
            {{ t('totp.add') }}
          </ZButton>
        </ZSpace>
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
      v-else-if="totpStore.lastError"
      type="error"
      :title="totpStore.lastError.code"
      :description="totpStore.lastError.message"
      show-icon
      :closable="false"
    />

    <div v-if="filteredAccounts.length > 0" class="vc-grid">
      <ZCard
        v-for="item in filteredAccounts"
        :key="item.id"
        :header="item.name"
        :description="[item.issuer, item.accountName].filter(Boolean).join(' · ') || undefined"
      >
        <template #actions>
          <ZSpace :size="6">
            <ZTag
              :type="item.hasSecret ? 'success' : 'danger'"
              size="small"
              effect="light"
              round
            >
              {{ item.hasSecret ? t('totp.secretProtected') : t('totp.secretMissing') }}
            </ZTag>
            <ZTag size="small" effect="light" round>
              {{ item.algorithm }}
            </ZTag>
          </ZSpace>
        </template>

        <div class="vc-otp-hero">
          <div class="vc-otp-hero__main">
            <div class="vc-otp-hero__code">
              {{ formatTotpCode(item.currentCode) }}
            </div>
            <span class="vc-otp-countdown">
              <Clock :size="14" aria-hidden="true" />
              {{
                t('totp.remainingSecs', {
                  secs: totpRemainingFor(item.periodSecs, totpStore.nowMs),
                })
              }}
            </span>
          </div>

          <ZSpace :size="6">
            <ZButton
              type="primary"
              size="small"
              :disabled="!item.currentCode"
              :icon="copiedFlashId === item.id ? Check : Copy"
              @click="handleCopy(item)"
            >
              {{ copiedFlashId === item.id ? t('otp.copied') : t('otp.copyCode') }}
            </ZButton>
          </ZSpace>
        </div>

        <div class="vc-otp-hero__progress">
          <ZProgress
            :percentage="totpPercentFor(item.periodSecs, totpStore.nowMs)"
            :status="totpRemainingFor(item.periodSecs, totpStore.nowMs) <= 5 ? 'warning' : undefined"
            :stroke-width="6"
            :show-text="false"
          />
        </div>

        <template #footer>
          <div class="vc-setting-row">
            <span class="vc-mono">
              {{ item.digits === 8 ? t('totp.digits8') : t('totp.digits6') }} · {{ item.periodSecs }}s
            </span>
            <ZSpace :size="4">
              <ZButton size="small" text :icon="Pencil" @click="openEditDialog(item)">
                {{ t('common.edit') }}
              </ZButton>
              <ZPopconfirm
                :title="t('totp.deleteConfirm')"
                confirm-button-type="danger"
                @confirm="handleDelete(item)"
              >
                <template #reference>
                  <ZButton size="small" text type="danger" :icon="Trash2">
                    {{ t('common.delete') }}
                  </ZButton>
                </template>
              </ZPopconfirm>
            </ZSpace>
          </div>
        </template>
      </ZCard>
    </div>

    <ZCard v-else>
      <ZEmpty
        :title="t('totp.emptyTitle')"
        :description="t('totp.emptyDescription')"
        :icon="KeyRound"
        surface="subtle"
      >
        <template #action>
          <ZButton
            type="primary"
            :icon="Plus"
            :disabled="!appStore.desktopRuntime"
            @click="openCreateDialog"
          >
            {{ t('totp.add') }}
          </ZButton>
        </template>
      </ZEmpty>
    </ZCard>

    <ZDialog
      v-model="dialogVisible"
      :title="isEditing ? t('totp.editTitle') : t('totp.createTitle')"
      :description="t('totp.dialogDescription')"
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

        <ZFormItem
          :label="t('totp.fieldSecret')"
          :description="isEditing ? t('totp.fieldSecretEditHint') : t('totp.fieldSecretHint')"
          :required="!isEditing"
        >
          <ZInput
            :model-value="form.secret"
            type="password"
            show-password
            :placeholder="t('totp.fieldSecretPlaceholder')"
            @update:model-value="v => handleSecretInput(String(v ?? ''))"
          />
        </ZFormItem>

        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem :label="t('totp.fieldName')" required>
              <ZInput v-model="form.name" :placeholder="t('totp.fieldNamePlaceholder')" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem :label="t('totp.fieldIssuer')">
              <ZInput v-model="form.issuer" :placeholder="t('totp.fieldIssuerPlaceholder')" />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZFormItem :label="t('totp.fieldAccountName')">
          <ZInput v-model="form.accountName" :placeholder="t('totp.fieldAccountNamePlaceholder')" />
        </ZFormItem>

        <ZRow :gutter="12">
          <ZCol :span="8">
            <ZFormItem :label="t('totp.fieldDigits')">
              <ZSelect v-model="form.digits" :options="digitsOptions" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="8">
            <ZFormItem :label="t('totp.fieldPeriod')">
              <ZInputNumber v-model="form.periodSecs" :min="10" :max="120" style="width: 100%" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="8">
            <ZFormItem :label="t('totp.fieldAlgorithm')">
              <ZSelect v-model="form.algorithm" :options="algorithmOptions" />
            </ZFormItem>
          </ZCol>
        </ZRow>
      </ZForm>

      <template #footer>
        <ZSpace :size="8">
          <ZButton @click="dialogVisible = false">
            {{ t('common.cancel') }}
          </ZButton>
          <ZButton type="primary" :loading="totpStore.saving" @click="handleSubmit">
            {{ t('common.save') }}
          </ZButton>
        </ZSpace>
      </template>
    </ZDialog>
  </section>
</template>
