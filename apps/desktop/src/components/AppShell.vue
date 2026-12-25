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
import { useThemeStore } from '@/stores/theme'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const themeStore = useThemeStore()

const collapsed = ref(false)

const navItems = computed(() => [
  { path: '/', label: t('nav.otp'), icon: ShieldCheck },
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
