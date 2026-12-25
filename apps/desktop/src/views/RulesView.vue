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
  ZTable,
  ZTag,
  ZTextarea,
  type TableColumn,
} from '@codex-proxy/ui'
import {
  Activity,
  BookOpen,
  Cpu,
  Pencil,
  Plus,
  RefreshCw,
  Trash2,
} from '@lucide/vue'
import { computed, onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { normalizeAppError } from '@/services/errors'
import type {
  CodeType,
  LearnRuleOutcome,
  ParsingRuleSummary,
  RuleStatus,
  RuleVerificationReport,
} from '@/services/ipc'
import { notification } from '@/services/notification'
import { useAppStore } from '@/stores/app'
import { useRulesStore } from '@/stores/rules'

const { t } = useI18n()
const appStore = useAppStore()
const rulesStore = useRulesStore()

const editorVisible = ref(false)
const editingRuleId = ref<string | null>(null)
const formError = ref<string | null>(null)

const testVisible = ref(false)
const testingRule = ref<ParsingRuleSummary | null>(null)
const testingBusy = ref(false)
const testReport = ref<RuleVerificationReport | null>(null)
const testError = ref<string | null>(null)

const learnVisible = ref(false)
const learningBusy = ref(false)
const learnOutcome = ref<LearnRuleOutcome | null>(null)
const learnError = ref<string | null>(null)

const versionsVisible = ref(false)
const versionsRule = ref<ParsingRuleSummary | null>(null)

const ruleForm = reactive({
  ruleName: '',
  sourceLabel: '',
  senderPattern: '',
  subjectPattern: '',
  bodyAnchorsText: '',
  extractPattern: '',
  captureGroup: 1,
  codeType: 'alphanumeric' as CodeType,
  codeLength: 0,
  expiresMinutes: 5,
  status: 'enabled' as RuleStatus,
})

const sampleForm = reactive({
  sender: 'security@example.com',
  subject: '登录验证码',
  body: '尊敬的用户，您本次验证码为：583921，5分钟内有效。',
})

const columns = computed<TableColumn<ParsingRuleSummary>[]>(() => [
  { key: 'ruleName', label: t('rules.colName'), kind: 'identity', minWidth: 160 },
  { key: 'sourceLabel', label: t('rules.colSource'), kind: 'mono', minWidth: 160 },
  { key: 'status', label: t('rules.colStatus'), kind: 'status', width: 108 },
  { key: 'currentVersion', label: t('rules.colVersion'), kind: 'mono', width: 92 },
  { key: 'metrics', label: t('rules.colMetrics'), kind: 'mono', width: 140 },
  { key: 'lastHitAt', label: t('rules.colLastHit'), kind: 'datetime', minWidth: 148 },
  { key: 'actions', label: t('rules.colActions'), kind: 'actions', width: 336, minWidth: 336, align: 'right' },
])

const codeTypeOptions = computed(() => [
  { label: t('rules.codeTypeNumeric'), value: 'numeric' as CodeType },
  { label: t('rules.codeTypeAlnum'), value: 'alphanumeric' as CodeType },
])

const statusOptions = computed(() => [
  { label: t('rules.statusEnabled'), value: 'enabled' as RuleStatus },
  { label: t('rules.statusPending'), value: 'pending_review' as RuleStatus },
  { label: t('rules.statusDisabled'), value: 'disabled' as RuleStatus },
])

function statusTagType(status: RuleStatus): 'success' | 'warning' | 'default' {
  if (status === 'enabled') {
    return 'success'
  }
  if (status === 'pending_review') {
    return 'warning'
  }
  return 'default'
}

function statusLabel(status: RuleStatus): string {
  if (status === 'enabled') {
    return t('rules.statusEnabled')
  }
  if (status === 'pending_review') {
    return t('rules.statusPending')
  }
  return t('rules.statusDisabled')
}

function openCreateDialog(): void {
  editingRuleId.value = null
  formError.value = null
  ruleForm.ruleName = ''
  ruleForm.sourceLabel = ''
  ruleForm.senderPattern = ''
  ruleForm.subjectPattern = ''
  ruleForm.bodyAnchorsText = ''
  ruleForm.extractPattern = ''
  ruleForm.captureGroup = 1
  ruleForm.codeType = 'alphanumeric'
  ruleForm.codeLength = 0
  ruleForm.expiresMinutes = 5
  ruleForm.status = 'enabled'
  editorVisible.value = true
}

function openEditDialog(rule: ParsingRuleSummary): void {
  editingRuleId.value = rule.id
  formError.value = null
  ruleForm.ruleName = rule.ruleName
  ruleForm.sourceLabel = rule.sourceLabel
  ruleForm.senderPattern = rule.matchCond.sender_pattern ?? ''
  ruleForm.subjectPattern = rule.matchCond.subject_pattern ?? ''
  ruleForm.bodyAnchorsText = rule.matchCond.body_anchors.join('\n')
  ruleForm.extractPattern = rule.extract.pattern
  ruleForm.captureGroup = rule.extract.capture_group
  ruleForm.codeType = rule.extract.code_type
  ruleForm.codeLength = rule.extract.code_length ?? 0
  ruleForm.expiresMinutes = rule.expiresMinutes ?? 10
  ruleForm.status = rule.status
  editorVisible.value = true
}

async function handleSaveRule(): Promise<void> {
  formError.value = null
  if (
    !ruleForm.ruleName.trim()
    || !ruleForm.sourceLabel.trim()
    || !ruleForm.extractPattern.trim()
  ) {
    formError.value = t('rules.validationRequired')
    return
  }

  const anchors = ruleForm.bodyAnchorsText
    .split('\n')
    .map(line => line.trim())
    .filter(Boolean)

  try {
    const saved = await rulesStore.saveRule({
      id: editingRuleId.value ?? undefined,
      ruleName: ruleForm.ruleName.trim(),
      sourceLabel: ruleForm.sourceLabel.trim(),
      status: ruleForm.status,
      matchCond: {
        sender_pattern: ruleForm.senderPattern.trim() || null,
        subject_pattern: ruleForm.subjectPattern.trim() || null,
        body_anchors: anchors,
      },
      extract: {
        pattern: ruleForm.extractPattern.trim(),
        capture_group: ruleForm.captureGroup,
        code_type: ruleForm.codeType,
        code_length: ruleForm.codeLength > 0 ? ruleForm.codeLength : null,
      },
      expiresMinutes: ruleForm.expiresMinutes > 0 ? ruleForm.expiresMinutes : null,
      confidence: 0.95,
      createdSource: 'manual',
    })
    notification.success({
      title: t('rules.title'),
      message: t('rules.savedSuccess', { name: saved.ruleName, version: saved.currentVersion }),
    })
    editorVisible.value = false
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    formError.value = `[${appError.code}] ${appError.message}`
  }
}

async function handleToggleStatus(rule: ParsingRuleSummary): Promise<void> {
  const nextStatus: RuleStatus = rule.status === 'enabled' ? 'disabled' : 'enabled'
  try {
    await rulesStore.setStatus(rule.id, nextStatus)
    notification.info({
      title: rule.ruleName,
      message: t('rules.statusUpdated'),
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

function openTestDialog(rule: ParsingRuleSummary): void {
  testingRule.value = rule
  testReport.value = null
  testError.value = null
  sampleForm.sender = rule.sourceLabel || sampleForm.sender
  testVisible.value = true
}

async function handleRunTest(): Promise<void> {
  if (!testingRule.value) {
    return
  }
  testingBusy.value = true
  testError.value = null
  testReport.value = null
  try {
    testReport.value = await rulesStore.testRule({
      ruleId: testingRule.value.id,
      sender: sampleForm.sender,
      subject: sampleForm.subject,
      body: sampleForm.body,
    })
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    testError.value = `[${appError.code}] ${appError.message}`
  }
  finally {
    testingBusy.value = false
  }
}

function openLearnDialog(): void {
  learnOutcome.value = null
  learnError.value = null
  learnVisible.value = true
}

async function handleRunLearn(): Promise<void> {
  learningBusy.value = true
  learnOutcome.value = null
  learnError.value = null
  try {
    learnOutcome.value = await rulesStore.learnFromSample({
      sender: sampleForm.sender,
      subject: sampleForm.subject,
      body: sampleForm.body,
    })
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    learnError.value = `[${appError.code}] ${appError.message}`
  }
  finally {
    learningBusy.value = false
  }
}

async function openVersionsDialog(rule: ParsingRuleSummary): Promise<void> {
  versionsRule.value = rule
  versionsVisible.value = true
  try {
    await rulesStore.fetchVersions(rule.id)
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    notification.error({
      title: t('errors.title'),
      message: `[${appError.code}] ${appError.message}`,
    })
  }
}

async function handleRollback(targetVersion: number): Promise<void> {
  if (!versionsRule.value) {
    return
  }
  try {
    const updated = await rulesStore.rollback(versionsRule.value.id, targetVersion)
    versionsRule.value = updated
    notification.success({
      title: updated.ruleName,
      message: t('rules.rolledBackSuccess', { version: targetVersion }),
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

async function handleDelete(rule: ParsingRuleSummary): Promise<void> {
  try {
    await rulesStore.removeRule(rule.id)
    notification.success({
      title: t('rules.title'),
      message: t('rules.deletedSuccess', { name: rule.ruleName }),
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
  void rulesStore.fetchRules()
})
</script>

<template>
  <section class="vc-page">
    <ZPageHeader :title="t('rules.title')" :description="t('rules.description')">
      <template #actions>
        <ZButton :icon="RefreshCw" :loading="rulesStore.loading" @click="rulesStore.fetchRules()">
          {{ t('common.refresh') }}
        </ZButton>
        <ZButton
          :icon="Cpu"
          :disabled="!appStore.desktopRuntime"
          @click="openLearnDialog"
        >
          {{ t('rules.learnSample') }}
        </ZButton>
        <ZButton
          type="primary"
          :icon="Plus"
          :disabled="!appStore.desktopRuntime"
          @click="openCreateDialog"
        >
          {{ t('rules.add') }}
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

    <ZCard padding="none">
      <ZTable
        :columns="columns"
        :data="rulesStore.rules"
        row-key="id"
        :loading="rulesStore.loading"
      >
        <template #ruleName="{ row }">
          <div class="vc-cell-stack">
            <span class="vc-module-name">{{ row.ruleName }}</span>
            <span class="vc-mono">{{ row.extract.pattern }}</span>
          </div>
        </template>

        <template #sourceLabel="{ row }">
          <span class="vc-mono">{{ row.sourceLabel }}</span>
        </template>

        <template #status="{ row }">
          <ZTag :type="statusTagType(row.status)" size="small" effect="light" round>
            {{ statusLabel(row.status) }}
          </ZTag>
        </template>

        <template #currentVersion="{ row }">
          <span class="vc-mono">v{{ row.currentVersion }}</span>
        </template>

        <template #metrics="{ row }">
          <span class="vc-mono">{{ row.hitCount }} / {{ row.failCount }} / {{ row.learnCount }}</span>
        </template>

        <template #lastHitAt="{ row }">
          <span class="vc-mono">{{ row.lastHitAt ?? '—' }}</span>
        </template>

        <template #actions="{ row }">
          <div class="vc-row-actions">
            <ZButton size="small" text @click="handleToggleStatus(row)">
              {{ row.status === 'enabled' ? t('rules.actionDisable') : t('rules.actionEnable') }}
            </ZButton>
            <ZButton size="small" text :icon="Activity" @click="openTestDialog(row)">
              {{ t('rules.actionTest') }}
            </ZButton>
            <ZButton size="small" text @click="openVersionsDialog(row)">
              {{ t('rules.actionVersions') }}
            </ZButton>
            <ZButton size="small" text :icon="Pencil" @click="openEditDialog(row)">
              {{ t('common.edit') }}
            </ZButton>
            <ZPopconfirm
              :title="t('rules.deleteConfirm')"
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
            :title="t('rules.emptyTitle')"
            :description="t('rules.emptyDescription')"
            :icon="BookOpen"
            surface="none"
          >
            <template #action>
              <ZButton
                type="primary"
                :icon="Plus"
                :disabled="!appStore.desktopRuntime"
                @click="openCreateDialog"
              >
                {{ t('rules.add') }}
              </ZButton>
            </template>
          </ZEmpty>
        </template>
      </ZTable>
    </ZCard>

    <ZDialog
      v-model="editorVisible"
      :title="editingRuleId ? t('rules.editTitle') : t('rules.createTitle')"
      :description="t('rules.dialogDescription')"
      width="560px"
    >
      <ZForm :model="ruleForm" label-position="top">
        <ZAlert
          v-if="formError"
          type="error"
          :title="formError"
          show-icon
          :closable="false"
          class="vc-form-alert"
        />

        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem :label="t('rules.fieldName')" required>
              <ZInput v-model="ruleForm.ruleName" :placeholder="t('rules.fieldNamePlaceholder')" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem :label="t('rules.fieldSourceLabel')" required>
              <ZInput v-model="ruleForm.sourceLabel" :placeholder="t('rules.fieldSourceLabelPlaceholder')" />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem :label="t('rules.fieldSenderPattern')">
              <ZInput v-model="ruleForm.senderPattern" placeholder="security@example\.com" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem :label="t('rules.fieldSubjectPattern')">
              <ZInput v-model="ruleForm.subjectPattern" placeholder="登录验证码" />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZFormItem :label="t('rules.fieldAnchors')">
          <ZTextarea v-model="ruleForm.bodyAnchorsText" :rows="2" placeholder="本次验证码为" />
        </ZFormItem>

        <ZFormItem :label="t('rules.fieldExtractPattern')" required>
          <ZInput v-model="ruleForm.extractPattern" placeholder="验证码为[:：]?\s*([A-Za-z0-9]{4,12})" />
        </ZFormItem>

        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem :label="t('rules.fieldCodeType')">
              <ZSelect v-model="ruleForm.codeType" :options="codeTypeOptions" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem :label="t('rules.fieldStatus')">
              <ZSelect v-model="ruleForm.status" :options="statusOptions" />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZRow :gutter="12">
          <ZCol :span="8">
            <ZFormItem :label="t('rules.fieldCaptureGroup')">
              <ZInputNumber v-model="ruleForm.captureGroup" :min="1" :max="9" style="width: 100%" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="8">
            <ZFormItem :label="t('rules.fieldCodeLength')">
              <ZInputNumber v-model="ruleForm.codeLength" :min="0" :max="12" style="width: 100%" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="8">
            <ZFormItem :label="t('rules.fieldExpires')">
              <ZInputNumber v-model="ruleForm.expiresMinutes" :min="1" :max="60" style="width: 100%" />
            </ZFormItem>
          </ZCol>
        </ZRow>
      </ZForm>

      <template #footer>
        <ZSpace :size="8">
          <ZButton @click="editorVisible = false">{{ t('common.cancel') }}</ZButton>
          <ZButton type="primary" :loading="rulesStore.saving" @click="handleSaveRule">
            {{ t('common.save') }}
          </ZButton>
        </ZSpace>
      </template>
    </ZDialog>

    <ZDialog
      v-model="testVisible"
      :title="t('rules.testTitle')"
      :description="t('rules.testDescription')"
      width="540px"
    >
      <ZForm :model="sampleForm" label-position="top">
        <ZFormItem :label="t('rules.sampleSender')">
          <ZInput v-model="sampleForm.sender" />
        </ZFormItem>
        <ZFormItem :label="t('rules.sampleSubject')">
          <ZInput v-model="sampleForm.subject" />
        </ZFormItem>
        <ZFormItem :label="t('rules.sampleBody')">
          <ZTextarea v-model="sampleForm.body" :rows="4" />
        </ZFormItem>
      </ZForm>

      <ZAlert
        v-if="testError"
        type="error"
        :title="testError"
        show-icon
        :closable="false"
        class="vc-form-alert"
      />
      <ZAlert
        v-if="testReport"
        :type="testReport.passed ? 'success' : 'error'"
        :title="
          testReport.passed
            ? t('rules.testPassed', {
              code: testReport.extractedCode ?? '',
              count: testReport.candidateCount,
            })
            : t('rules.testFailed')
        "
        :description="
          testReport.issues.length > 0
            ? testReport.issues.join(' · ')
            : (testReport.autoEnableEligible ? t('rules.autoEnableYes') : t('rules.autoEnableNo'))
        "
        show-icon
        :closable="false"
      />

      <template #footer>
        <ZSpace :size="8">
          <ZButton @click="testVisible = false">{{ t('common.cancel') }}</ZButton>
          <ZButton type="primary" :loading="testingBusy" @click="handleRunTest">
            {{ t('rules.runTest') }}
          </ZButton>
        </ZSpace>
      </template>
    </ZDialog>

    <ZDialog
      v-model="learnVisible"
      :title="t('rules.learnTitle')"
      :description="t('rules.learnDescription')"
      width="540px"
    >
      <ZForm :model="sampleForm" label-position="top">
        <ZFormItem :label="t('rules.sampleSender')" required>
          <ZInput v-model="sampleForm.sender" />
        </ZFormItem>
        <ZFormItem :label="t('rules.sampleSubject')">
          <ZInput v-model="sampleForm.subject" />
        </ZFormItem>
        <ZFormItem :label="t('rules.sampleBody')" required>
          <ZTextarea v-model="sampleForm.body" :rows="4" />
        </ZFormItem>
      </ZForm>

      <ZAlert
        v-if="learnError"
        type="error"
        :title="learnError"
        show-icon
        :closable="false"
        class="vc-form-alert"
      />
      <ZAlert
        v-if="learnOutcome"
        :type="learnOutcome.verification.passed ? 'success' : 'warning'"
        :title="learnOutcome.message"
        :description="
          learnOutcome.verification.issues.length > 0
            ? learnOutcome.verification.issues.join(' · ')
            : undefined
        "
        show-icon
        :closable="false"
      />

      <template #footer>
        <ZSpace :size="8">
          <ZButton @click="learnVisible = false">{{ t('common.cancel') }}</ZButton>
          <ZButton type="primary" :icon="Cpu" :loading="learningBusy" @click="handleRunLearn">
            {{ t('rules.runLearn') }}
          </ZButton>
        </ZSpace>
      </template>
    </ZDialog>

    <ZDialog
      v-model="versionsVisible"
      :title="t('rules.versionsTitle')"
      :description="t('rules.versionsDescription')"
      width="580px"
    >
      <div class="vc-module-list">
        <div
          v-for="ver in rulesStore.versions"
          :key="ver.id"
          class="vc-version-card"
        >
          <div class="vc-setting-row">
            <div class="vc-tag-group">
              <span class="vc-module-name">v{{ ver.version }}</span>
              <ZTag
                v-if="versionsRule?.currentVersion === ver.version"
                type="success"
                size="small"
                effect="light"
                round
              >
                {{ t('rules.currentVersionTag') }}
              </ZTag>
              <ZTag size="small" effect="light" round>{{ ver.createdSource }}</ZTag>
            </div>
            <ZButton
              v-if="versionsRule && versionsRule.currentVersion !== ver.version"
              size="small"
              :loading="rulesStore.saving"
              @click="handleRollback(ver.version)"
            >
              {{ t('rules.actionRollback') }}
            </ZButton>
          </div>
          <div class="vc-mono">{{ ver.extract.pattern }}</div>
          <div class="vc-module-detail">{{ ver.createdAt }}</div>
        </div>
      </div>
    </ZDialog>
  </section>
</template>
