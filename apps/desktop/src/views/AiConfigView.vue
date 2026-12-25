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
  type TableColumn,
} from '@codex-proxy/ui'
import { Activity, Cpu, Pencil, Plus, RefreshCw, Trash2 } from '@lucide/vue'
import { computed, onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { normalizeAppError } from '@/services/errors'
import type { AiLearningLogEntry, AiProvider, AiProviderKind } from '@/services/ipc'
import { notification } from '@/services/notification'
import { useAiStore } from '@/stores/ai'
import { useAppStore } from '@/stores/app'

const { t } = useI18n()
const appStore = useAppStore()
const aiStore = useAiStore()

const dialogVisible = ref(false)
const editingId = ref<string | null>(null)
const formError = ref<string | null>(null)
const formTestSuccess = ref<string | null>(null)
const testingForm = ref(false)
const testingIds = ref<Record<string, boolean>>({})

const form = reactive({
  name: '',
  kind: 'open_ai_compatible' as AiProviderKind,
  baseUrl: 'https://api.openai.com/v1',
  apiKey: '',
  model: 'gpt-4o-mini',
  timeoutSecs: 30,
  maxRetries: 2,
  enabled: true,
  autoLearn: true,
  autoEnableRule: true,
})

const isEditing = computed(() => editingId.value !== null)

const kindOptions = computed(() => [
  { label: t('ai.kindOpenAi'), value: 'open_ai_compatible' as AiProviderKind },
  { label: t('ai.kindOllama'), value: 'ollama' as AiProviderKind },
])

const providerColumns = computed<TableColumn<AiProvider>[]>(() => [
  { key: 'provider', label: t('ai.colProvider'), kind: 'identity', minWidth: 180 },
  { key: 'kind', label: t('ai.colKind'), kind: 'status', width: 132 },
  { key: 'model', label: t('ai.colModel'), kind: 'mono', minWidth: 140 },
  { key: 'flags', label: t('ai.colFlags'), kind: 'status', minWidth: 180 },
  { key: 'apiKey', label: t('ai.colKey'), kind: 'status', width: 120 },
  { key: 'actions', label: t('ai.colActions'), kind: 'actions', width: 276, minWidth: 276, align: 'right' },
])

const logColumns = computed<TableColumn<AiLearningLogEntry>[]>(() => [
  { key: 'senderSummary', label: t('rules.colSource'), kind: 'mono', minWidth: 180 },
  { key: 'status', label: t('rules.colStatus'), kind: 'status', width: 140 },
  { key: 'latencyMs', label: 'Latency', kind: 'numeric', width: 100 },
  { key: 'createdAt', label: 'UTC', kind: 'datetime', minWidth: 170 },
])

function formatPercent(ratio: number | undefined): string {
  if (ratio === undefined || Number.isNaN(ratio)) {
    return '0%'
  }
  return `${Math.round(ratio * 100)}%`
}

function resetForm(): void {
  editingId.value = null
  formError.value = null
  formTestSuccess.value = null
  form.name = ''
  form.kind = 'open_ai_compatible'
  form.baseUrl = 'https://api.openai.com/v1'
  form.apiKey = ''
  form.model = 'gpt-4o-mini'
  form.timeoutSecs = 30
  form.maxRetries = 2
  form.enabled = true
  form.autoLearn = true
  form.autoEnableRule = true
}

function openCreateDialog(): void {
  resetForm()
  dialogVisible.value = true
}

function openEditDialog(provider: AiProvider): void {
  editingId.value = provider.id
  formError.value = null
  formTestSuccess.value = null
  form.name = provider.name
  form.kind = provider.kind
  form.baseUrl = provider.baseUrl
  form.apiKey = ''
  form.model = provider.model
  form.timeoutSecs = provider.timeoutSecs
  form.maxRetries = provider.maxRetries
  form.enabled = provider.enabled
  form.autoLearn = provider.autoLearn
  form.autoEnableRule = provider.autoEnableRule
  dialogVisible.value = true
}

function handleKindChange(kind: AiProviderKind): void {
  if (kind === 'ollama' && form.baseUrl === 'https://api.openai.com/v1') {
    form.baseUrl = 'http://127.0.0.1:11434'
    if (form.model === 'gpt-4o-mini') {
      form.model = 'qwen2.5:7b'
    }
  }
  else if (kind === 'open_ai_compatible' && form.baseUrl === 'http://127.0.0.1:11434') {
    form.baseUrl = 'https://api.openai.com/v1'
    if (form.model === 'qwen2.5:7b') {
      form.model = 'gpt-4o-mini'
    }
  }
}

async function handleSubmit(): Promise<void> {
  formError.value = null
  if (!form.name.trim() || !form.baseUrl.trim() || !form.model.trim()) {
    formError.value = t('ai.validationRequired')
    return
  }

  try {
    if (editingId.value) {
      const updated = await aiStore.updateProvider({
        id: editingId.value,
        name: form.name.trim(),
        kind: form.kind,
        baseUrl: form.baseUrl.trim(),
        apiKey: form.apiKey.trim() ? form.apiKey.trim() : undefined,
        model: form.model.trim(),
        timeoutSecs: form.timeoutSecs,
        maxRetries: form.maxRetries,
        enabled: form.enabled,
        autoLearn: form.autoLearn,
        autoEnableRule: form.autoEnableRule,
      })
      notification.success({
        title: t('ai.title'),
        message: t('ai.updatedSuccess', { name: updated.name }),
      })
    }
    else {
      const created = await aiStore.createProvider({
        name: form.name.trim(),
        kind: form.kind,
        baseUrl: form.baseUrl.trim(),
        apiKey: form.apiKey.trim() ? form.apiKey.trim() : undefined,
        model: form.model.trim(),
        timeoutSecs: form.timeoutSecs,
        maxRetries: form.maxRetries,
        enabled: form.enabled,
        autoLearn: form.autoLearn,
        autoEnableRule: form.autoEnableRule,
      })
      notification.success({
        title: t('ai.title'),
        message: t('ai.createdSuccess', { name: created.name }),
      })
    }
    dialogVisible.value = false
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    formError.value = `[${appError.code}] ${appError.message}`
  }
}

async function handleTestForm(): Promise<void> {
  formError.value = null
  formTestSuccess.value = null
  testingForm.value = true
  try {
    const res = await aiStore.testConnection({
      providerId: editingId.value ?? undefined,
      kind: form.kind,
      baseUrl: form.baseUrl.trim(),
      apiKey: form.apiKey.trim() ? form.apiKey.trim() : undefined,
      model: form.model.trim(),
      timeoutSecs: form.timeoutSecs,
    })
    formTestSuccess.value = res.message
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    formError.value = `[${appError.code}] ${appError.message}`
  }
  finally {
    testingForm.value = false
  }
}

async function handleTestRow(provider: AiProvider): Promise<void> {
  testingIds.value = { ...testingIds.value, [provider.id]: true }
  try {
    const res = await aiStore.testConnection({ providerId: provider.id })
    notification.success({
      title: provider.name,
      message: res.message,
    })
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    notification.error({
      title: provider.name,
      message: `[${appError.code}] ${appError.message}`,
    })
  }
  finally {
    const next = { ...testingIds.value }
    delete next[provider.id]
    testingIds.value = next
  }
}

async function handleDelete(provider: AiProvider): Promise<void> {
  try {
    await aiStore.removeProvider(provider.id)
    notification.success({
      title: t('ai.title'),
      message: t('ai.deletedSuccess', { name: provider.name }),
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

function logStatusTagType(status: string): 'success' | 'warning' | 'danger' | 'info' {
  if (status === 'auto_enabled') {
    return 'success'
  }
  if (status === 'pending_review') {
    return 'warning'
  }
  if (status === 'error' || status === 'validation_failed') {
    return 'danger'
  }
  return 'info'
}

onMounted(() => {
  void aiStore.fetchAll()
})
</script>

<template>
  <section class="vc-page">
    <ZPageHeader :title="t('ai.title')" :description="t('ai.description')">
      <template #actions>
        <ZButton :icon="RefreshCw" :loading="aiStore.loading" @click="aiStore.fetchAll()">
          {{ t('common.refresh') }}
        </ZButton>
        <ZButton
          type="primary"
          :icon="Plus"
          :disabled="!appStore.desktopRuntime"
          @click="openCreateDialog"
        >
          {{ t('ai.add') }}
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

    <div class="vc-kpi-grid">
      <ZCard padding="compact">
        <div class="vc-kpi-label">{{ t('ai.statLocalHitRate') }}</div>
        <div class="vc-kpi-value">{{ formatPercent(aiStore.stats?.localHitRate) }}</div>
      </ZCard>
      <ZCard padding="compact">
        <div class="vc-kpi-label">{{ t('ai.statLocalHits') }}</div>
        <div class="vc-kpi-value">{{ aiStore.stats?.localRuleHits ?? 0 }}</div>
      </ZCard>
      <ZCard padding="compact">
        <div class="vc-kpi-label">{{ t('ai.statAiCalls') }}</div>
        <div class="vc-kpi-value">{{ aiStore.stats?.totalAiCalls ?? 0 }}</div>
      </ZCard>
      <ZCard padding="compact">
        <div class="vc-kpi-label">{{ t('ai.statAiSuccessRate') }}</div>
        <div class="vc-kpi-value">{{ formatPercent(aiStore.stats?.aiSuccessRate) }}</div>
      </ZCard>
      <ZCard padding="compact">
        <div class="vc-kpi-label">{{ t('ai.statValidationFailed') }}</div>
        <div class="vc-kpi-value">{{ aiStore.stats?.rulesValidationFailed ?? 0 }}</div>
      </ZCard>
    </div>

    <ZCard padding="none">
      <ZTable
        :columns="providerColumns"
        :data="aiStore.providers"
        row-key="id"
        :loading="aiStore.loading"
      >
        <template #provider="{ row }">
          <div class="vc-cell-stack">
            <span class="vc-module-name">{{ row.name }}</span>
            <span class="vc-mono">{{ row.baseUrl }}</span>
          </div>
        </template>

        <template #kind="{ row }">
          <ZTag size="small" effect="light" round>
            {{ row.kind === 'ollama' ? t('ai.kindOllama') : t('ai.kindOpenAi') }}
          </ZTag>
        </template>

        <template #model="{ row }">
          <span class="vc-mono">{{ row.model }}</span>
        </template>

        <template #flags="{ row }">
          <div class="vc-tag-group">
            <ZTag :type="row.enabled ? 'success' : 'default'" size="small" effect="light" round>
              {{ row.enabled ? t('ai.flagEnabled') : t('ai.flagDisabled') }}
            </ZTag>
            <ZTag v-if="row.autoLearn" type="primary" size="small" effect="light" round>
              {{ t('ai.flagAutoLearn') }}
            </ZTag>
            <ZTag v-if="row.autoEnableRule" type="info" size="small" effect="light" round>
              {{ t('ai.flagAutoEnable') }}
            </ZTag>
          </div>
        </template>

        <template #apiKey="{ row }">
          <ZTag :type="row.hasApiKey ? 'success' : 'default'" size="small" effect="light" round>
            {{ row.hasApiKey ? t('ai.keyProtected') : t('ai.keyNone') }}
          </ZTag>
        </template>

        <template #actions="{ row }">
          <div class="vc-row-actions">
            <ZButton
              size="small"
              text
              :icon="Activity"
              :loading="Boolean(testingIds[row.id])"
              @click="handleTestRow(row)"
            >
              {{ t('ai.testConnection') }}
            </ZButton>
            <ZButton size="small" text :icon="Pencil" @click="openEditDialog(row)">
              {{ t('common.edit') }}
            </ZButton>
            <ZPopconfirm
              :title="t('ai.deleteConfirm')"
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
            :title="t('ai.emptyTitle')"
            :description="t('ai.emptyDescription')"
            :icon="Cpu"
            surface="none"
          >
            <template #action>
              <ZButton
                type="primary"
                :icon="Plus"
                :disabled="!appStore.desktopRuntime"
                @click="openCreateDialog"
              >
                {{ t('ai.add') }}
              </ZButton>
            </template>
          </ZEmpty>
        </template>
      </ZTable>
    </ZCard>

    <ZCard :header="t('ai.logsTitle')" :description="t('ai.logsDescription')">
      <ZTable :columns="logColumns" :data="aiStore.logs" row-key="id">
        <template #status="{ row }">
          <ZTag :type="logStatusTagType(row.status)" size="small" effect="light" round>
            {{ row.status }}
          </ZTag>
        </template>
        <template #latencyMs="{ row }">
          <span class="vc-mono">{{ row.latencyMs != null ? `${row.latencyMs} ms` : '—' }}</span>
        </template>
        <template #empty>
          <ZEmpty :title="t('ai.logsEmpty')" size="small" surface="none" />
        </template>
      </ZTable>
    </ZCard>

    <ZDialog
      v-model="dialogVisible"
      :title="isEditing ? t('ai.editTitle') : t('ai.createTitle')"
      :description="t('ai.dialogDescription')"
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
            <ZFormItem :label="t('ai.fieldName')" required>
              <ZInput v-model="form.name" :placeholder="t('ai.fieldNamePlaceholder')" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem :label="t('ai.fieldKind')" required>
              <ZSelect
                v-model="form.kind"
                :options="kindOptions"
                @change="v => handleKindChange(v as AiProviderKind)"
              />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZFormItem :label="t('ai.fieldBaseUrl')" required>
          <ZInput
            v-model="form.baseUrl"
            :placeholder="form.kind === 'ollama' ? t('ai.fieldBaseUrlOllama') : t('ai.fieldBaseUrlOpenAi')"
          />
        </ZFormItem>

        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem :label="t('ai.fieldModel')" required>
              <ZInput v-model="form.model" :placeholder="t('ai.fieldModelPlaceholder')" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem
              :label="t('ai.fieldApiKey')"
              :description="isEditing ? t('ai.fieldApiKeyEditHint') : undefined"
            >
              <ZInput
                v-model="form.apiKey"
                type="password"
                show-password
                :placeholder="t('ai.fieldApiKeyPlaceholder')"
              />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem :label="t('ai.fieldTimeout')">
              <ZInputNumber v-model="form.timeoutSecs" :min="5" :max="180" style="width: 100%" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem :label="t('ai.fieldRetries')">
              <ZInputNumber v-model="form.maxRetries" :min="0" :max="5" style="width: 100%" />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZFormItem>
          <ZSpace direction="vertical" alignment="flex-start" :size="10">
            <ZSwitch v-model="form.enabled" :label="t('ai.fieldEnabled')" />
            <ZSwitch v-model="form.autoLearn" :label="t('ai.fieldAutoLearn')" />
            <ZSwitch v-model="form.autoEnableRule" :label="t('ai.fieldAutoEnable')" />
          </ZSpace>
        </ZFormItem>
      </ZForm>

      <template #footer>
        <ZSpace :size="8">
          <ZButton :icon="Activity" :loading="testingForm" @click="handleTestForm">
            {{ t('ai.testConnection') }}
          </ZButton>
          <ZButton @click="dialogVisible = false">
            {{ t('common.cancel') }}
          </ZButton>
          <ZButton type="primary" :loading="aiStore.saving" @click="handleSubmit">
            {{ t('common.save') }}
          </ZButton>
        </ZSpace>
      </template>
    </ZDialog>
  </section>
</template>
