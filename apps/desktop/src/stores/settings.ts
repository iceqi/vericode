import { defineStore } from 'pinia'
import { ref } from 'vue'
import { type AppError, normalizeAppError } from '@/services/errors'
import {
  type AppSettings,
  getAppSettings,
  updateAppSettings,
  type UpdateAppSettingsInput,
} from '@/services/ipc'

export const useSettingsStore = defineStore('settings', () => {
  const settings = ref<AppSettings | null>(null)
  const loading = ref(false)
  const saving = ref(false)
  const lastError = ref<AppError | null>(null)

  async function fetchSettings(): Promise<void> {
    loading.value = true
    lastError.value = null
    try {
      settings.value = await getAppSettings()
    }
    catch (error) {
      lastError.value = normalizeAppError(error)
    }
    finally {
      loading.value = false
    }
  }

  async function saveSettings(input: UpdateAppSettingsInput): Promise<AppSettings> {
    saving.value = true
    lastError.value = null
    try {
      const updated = await updateAppSettings(input)
      settings.value = updated
      return updated
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
    finally {
      saving.value = false
    }
  }

  return {
    settings,
    loading,
    saving,
    lastError,
    fetchSettings,
    saveSettings,
  }
})
