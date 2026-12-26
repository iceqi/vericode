import { defineStore } from 'pinia'
import { ref } from 'vue'
import { type AppError, normalizeAppError } from '@/services/errors'
import {
  copyTotpCode,
  createTotpAccount,
  type CreateTotpAccountInput,
  deleteTotpAccount,
  isDesktopRuntime,
  listTotpAccounts,
  type TotpAccount,
  type TotpAlgorithm,
  updateTotpAccount,
  type UpdateTotpAccountInput,
} from '@/services/ipc'

export interface ParsedClientOtpAuth {
  name: string
  issuer: string
  accountName: string
  secret: string
  digits: number
  periodSecs: number
  algorithm: TotpAlgorithm
}

export function parseClientOtpAuthUri(raw: string): ParsedClientOtpAuth | null {
  const trimmed = raw.trim()
  if (!trimmed.toLowerCase().startsWith('otpauth://totp/')) {
    return null
  }
  try {
    const url = new URL(trimmed)
    const rawLabel = decodeURIComponent(url.pathname.replace(/^\/+/, ''))
    let issuer = ''
    let accountName = rawLabel
    const colonIdx = rawLabel.indexOf(':')
    if (colonIdx > 0) {
      issuer = rawLabel.slice(0, colonIdx).trim()
      accountName = rawLabel.slice(colonIdx + 1).trim()
    }

    const qIssuer = url.searchParams.get('issuer')?.trim()
    if (qIssuer) {
      issuer = qIssuer
    }
    const secret = url.searchParams.get('secret')?.trim() ?? ''
    if (!secret) {
      return null
    }
    const digitsRaw = Number(url.searchParams.get('digits') ?? '6')
    const digits = digitsRaw === 8 ? 8 : 6
    const periodRaw = Number(url.searchParams.get('period') ?? '30')
    const periodSecs = Number.isFinite(periodRaw) && periodRaw >= 10 && periodRaw <= 120
      ? Math.round(periodRaw)
      : 30
    const algRaw = (url.searchParams.get('algorithm') ?? 'SHA1').toUpperCase()
    const algorithm: TotpAlgorithm = algRaw === 'SHA256'
      ? 'SHA256'
      : algRaw === 'SHA512'
        ? 'SHA512'
        : 'SHA1'

    return {
      name: issuer || accountName || 'Google Authenticator',
      issuer,
      accountName,
      secret,
      digits,
      periodSecs,
      algorithm,
    }
  }
  catch {
    return null
  }
}

export function formatTotpCode(code: string | null): string {
  if (!code) {
    return '------'
  }
  if (code.length === 6) {
    return `${code.slice(0, 3)} ${code.slice(3)}`
  }
  if (code.length === 8) {
    return `${code.slice(0, 4)} ${code.slice(4)}`
  }
  return code
}

export function totpRemainingFor(periodSecs: number, nowMs: number): number {
  const period = Math.max(10, Math.min(120, periodSecs || 30))
  const sec = Math.floor(nowMs / 1000)
  return period - (sec % period)
}

export function totpPercentFor(periodSecs: number, nowMs: number): number {
  const period = Math.max(10, Math.min(120, periodSecs || 30))
  const rem = totpRemainingFor(period, nowMs)
  return Math.max(0, Math.min(100, Math.round((rem / period) * 100)))
}

export const useTotpStore = defineStore('totp', () => {
  const accounts = ref<TotpAccount[]>([])
  const loading = ref(false)
  const saving = ref(false)
  const lastError = ref<AppError | null>(null)
  const nowMs = ref<number>(Date.now())

  let clockTimer: ReturnType<typeof setInterval> | null = null
  let lastBucketKey = ''

  function startClock(): void {
    if (clockTimer) {
      return
    }
    nowMs.value = Date.now()
    lastBucketKey = computeBucketKey(nowMs.value)
    clockTimer = setInterval(() => {
      nowMs.value = Date.now()
      const nextKey = computeBucketKey(nowMs.value)
      if (nextKey !== lastBucketKey) {
        lastBucketKey = nextKey
        if (accounts.value.length > 0 && isDesktopRuntime()) {
          void fetchAccounts(true)
        }
      }
    }, 1000)
  }

  function stopClock(): void {
    if (clockTimer) {
      clearInterval(clockTimer)
      clockTimer = null
    }
  }

  function computeBucketKey(tsMs: number): string {
    const sec = Math.floor(tsMs / 1000)
    if (accounts.value.length === 0) {
      return String(Math.floor(sec / 30))
    }
    const periods = Array.from(new Set(accounts.value.map(a => a.periodSecs || 30))).sort()
    return periods.map(p => `${p}:${Math.floor(sec / p)}`).join('|')
  }

  async function fetchAccounts(silent = false): Promise<void> {
    if (!isDesktopRuntime()) {
      accounts.value = []
      lastError.value = null
      return
    }
    if (!silent) {
      loading.value = true
    }
    try {
      accounts.value = await listTotpAccounts()
      lastError.value = null
      nowMs.value = Date.now()
      lastBucketKey = computeBucketKey(nowMs.value)
    }
    catch (error) {
      lastError.value = normalizeAppError(error)
    }
    finally {
      if (!silent) {
        loading.value = false
      }
    }
  }

  async function createAccount(input: CreateTotpAccountInput): Promise<TotpAccount> {
    saving.value = true
    try {
      const created = await createTotpAccount(input)
      await fetchAccounts(true)
      return created
    }
    finally {
      saving.value = false
    }
  }

  async function updateAccount(input: UpdateTotpAccountInput): Promise<TotpAccount> {
    saving.value = true
    try {
      const updated = await updateTotpAccount(input)
      await fetchAccounts(true)
      return updated
    }
    finally {
      saving.value = false
    }
  }

  async function removeAccount(id: string): Promise<void> {
    saving.value = true
    try {
      await deleteTotpAccount(id)
      accounts.value = accounts.value.filter(item => item.id !== id)
    }
    finally {
      saving.value = false
    }
  }

  async function copyCode(account: TotpAccount): Promise<TotpAccount> {
    if (isDesktopRuntime()) {
      const latest = await copyTotpCode(account.id)
      const idx = accounts.value.findIndex(item => item.id === latest.id)
      if (idx >= 0) {
        accounts.value[idx] = latest
      }
      return latest
    }
    if (account.currentCode && typeof navigator !== 'undefined' && navigator.clipboard) {
      await navigator.clipboard.writeText(account.currentCode)
    }
    return account
  }

  return {
    accounts,
    loading,
    saving,
    lastError,
    nowMs,
    startClock,
    stopClock,
    fetchAccounts,
    createAccount,
    updateAccount,
    removeAccount,
    copyCode,
  }
})
