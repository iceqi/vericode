export type AppLocale = 'zh-Hans' | 'zh-Hant' | 'en'

export const DEFAULT_LOCALE: AppLocale = 'zh-Hans'
export const LOCALE_STORAGE_KEY = 'vericode-desktop-locale'

export const SUPPORTED_LOCALES: readonly AppLocale[] = ['zh-Hans', 'zh-Hant', 'en'] as const

export function isAppLocale(value: unknown): value is AppLocale {
  return typeof value === 'string' && (SUPPORTED_LOCALES as readonly string[]).includes(value)
}
