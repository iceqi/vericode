import {
  applyTheme,
  createTheme,
  defaultThemeColorId,
  defaultThemeMode,
  defaultThemePresetId,
  defaultThemePrimaryColor,
  isThemeColorId,
  isThemeMode,
  isThemePresetId,
  resolveThemeProfile,
  resolveThemeScheme,
  type Theme,
  type ThemeColorId,
  type ThemeMode,
  type ThemePresetId,
  type ThemeScheme,
} from '@codex-proxy/ui/theme'
import { defineStore } from 'pinia'
import { computed, ref } from 'vue'

export const THEME_STORAGE_KEY = 'vericode-desktop-theme'

interface PersistedThemeConfig {
  mode: ThemeMode
  preset: ThemePresetId
  colorId: ThemeColorId
  primaryColor: string
}

const HEX_COLOR_RE = /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i

function sanitizeHexColor(value: unknown): string {
  if (typeof value === 'string' && HEX_COLOR_RE.test(value.trim())) {
    return value.trim().toUpperCase()
  }
  return defaultThemePrimaryColor
}

function readPersistedTheme(): PersistedThemeConfig {
  const defaults: PersistedThemeConfig = {
    mode: defaultThemeMode,
    preset: defaultThemePresetId,
    colorId: defaultThemeColorId,
    primaryColor: defaultThemePrimaryColor,
  }

  if (typeof window === 'undefined') {
    return defaults
  }

  try {
    const raw = window.localStorage.getItem(THEME_STORAGE_KEY)
    if (!raw) {
      return defaults
    }
    const parsed = JSON.parse(raw) as Partial<Record<keyof PersistedThemeConfig, unknown>>
    return {
      mode: isThemeMode(parsed.mode) ? parsed.mode : defaults.mode,
      preset: isThemePresetId(parsed.preset) ? parsed.preset : defaults.preset,
      colorId: isThemeColorId(parsed.colorId) ? parsed.colorId : defaults.colorId,
      primaryColor: sanitizeHexColor(parsed.primaryColor),
    }
  }
  catch {
    return defaults
  }
}

export const useThemeStore = defineStore('theme', () => {
  const initial = readPersistedTheme()

  const mode = ref<ThemeMode>(initial.mode)
  const preset = ref<ThemePresetId>(initial.preset)
  const colorId = ref<ThemeColorId>(initial.colorId)
  const primaryColor = ref<string>(initial.primaryColor)
  const prefersDark = ref<boolean>(false)
  const initialized = ref<boolean>(false)

  let mediaQuery: MediaQueryList | null = null
  let mediaListener: ((event: MediaQueryListEvent) => void) | null = null

  const resolvedScheme = computed<ThemeScheme>(() =>
    resolveThemeScheme(mode.value, prefersDark.value),
  )

  const currentTheme = computed<Theme>(() => {
    const profile = colorId.value === 'custom'
      ? undefined
      : resolveThemeProfile(colorId.value)

    return createTheme({
      scheme: resolvedScheme.value,
      preset: preset.value,
      colorId: colorId.value,
      primaryColor: colorId.value === 'custom' ? primaryColor.value : undefined,
      customization: profile?.customization,
    })
  })

  function persist(): void {
    if (typeof window === 'undefined') {
      return
    }
    const payload: PersistedThemeConfig = {
      mode: mode.value,
      preset: preset.value,
      colorId: colorId.value,
      primaryColor: primaryColor.value,
    }
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, JSON.stringify(payload))
    }
    catch {
      // Ignore storage quota or sandbox restrictions.
    }
  }

  function commitTheme(): void {
    if (typeof document === 'undefined') {
      return
    }
    applyTheme(document.documentElement, currentTheme.value)
  }

  function initializeTheme(): void {
    if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
      if (!mediaQuery) {
        mediaQuery = window.matchMedia('(prefers-color-scheme: dark)')
        prefersDark.value = mediaQuery.matches
        mediaListener = (event: MediaQueryListEvent) => {
          prefersDark.value = event.matches
          if (mode.value === 'system') {
            commitTheme()
          }
        }
        mediaQuery.addEventListener('change', mediaListener)
      }
      else {
        prefersDark.value = mediaQuery.matches
      }
    }

    commitTheme()
    initialized.value = true
  }

  function setMode(nextMode: ThemeMode): void {
    if (!isThemeMode(nextMode)) {
      return
    }
    mode.value = nextMode
    persist()
    commitTheme()
  }

  function cycleMode(): void {
    const order: readonly ThemeMode[] = ['system', 'light', 'dark']
    const next = order[(order.indexOf(mode.value) + 1) % order.length]
    setMode(next)
  }

  function setPreset(nextPreset: ThemePresetId): void {
    if (!isThemePresetId(nextPreset)) {
      return
    }
    preset.value = nextPreset
    persist()
    commitTheme()
  }

  function setColorPreset(nextColorId: ThemeColorId): void {
    if (!isThemeColorId(nextColorId)) {
      return
    }
    colorId.value = nextColorId
    persist()
    commitTheme()
  }

  function setCustomPrimaryColor(hex: string): void {
    const normalized = sanitizeHexColor(hex)
    primaryColor.value = normalized
    colorId.value = 'custom'
    persist()
    commitTheme()
  }

  function resetTheme(): void {
    mode.value = defaultThemeMode
    preset.value = defaultThemePresetId
    colorId.value = defaultThemeColorId
    primaryColor.value = defaultThemePrimaryColor
    persist()
    commitTheme()
  }

  return {
    mode,
    preset,
    colorId,
    primaryColor,
    prefersDark,
    initialized,
    resolvedScheme,
    currentTheme,
    initializeTheme,
    setMode,
    cycleMode,
    setPreset,
    setColorPreset,
    setCustomPrimaryColor,
    resetTheme,
  }
})
