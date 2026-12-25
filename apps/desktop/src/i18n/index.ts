import { en as uiEn, zhHans as uiZhHans, zhHant as uiZhHant } from '@codex-proxy/ui/locale'
import type { UiLocale } from '@codex-proxy/ui/locale'
import { computed } from 'vue'
import { createI18n } from 'vue-i18n'
import en from './locales/en'
import zhHans from './locales/zh-Hans'
import zhHant from './locales/zh-Hant'
import { type AppLocale, DEFAULT_LOCALE, isAppLocale, LOCALE_STORAGE_KEY } from './types'

export type { AppLocale } from './types'
export { DEFAULT_LOCALE, isAppLocale, SUPPORTED_LOCALES } from './types'

function readSavedLocale(): AppLocale {
  if (typeof window === 'undefined') {
    return DEFAULT_LOCALE
  }
  try {
    const stored = window.localStorage.getItem(LOCALE_STORAGE_KEY)
    if (isAppLocale(stored)) {
      return stored
    }
  }
  catch {
    // Ignore storage access errors and fall back to default locale.
  }
  return DEFAULT_LOCALE
}

const initialLocale = readSavedLocale()

export const i18n = createI18n({
  legacy: false,
  locale: initialLocale,
  fallbackLocale: DEFAULT_LOCALE,
  messages: {
    'zh-Hans': zhHans,
    'zh-Hant': zhHant,
    en,
  },
})

const uiLocaleMap: Record<AppLocale, UiLocale> = {
  'zh-Hans': uiZhHans,
  'zh-Hant': uiZhHant,
  en: uiEn,
}

export const currentAppLocale = computed<AppLocale>({
  get: () => {
    const raw = i18n.global.locale.value
    return isAppLocale(raw) ? raw : DEFAULT_LOCALE
  },
  set: (next: AppLocale) => {
    setAppLocale(next)
  },
})

export const currentUiLocale = computed<UiLocale>(() => uiLocaleMap[currentAppLocale.value])

export function setAppLocale(locale: AppLocale): void {
  if (!isAppLocale(locale)) {
    return
  }
  i18n.global.locale.value = locale
  if (typeof document !== 'undefined') {
    document.documentElement.lang = locale
  }
  if (typeof window !== 'undefined') {
    try {
      window.localStorage.setItem(LOCALE_STORAGE_KEY, locale)
    }
    catch {
      // Ignore persistence failures in restricted environments.
    }
  }
}

if (typeof document !== 'undefined') {
  document.documentElement.lang = initialLocale
}
