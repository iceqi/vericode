import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { AppSettings } from '@/services/ipc'

const ipcMocks = vi.hoisted(() => ({
  getAppSettings: vi.fn(),
  updateAppSettings: vi.fn(),
}))

vi.mock('@/services/ipc', () => ipcMocks)

import { useSettingsStore } from '@/stores/settings'

const sampleSettings: AppSettings = {
  autoLaunch: false,
  notificationsEnabled: true,
  popupEnabled: true,
  soundEnabled: true,
  notchHudEnabled: true,
  otpRetentionMinutes: 10,
  lanPort: 18765,
  networkBindMode: 'auto',
  networkBindValue: null,
  logLevel: 'info',
  dataDir: '/Users/demo/Library/Application Support/dev.vericode.desktop',
}

describe('useSettingsStore', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    setActivePinia(createPinia())
  })

  it('loads and saves persisted app settings', async () => {
    ipcMocks.getAppSettings.mockResolvedValueOnce(sampleSettings)
    ipcMocks.updateAppSettings.mockResolvedValueOnce({
      ...sampleSettings,
      otpRetentionMinutes: 15,
      lanPort: 19999,
    })

    const store = useSettingsStore()
    await store.fetchSettings()
    expect(store.settings?.lanPort).toBe(18765)

    const saved = await store.saveSettings({
      autoLaunch: false,
      notificationsEnabled: true,
      popupEnabled: true,
      soundEnabled: false,
      notchHudEnabled: true,
      otpRetentionMinutes: 15,
      lanPort: 19999,
      networkBindMode: 'auto',
      networkBindValue: null,
      logLevel: 'info',
    })
    expect(saved.lanPort).toBe(19999)
    expect(store.settings?.otpRetentionMinutes).toBe(15)
  })
})
