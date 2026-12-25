import { defineStore } from 'pinia'
import { ref } from 'vue'
import { type AppError, normalizeAppError } from '@/services/errors'
import {
  type AiConnectionTestInput,
  type AiConnectionTestResult,
  type AiLearningLogEntry,
  type AiLearningStats,
  type AiProvider,
  createAiProvider,
  type CreateAiProviderInput,
  deleteAiProvider,
  getAiLearningStats,
  listAiLearningLogs,
  listAiProviders,
  testAiConnection,
  updateAiProvider,
  type UpdateAiProviderInput,
} from '@/services/ipc'

export const useAiStore = defineStore('ai', () => {
  const providers = ref<AiProvider[]>([])
  const stats = ref<AiLearningStats | null>(null)
  const logs = ref<AiLearningLogEntry[]>([])
  const loading = ref(false)
  const saving = ref(false)
  const lastError = ref<AppError | null>(null)

  async function fetchAll(): Promise<void> {
    loading.value = true
    lastError.value = null
    try {
      const [providerList, learningStats, learningLogs] = await Promise.all([
        listAiProviders(),
        getAiLearningStats(),
        listAiLearningLogs(30),
      ])
      providers.value = providerList
      stats.value = learningStats
      logs.value = learningLogs
    }
    catch (error) {
      lastError.value = normalizeAppError(error)
    }
    finally {
      loading.value = false
    }
  }

  async function createProvider(input: CreateAiProviderInput): Promise<AiProvider> {
    saving.value = true
    lastError.value = null
    try {
      const created = await createAiProvider(input)
      providers.value = [created, ...providers.value]
      return created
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

  async function updateProvider(input: UpdateAiProviderInput): Promise<AiProvider> {
    saving.value = true
    lastError.value = null
    try {
      const updated = await updateAiProvider(input)
      providers.value = providers.value.map(p => (p.id === updated.id ? updated : p))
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

  async function removeProvider(id: string): Promise<void> {
    lastError.value = null
    try {
      await deleteAiProvider(id)
      providers.value = providers.value.filter(p => p.id !== id)
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function testConnection(input: AiConnectionTestInput): Promise<AiConnectionTestResult> {
    lastError.value = null
    try {
      return await testAiConnection(input)
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  return {
    providers,
    stats,
    logs,
    loading,
    saving,
    lastError,
    fetchAll,
    createProvider,
    updateProvider,
    removeProvider,
    testConnection,
  }
})
