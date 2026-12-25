import { defineStore } from 'pinia'
import { ref } from 'vue'
import { type AppError, normalizeAppError } from '@/services/errors'
import {
  deleteParsingRule,
  learnRuleFromSample,
  type LearnRuleFromSampleInput,
  type LearnRuleOutcome,
  listParsingRules,
  listRuleVersions,
  type ParsingRuleSummary,
  type ParsingRuleVersion,
  rollbackParsingRule,
  type RuleStatus,
  type RuleVerificationReport,
  saveParsingRule,
  type SaveParsingRuleInput,
  setParsingRuleStatus,
  testParsingRule,
  type TestParsingRuleInput,
} from '@/services/ipc'

export const useRulesStore = defineStore('rules', () => {
  const rules = ref<ParsingRuleSummary[]>([])
  const versions = ref<ParsingRuleVersion[]>([])
  const loading = ref(false)
  const saving = ref(false)
  const lastError = ref<AppError | null>(null)

  async function fetchRules(): Promise<void> {
    loading.value = true
    lastError.value = null
    try {
      rules.value = await listParsingRules()
    }
    catch (error) {
      lastError.value = normalizeAppError(error)
    }
    finally {
      loading.value = false
    }
  }

  async function saveRule(input: SaveParsingRuleInput): Promise<ParsingRuleSummary> {
    saving.value = true
    lastError.value = null
    try {
      const saved = await saveParsingRule(input)
      const exists = rules.value.some(r => r.id === saved.id)
      rules.value = exists
        ? rules.value.map(r => (r.id === saved.id ? saved : r))
        : [saved, ...rules.value]
      return saved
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

  async function setStatus(id: string, status: RuleStatus): Promise<ParsingRuleSummary> {
    lastError.value = null
    try {
      const updated = await setParsingRuleStatus(id, status)
      rules.value = rules.value.map(r => (r.id === updated.id ? updated : r))
      return updated
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function removeRule(id: string): Promise<void> {
    lastError.value = null
    try {
      await deleteParsingRule(id)
      rules.value = rules.value.filter(r => r.id !== id)
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function fetchVersions(ruleId: string): Promise<ParsingRuleVersion[]> {
    lastError.value = null
    try {
      const list = await listRuleVersions(ruleId)
      versions.value = list
      return list
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function rollback(ruleId: string, targetVersion: number): Promise<ParsingRuleSummary> {
    saving.value = true
    lastError.value = null
    try {
      const updated = await rollbackParsingRule(ruleId, targetVersion)
      rules.value = rules.value.map(r => (r.id === updated.id ? updated : r))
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

  async function testRule(input: TestParsingRuleInput): Promise<RuleVerificationReport> {
    lastError.value = null
    try {
      return await testParsingRule(input)
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function learnFromSample(input: LearnRuleFromSampleInput): Promise<LearnRuleOutcome> {
    saving.value = true
    lastError.value = null
    try {
      const outcome = await learnRuleFromSample(input)
      if (outcome.rule) {
        const saved = outcome.rule
        const exists = rules.value.some(r => r.id === saved.id)
        rules.value = exists
          ? rules.value.map(r => (r.id === saved.id ? saved : r))
          : [saved, ...rules.value]
      }
      return outcome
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
    rules,
    versions,
    loading,
    saving,
    lastError,
    fetchRules,
    saveRule,
    setStatus,
    removeRule,
    fetchVersions,
    rollback,
    testRule,
    learnFromSample,
  }
})
