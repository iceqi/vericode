import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { AiProvider } from '@/services/ipc'

const ipcMocks = vi.hoisted(() => ({
  listAiProviders: vi.fn(),
  getAiLearningStats: vi.fn(),
  listAiLearningLogs: vi.fn(),
  createAiProvider: vi.fn(),
  updateAiProvider: vi.fn(),
  deleteAiProvider: vi.fn(),
  testAiConnection: vi.fn(),
}))

vi.mock('@/services/ipc', () => ipcMocks)

import { useAiStore } from '@/stores/ai'

const sampleProvider: AiProvider = {
  id: 'ai-1',
  name: 'Local Ollama',
  kind: 'ollama',
  baseUrl: 'http://127.0.0.1:11434',
  hasApiKey: false,
  model: 'qwen2.5:7b',
  timeoutSecs: 30,
  maxRetries: 2,
  enabled: true,
  autoLearn: true,
  autoEnableRule: true,
  createdAt: '2026-12-25T09:00:00Z',
  updatedAt: '2026-12-25T09:00:00Z',
}

describe('useAiStore', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    setActivePinia(createPinia())
  })

  it('loads providers, stats, logs and handles provider lifecycle', async () => {
    ipcMocks.listAiProviders.mockResolvedValueOnce([sampleProvider])
    ipcMocks.getAiLearningStats.mockResolvedValueOnce({
      totalAiCalls: 2,
      rulesGeneratedSuccess: 2,
      rulesValidationFailed: 0,
      localRuleHits: 18,
      aiFallbackCalls: 2,
      aiSuccessRate: 1,
      localHitRate: 0.9,
    })
    ipcMocks.listAiLearningLogs.mockResolvedValueOnce([])
    ipcMocks.deleteAiProvider.mockResolvedValueOnce(undefined)

    const store = useAiStore()
    await store.fetchAll()
    expect(store.providers).toHaveLength(1)
    expect(store.stats?.localHitRate).toBe(0.9)

    await store.removeProvider('ai-1')
    expect(store.providers).toHaveLength(0)
  })
})
