import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { ParsingRuleSummary } from '@/services/ipc'

const ipcMocks = vi.hoisted(() => ({
  listParsingRules: vi.fn(),
  saveParsingRule: vi.fn(),
  setParsingRuleStatus: vi.fn(),
  deleteParsingRule: vi.fn(),
  listRuleVersions: vi.fn(),
  rollbackParsingRule: vi.fn(),
  testParsingRule: vi.fn(),
  learnRuleFromSample: vi.fn(),
}))

vi.mock('@/services/ipc', () => ipcMocks)

import { useRulesStore } from '@/stores/rules'

const sampleRule: ParsingRuleSummary = {
  id: 'rule-1',
  ruleName: 'example_login_otp',
  sourceLabel: 'security@example.com',
  senderPattern: 'security@example\\.com',
  status: 'enabled',
  currentVersion: 2,
  hitCount: 12,
  failCount: 0,
  learnCount: 1,
  lastHitAt: '2026-12-25T09:00:00Z',
  createdSource: 'ai',
  createdAt: '2026-12-25T08:00:00Z',
  updatedAt: '2026-12-25T09:00:00Z',
  matchCond: {
    sender_pattern: 'security@example\\.com',
    subject_pattern: '登录验证码',
    body_anchors: ['本次验证码为'],
  },
  extract: {
    pattern: '验证码为[:：]?\\s*(\\d{6})',
    capture_group: 1,
    code_type: 'numeric',
    code_length: 6,
  },
  expiresMinutes: 5,
  confidence: 0.98,
}

describe('useRulesStore', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    setActivePinia(createPinia())
  })

  it('fetches, updates status, and rolls back parsing rules', async () => {
    ipcMocks.listParsingRules.mockResolvedValueOnce([sampleRule])
    ipcMocks.setParsingRuleStatus.mockResolvedValueOnce({ ...sampleRule, status: 'disabled' })
    ipcMocks.rollbackParsingRule.mockResolvedValueOnce({ ...sampleRule, currentVersion: 1 })

    const store = useRulesStore()
    await store.fetchRules()
    expect(store.rules).toHaveLength(1)

    await store.setStatus('rule-1', 'disabled')
    expect(store.rules[0].status).toBe('disabled')

    await store.rollback('rule-1', 1)
    expect(store.rules[0].currentVersion).toBe(1)
  })
})
