import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { AppError, normalizeAppError } from '@/services/errors'
import {
  type AppBootstrapInfo,
  getAppBootstrap,
  isDesktopRuntime,
  pingBackend,
  type PingResponse,
} from '@/services/ipc'

export const useAppStore = defineStore('app', () => {
  const bootstrap = ref<AppBootstrapInfo | null>(null)
  const loading = ref<boolean>(false)
  const lastError = ref<AppError | null>(null)
  const lastPing = ref<PingResponse | null>(null)
  const desktopRuntime = computed<boolean>(() => isDesktopRuntime())

  async function refreshBootstrap(): Promise<void> {
    loading.value = true
    lastError.value = null
    try {
      bootstrap.value = await getAppBootstrap()
    }
    catch (error) {
      lastError.value = normalizeAppError(error)
    }
    finally {
      loading.value = false
    }
  }

  async function sendPing(message: string): Promise<PingResponse> {
    lastError.value = null
    try {
      const response = await pingBackend({ message })
      lastPing.value = response
      return response
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  return {
    bootstrap,
    loading,
    lastError,
    lastPing,
    desktopRuntime,
    refreshBootstrap,
    sendPing,
  }
})
