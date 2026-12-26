<script setup lang="ts">
import {
  ZAlert,
  ZButton,
  ZCard,
  ZCol,
  ZColorPicker,
  ZDescriptions,
  ZDescriptionsItem,
  ZForm,
  ZFormItem,
  ZInput,
  ZInputNumber,
  ZPageHeader,
  ZRow,
  ZSegmented,
  ZSelect,
  ZSpace,
  ZSwitch,
  ZTag,
} from '@codex-proxy/ui'
import {
  themeColorPresets,
  type ThemeMode,
  type ThemePresetId,
} from '@codex-proxy/ui/theme'
import { BellRing, ExternalLink, Monitor, Moon, Sparkles, Sun, Volume2 } from '@lucide/vue'
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { type AppLocale, currentAppLocale, currentUiLocale, setAppLocale } from '@/i18n'
import { normalizeAppError } from '@/services/errors'
import {
  type LogLevel,
  type NetworkBindMode,
  openRepositoryUrl,
  playNotificationSound,
  previewNotchHud,
  previewOtpPopup,
  REPOSITORY_URL,
} from '@/services/ipc'
import { notification } from '@/services/notification'
import { useAppStore } from '@/stores/app'
import { useSettingsStore } from '@/stores/settings'
import { useThemeStore } from '@/stores/theme'

const { t } = useI18n()
const themeStore = useThemeStore()
const appStore = useAppStore()
const settingsStore = useSettingsStore()

const saveError = ref<string | null>(null)

const configForm = reactive({
  autoLaunch: false,
  notificationsEnabled: true,
  popupEnabled: true,
  soundEnabled: true,
  notchHudEnabled: true,
  otpRetentionMinutes: 10,
  lanPort: 18765,
  networkBindMode: 'auto' as NetworkBindMode,
  networkBindValue: '',
  logLevel: 'info' as LogLevel,
})

const hasHardwareNotch = computed(() => Boolean(appStore.bootstrap?.hasNotch))

watch(
  () => settingsStore.settings,
  (next) => {
    if (!next) {
      return
    }
    configForm.autoLaunch = next.autoLaunch
    configForm.notificationsEnabled = next.notificationsEnabled
    configForm.popupEnabled = next.popupEnabled
    configForm.soundEnabled = next.soundEnabled
    configForm.notchHudEnabled = next.notchHudEnabled
    configForm.otpRetentionMinutes = next.otpRetentionMinutes
    configForm.lanPort = next.lanPort
    configForm.networkBindMode = next.networkBindMode
    configForm.networkBindValue = next.networkBindValue ?? ''
    configForm.logLevel = next.logLevel
  },
  { immediate: true },
)

const modeOptions = computed(() => [
  { label: t('settings.modeSystem'), value: 'system', icon: Monitor },
  { label: t('settings.modeLight'), value: 'light', icon: Sun },
  { label: t('settings.modeDark'), value: 'dark', icon: Moon },
])

const materialOptions = computed(() => [
  { label: t('settings.materialDefault'), value: 'default' },
  { label: t('settings.materialSoft'), value: 'soft' },
])

const languageOptions = [
  { label: '简体中文', value: 'zh-Hans' },
  { label: '繁體中文', value: 'zh-Hant' },
  { label: 'English', value: 'en' },
]

const bindModeOptions = computed(() => [
  { label: t('settings.bindModeAuto'), value: 'auto' as NetworkBindMode },
  { label: t('settings.bindModeAllIpv4'), value: 'all_ipv4' as NetworkBindMode },
  { label: t('settings.bindModeInterface'), value: 'interface' as NetworkBindMode },
  { label: t('settings.bindModeManualIp'), value: 'manual_ip' as NetworkBindMode },
])

const logLevelOptions = [
  { label: 'ERROR', value: 'error' as LogLevel },
  { label: 'WARN', value: 'warn' as LogLevel },
  { label: 'INFO', value: 'info' as LogLevel },
  { label: 'DEBUG', value: 'debug' as LogLevel },
]

const requiresBindValue = computed(
  () => configForm.networkBindMode === 'interface' || configForm.networkBindMode === 'manual_ip',
)

const modeModel = computed<string>({
  get: () => themeStore.mode,
  set: (value: string) => themeStore.setMode(value as ThemeMode),
})

const materialModel = computed<string>({
  get: () => themeStore.preset,
  set: (value: string) => themeStore.setPreset(value as ThemePresetId),
})

const languageModel = computed<string>({
  get: () => currentAppLocale.value,
  set: (value: string) => setAppLocale(value as AppLocale),
})

const customColorModel = computed<string>({
  get: () => themeStore.currentTheme.seed,
  set: (value: string) => themeStore.setCustomPrimaryColor(value),
})

const predefineColors = computed(() => themeColorPresets.map(item => item.seed))

function presetDisplayName(id: typeof themeColorPresets[number]['id'], fallback: string): string {
  const themeMessages = currentUiLocale.value.theme as unknown as Record<string, { label?: string } | undefined> | undefined
  return themeMessages?.[id]?.label ?? fallback
}

function handleResetTheme(): void {
  themeStore.resetTheme()
  notification.info({
    title: t('settings.appearanceTitle'),
    message: t('settings.themeResetDone'),
  })
}

async function handleSaveSettings(): Promise<void> {
  saveError.value = null
  try {
    await settingsStore.saveSettings({
      autoLaunch: configForm.autoLaunch,
      notificationsEnabled: configForm.notificationsEnabled,
      popupEnabled: configForm.popupEnabled,
      soundEnabled: configForm.soundEnabled,
      notchHudEnabled: configForm.notchHudEnabled,
      otpRetentionMinutes: configForm.otpRetentionMinutes,
      lanPort: configForm.lanPort,
      networkBindMode: configForm.networkBindMode,
      networkBindValue: requiresBindValue.value ? configForm.networkBindValue.trim() || null : null,
      logLevel: configForm.logLevel,
    })
    notification.success({
      title: t('settings.localConfigTitle'),
      message: t('settings.savedSuccess'),
    })
  }
  catch (error) {
    const appError = normalizeAppError(error, t('errors.unknown'))
    saveError.value = `[${appError.code}] ${appError.message}`
  }
}

async function handlePreviewPopup(): Promise<void> {
  try {
    await previewOtpPopup()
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

async function handleTestSound(): Promise<void> {
  try {
    await playNotificationSound()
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
    await previewNotchHud()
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

async function handleOpenRepository(): Promise<void> {
  try {
    await openRepositoryUrl()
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
  void settingsStore.fetchSettings()
})
</script>

<template>
  <section class="vc-page">
    <ZPageHeader :title="t('settings.title')" :description="t('settings.description')" />

    <ZCard :header="t('settings.localConfigTitle')" :description="t('settings.localConfigDescription')">
      <template #actions>
        <ZSpace :size="8" wrap>
          <ZButton
            size="small"
            :icon="Volume2"
            :disabled="!appStore.desktopRuntime"
            @click="handleTestSound"
          >
            {{ t('otp.testSound') }}
          </ZButton>
          <ZButton
            size="small"
            :icon="BellRing"
            :disabled="!appStore.desktopRuntime"
            @click="handlePreviewPopup"
          >
            {{ t('otp.previewPopup') }}
          </ZButton>
          <ZButton
            v-if="hasHardwareNotch"
            size="small"
            :icon="Sparkles"
            :disabled="!appStore.desktopRuntime"
            @click="handlePreviewNotch"
          >
            {{ t('otp.previewNotch') }}
          </ZButton>
          <ZButton
            type="primary"
            size="small"
            :disabled="!appStore.desktopRuntime"
            :loading="settingsStore.saving"
            @click="handleSaveSettings"
          >
            {{ t('common.save') }}
          </ZButton>
        </ZSpace>
      </template>

      <ZAlert
        v-if="!appStore.desktopRuntime"
        type="info"
        :title="t('otp.ipcBrowserHint')"
        show-icon
        :closable="false"
        class="vc-form-alert"
      />

      <ZAlert
        v-else-if="saveError"
        type="error"
        :title="saveError"
        show-icon
        :closable="false"
        class="vc-form-alert"
      />

      <ZForm :model="configForm" label-position="top" :disabled="!appStore.desktopRuntime">
        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem>
              <ZSwitch v-model="configForm.autoLaunch" :label="t('settings.fieldAutoLaunch')" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem>
              <ZSwitch v-model="configForm.notificationsEnabled" :label="t('settings.fieldNotifications')" />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem>
              <ZSwitch v-model="configForm.popupEnabled" :label="t('settings.fieldPopup')" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem>
              <ZSwitch v-model="configForm.soundEnabled" :label="t('settings.fieldSound')" />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZFormItem v-if="hasHardwareNotch">
          <ZSpace :size="10" alignment="center" wrap>
            <ZSwitch
              v-model="configForm.notchHudEnabled"
              :label="t('settings.fieldNotchHud')"
            />
            <ZTag
              type="success"
              size="small"
              effect="light"
              round
            >
              {{ t('settings.notchDetected') }}
            </ZTag>
          </ZSpace>
        </ZFormItem>

        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem :label="t('settings.fieldRetention')">
              <ZInputNumber v-model="configForm.otpRetentionMinutes" :min="1" :max="1440" style="width: 100%" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem :label="t('settings.fieldLanPortInput')">
              <ZInputNumber v-model="configForm.lanPort" :min="1024" :max="65535" style="width: 100%" />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZRow :gutter="12">
          <ZCol :span="12">
            <ZFormItem :label="t('settings.fieldBindMode')">
              <ZSelect v-model="configForm.networkBindMode" :options="bindModeOptions" />
            </ZFormItem>
          </ZCol>
          <ZCol :span="12">
            <ZFormItem :label="t('settings.fieldLogLevel')">
              <ZSelect v-model="configForm.logLevel" :options="logLevelOptions" />
            </ZFormItem>
          </ZCol>
        </ZRow>

        <ZFormItem v-if="requiresBindValue" :label="t('settings.fieldBindValue')" required>
          <ZInput
            v-model="configForm.networkBindValue"
            :placeholder="
              configForm.networkBindMode === 'interface'
                ? t('settings.bindValueInterfacePlaceholder')
                : t('settings.bindValueIpPlaceholder')
            "
          />
        </ZFormItem>
      </ZForm>
    </ZCard>

    <ZCard :header="t('settings.appearanceTitle')" :description="t('settings.appearanceDescription')">
      <template #actions>
        <ZButton size="small" @click="handleResetTheme">
          {{ t('common.reset') }}
        </ZButton>
      </template>

      <div class="vc-setting-group">
        <div class="vc-setting-row">
          <span class="vc-setting-label">{{ t('settings.modeLabel') }}</span>
          <ZSegmented v-model="modeModel" :options="modeOptions" :aria-label="t('settings.modeLabel')" />
        </div>

        <div class="vc-setting-row">
          <span class="vc-setting-label">{{ t('settings.materialLabel') }}</span>
          <ZSegmented
            v-model="materialModel"
            :options="materialOptions"
            :aria-label="t('settings.materialLabel')"
          />
        </div>

        <div class="vc-setting-group">
          <span class="vc-setting-label">{{ t('settings.colorPresetLabel') }}</span>
          <div class="vc-preset-grid">
            <button
              v-for="item in themeColorPresets"
              :key="item.id"
              type="button"
              class="vc-preset-btn"
              :class="{ 'is-selected': themeStore.colorId === item.id }"
              @click="themeStore.setColorPreset(item.id)"
            >
              <span class="vc-preset-swatch" :style="{ backgroundColor: item.seed }" />
              <span class="vc-preset-name">{{ presetDisplayName(item.id, item.label) }}</span>
            </button>
          </div>
        </div>

        <div class="vc-setting-row">
          <span class="vc-setting-label">{{ t('settings.customColorLabel') }}</span>
          <div class="vc-custom-color-row">
            <ZColorPicker v-model="customColorModel" :predefine="predefineColors" />
            <span class="vc-mono">{{ themeStore.currentTheme.seed }}</span>
            <ZTag v-if="themeStore.colorId === 'custom'" type="primary" size="small" effect="light" round>
              {{ t('settings.customColorTag') }}
            </ZTag>
          </div>
        </div>
      </div>
    </ZCard>

    <div class="vc-grid">
      <ZCard :header="t('settings.languageTitle')" :description="t('settings.languageDescription')">
        <div class="vc-setting-row">
          <span class="vc-setting-label">{{ t('settings.languageLabel') }}</span>
          <ZSegmented
            v-model="languageModel"
            :options="languageOptions"
            :aria-label="t('settings.languageLabel')"
          />
        </div>
      </ZCard>

      <ZCard :header="t('settings.runtimeTitle')" :description="t('settings.runtimeDescription')">
        <ZDescriptions :column="1" size="small">
          <ZDescriptionsItem :label="t('settings.fieldRuntimeMode')">
            <ZTag :type="appStore.desktopRuntime ? 'success' : 'info'" size="small" effect="light" round>
              {{ appStore.desktopRuntime ? t('common.desktopRuntime') : t('common.browserPreview') }}
            </ZTag>
          </ZDescriptionsItem>
          <ZDescriptionsItem :label="t('settings.fieldVersion')">
            {{ appStore.bootstrap?.appVersion ?? '0.1.0' }}
          </ZDescriptionsItem>
          <ZDescriptionsItem :label="t('settings.fieldPlatform')">
            {{ appStore.bootstrap ? `${appStore.bootstrap.platform} (${appStore.bootstrap.arch})` : '—' }}
          </ZDescriptionsItem>
          <ZDescriptionsItem :label="t('settings.fieldLanPort')">
            <span class="vc-mono">{{ settingsStore.settings?.lanPort ?? appStore.bootstrap?.lanDefaultPort ?? 18765 }}</span>
          </ZDescriptionsItem>
          <ZDescriptionsItem :label="t('settings.fieldOtpTtl')">
            {{ t('common.minutes', { count: settingsStore.settings?.otpRetentionMinutes ?? appStore.bootstrap?.otpDefaultTtlMinutes ?? 10 }) }}
          </ZDescriptionsItem>
          <ZDescriptionsItem :label="t('settings.fieldDataDir')">
            <span class="vc-mono">{{ settingsStore.settings?.dataDir ?? '—' }}</span>
          </ZDescriptionsItem>
          <ZDescriptionsItem :label="t('settings.fieldServerTime')">
            <span class="vc-mono">{{ appStore.bootstrap?.serverTimeUtc ?? '—' }}</span>
          </ZDescriptionsItem>
          <ZDescriptionsItem :label="t('settings.fieldRepository')">
            <ZButton
              size="small"
              text
              type="primary"
              :icon="ExternalLink"
              @click="handleOpenRepository"
            >
              {{ REPOSITORY_URL }}
            </ZButton>
          </ZDescriptionsItem>
        </ZDescriptions>
      </ZCard>
    </div>
  </section>
</template>
