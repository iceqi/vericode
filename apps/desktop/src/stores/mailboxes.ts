import { defineStore } from 'pinia'
import { ref } from 'vue'
import { type AppError, normalizeAppError } from '@/services/errors'
import {
  createEmailAccount,
  type CreateEmailAccountInput,
  deleteEmailAccount,
  type EmailAccount,
  type EmailConnectionTestInput,
  type EmailConnectionTestResult,
  listEmailAccounts,
  setEmailAccountEnabled,
  syncEmailAccountNow,
  testEmailConnection,
  updateEmailAccount,
  type UpdateEmailAccountInput,
} from '@/services/ipc'

export const useMailboxStore = defineStore('mailboxes', () => {
  const accounts = ref<EmailAccount[]>([])
  const loading = ref(false)
  const saving = ref(false)
  const lastError = ref<AppError | null>(null)

  async function fetchAccounts(): Promise<void> {
    loading.value = true
    lastError.value = null
    try {
      accounts.value = await listEmailAccounts()
    }
    catch (error) {
      lastError.value = normalizeAppError(error)
    }
    finally {
      loading.value = false
    }
  }

  async function createAccount(input: CreateEmailAccountInput): Promise<EmailAccount> {
    saving.value = true
    lastError.value = null
    try {
      const created = await createEmailAccount(input)
      accounts.value = [created, ...accounts.value]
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

  async function updateAccount(input: UpdateEmailAccountInput): Promise<EmailAccount> {
    saving.value = true
    lastError.value = null
    try {
      const updated = await updateEmailAccount(input)
      accounts.value = accounts.value.map(item => (item.id === updated.id ? updated : item))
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

  async function toggleAccount(id: string, enabled: boolean): Promise<EmailAccount> {
    lastError.value = null
    try {
      const updated = await setEmailAccountEnabled(id, enabled)
      accounts.value = accounts.value.map(item => (item.id === updated.id ? updated : item))
      return updated
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function removeAccount(id: string): Promise<void> {
    lastError.value = null
    try {
      await deleteEmailAccount(id)
      accounts.value = accounts.value.filter(item => item.id !== id)
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function testConnection(
    input: EmailConnectionTestInput,
  ): Promise<EmailConnectionTestResult> {
    lastError.value = null
    try {
      return await testEmailConnection(input)
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function syncNow(id: string): Promise<void> {
    lastError.value = null
    try {
      await syncEmailAccountNow(id)
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  return {
    accounts,
    loading,
    saving,
    lastError,
    fetchAccounts,
    createAccount,
    updateAccount,
    toggleAccount,
    removeAccount,
    testConnection,
    syncNow,
  }
})
