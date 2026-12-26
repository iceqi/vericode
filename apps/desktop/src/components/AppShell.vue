<script setup lang="ts">
import {
  ZAside,
  ZContainer,
  ZIconButton,
  ZMain,
  ZMenu,
  ZMenuItem,
  ZScrollbar,
  ZTooltip,
} from '@codex-proxy/ui'
import {
  BookOpen,
  Cpu,
  KeyRound,
  Languages,
  Mail,
  Monitor,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Settings,
  ShieldCheck,
  Smartphone,
  Sun,
} from '@lucide/vue'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { type AppLocale, currentAppLocale, setAppLocale, SUPPORTED_LOCALES } from '@/i18n'
import appIconUrl from '@/assets/app-icon.png'
import { openRepositoryUrl } from '@/services/ipc'
import { useThemeStore } from '@/stores/theme'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const themeStore = useThemeStore()

const collapsed = ref(false)

const navItems = computed(() => [
  { path: '/', label: t('nav.otp'), icon: ShieldCheck },
  { path: '/totp', label: t('nav.totp'), icon: KeyRound },
  { path: '/mailboxes', label: t('nav.mailboxes'), icon: Mail },
  { path: '/ai', label: t('nav.ai'), icon: Cpu },
  { path: '/rules', label: t('nav.rules'), icon: BookOpen },
  { path: '/devices', label: t('nav.devices'), icon: Smartphone },
  { path: '/settings', label: t('nav.settings'), icon: Settings },
])

const activePath = computed(() => route.path || '/')

const modeIcon = computed(() => {
  if (themeStore.mode === 'light') {
    return Sun
  }
  if (themeStore.mode === 'dark') {
    return Moon
  }
  return Monitor
})

const modeTooltip = computed(() => {
  if (themeStore.mode === 'light') {
    return `${t('settings.modeLabel')}: ${t('settings.modeLight')}`
  }
  if (themeStore.mode === 'dark') {
    return `${t('settings.modeLabel')}: ${t('settings.modeDark')}`
  }
  return `${t('settings.modeLabel')}: ${t('settings.modeSystem')}`
})

const localeLabelMap: Record<AppLocale, string> = {
  'zh-Hans': '简体中文',
  'zh-Hant': '繁體中文',
  en: 'English',
}

function handleSelect(index: string): void {
  if (index !== route.path) {
    void router.push(index)
  }
}

function cycleLocale(): void {
  const idx = SUPPORTED_LOCALES.indexOf(currentAppLocale.value)
  const next = SUPPORTED_LOCALES[(idx + 1) % SUPPORTED_LOCALES.length]
  setAppLocale(next)
}

function handleOpenRepository(): void {
  void openRepositoryUrl()
}
</script>

<template>
  <ZContainer class="vc-shell">
    <ZAside :width="collapsed ? '88px' : '228px'" class="vc-sider">
      <div class="vc-brand" :class="{ 'vc-brand--collapsed': collapsed }">
        <img :src="appIconUrl" :alt="t('app.name')" class="vc-brand-logo" />
        <div v-if="!collapsed" class="vc-brand-text">
          <span class="vc-brand-name">{{ t('app.name') }}</span>
          <span class="vc-brand-meta">{{ t('app.subtitle') }} · {{ t('app.localNode') }}</span>
        </div>
      </div>

      <ZScrollbar class="vc-sider-nav">
        <ZMenu
          :default-active="activePath"
          :collapse="collapsed"
          @select="handleSelect"
        >
          <ZMenuItem v-for="item in navItems" :key="item.path" :index="item.path">
            <component :is="item.icon" :size="17" aria-hidden="true" />
            <template #title>{{ item.label }}</template>
          </ZMenuItem>
        </ZMenu>
      </ZScrollbar>

      <div class="vc-sider-footer" :class="{ 'vc-sider-footer--collapsed': collapsed }">
        <ZTooltip :content="modeTooltip" placement="right">
          <ZIconButton
            :aria-label="modeTooltip"
            size="small"
            @click="themeStore.cycleMode()"
          >
            <component :is="modeIcon" :size="16" />
          </ZIconButton>
        </ZTooltip>

        <ZTooltip :content="localeLabelMap[currentAppLocale]" placement="right">
          <ZIconButton
            :aria-label="localeLabelMap[currentAppLocale]"
            size="small"
            @click="cycleLocale"
          >
            <Languages :size="16" />
          </ZIconButton>
        </ZTooltip>

        <ZTooltip :content="t('settings.repositoryOpen')" placement="right">
          <ZIconButton
            :aria-label="t('settings.repositoryOpen')"
            size="small"
            @click="handleOpenRepository"
          >
            <svg
              width="16"
              height="16"
              viewBox="0 0 24 24"
              fill="currentColor"
              aria-hidden="true"
            >
              <path d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12" />
            </svg>
          </ZIconButton>
        </ZTooltip>

        <ZTooltip :content="collapsed ? t('nav.expand') : t('nav.collapse')" placement="right">
          <ZIconButton
            :aria-label="collapsed ? t('nav.expand') : t('nav.collapse')"
            size="small"
            @click="collapsed = !collapsed"
          >
            <PanelLeftOpen v-if="collapsed" :size="16" />
            <PanelLeftClose v-else :size="16" />
          </ZIconButton>
        </ZTooltip>
      </div>
    </ZAside>

    <ZMain class="vc-main">
      <RouterView />
    </ZMain>
  </ZContainer>
</template>
