import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it } from 'vitest'
import { THEME_STORAGE_KEY, useThemeStore } from '@/stores/theme'

describe('useThemeStore', () => {
  beforeEach(() => {
    window.localStorage.clear()
    document.documentElement.removeAttribute('data-theme')
    document.documentElement.removeAttribute('data-theme-color')
    setActivePinia(createPinia())
  })

  it('applies dark mode and persists user selection across reloads', () => {
    const store = useThemeStore()
    store.initializeTheme()
    store.setMode('dark')
    store.setPreset('soft')
    store.setColorPreset('deep-teal')

    expect(document.documentElement.getAttribute('data-theme')).toBe('dark')
    expect(document.documentElement.getAttribute('data-theme-color')).toBe('deep-teal')

    // Simulate application restart with fresh Pinia store reading persisted state.
    setActivePinia(createPinia())
    const restarted = useThemeStore()
    restarted.initializeTheme()

    expect(restarted.mode).toBe('dark')
    expect(restarted.preset).toBe('soft')
    expect(restarted.colorId).toBe('deep-teal')
    expect(document.documentElement.getAttribute('data-theme')).toBe('dark')
  })

  it('supports custom primary brand color and recovers from corrupted storage', () => {
    window.localStorage.setItem(
      THEME_STORAGE_KEY,
      JSON.stringify({ mode: 'invalid', preset: 'broken', colorId: 'nope', primaryColor: 'bad' }),
    )

    const store = useThemeStore()
    store.initializeTheme()
    expect(store.mode).toBe('system')

    store.setCustomPrimaryColor('#0e7c72')
    expect(store.colorId).toBe('custom')
    expect(store.primaryColor).toBe('#0E7C72')
    expect(document.documentElement.getAttribute('data-theme-color')).toBe('custom')
  })
})
