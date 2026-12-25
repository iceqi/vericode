import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { type AppError, normalizeAppError } from '@/services/errors'
import {
  cleanupExpiredOtps,
  copyOtpCode,
  deleteOtpRecord,
  isDesktopRuntime,
  listOtpRecords,
  type OtpRecord,
  type OtpSourceType,
  previewNotchHud,
  previewOtpPopup,
} from '@/services/ipc'

export type OtpSourceFilter = 'all' | OtpSourceType

export function formatOtpDisplay(code: string): string {
  const clean = code.trim()
  if (clean.length === 6) {
    return `${clean.slice(0, 3)} ${clean.slice(3)}`
  }
  if (clean.length === 8) {
    return `${clean.slice(0, 4)} ${clean.slice(4)}`
  }
  return clean
}

export function remainingSecondsFor(record: Pick<OtpRecord, 'expiresAt'>, nowMs: number): number {
  const expiresMs = Date.parse(record.expiresAt)
  if (Number.isNaN(expiresMs)) {
    return 0
  }
  return Math.max(0, Math.floor((expiresMs - nowMs) / 1000))
}

export function remainingPercentFor(
  record: Pick<OtpRecord, 'receivedAt' | 'expiresAt'>,
  nowMs: number,
): number {
  const startMs = Date.parse(record.receivedAt)
  const endMs = Date.parse(record.expiresAt)
  if (Number.isNaN(startMs) || Number.isNaN(endMs) || endMs <= startMs) {
    return 0
  }
  const ratio = ((endMs - nowMs) / (endMs - startMs)) * 100
  return Math.max(0, Math.min(100, Math.round(ratio)))
}

export function formatCountdown(totalSeconds: number): string {
  const clamped = Math.max(0, totalSeconds)
  const mins = Math.floor(clamped / 60)
  const secs = clamped % 60
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
}

export const useOtpStore = defineStore('otps', () => {
  const records = ref<OtpRecord[]>([])
  const loading = ref(false)
  const sourceFilter = ref<OtpSourceFilter>('all')
  const lastError = ref<AppError | null>(null)
  const nowMs = ref<number>(Date.now())

  let clockTimer: ReturnType<typeof setInterval> | null = null
  const unlisteners: UnlistenFn[] = []
  let subscribed = false

  const activeRecords = computed(() =>
    records.value.filter(item => remainingSecondsFor(item, nowMs.value) > 0),
  )

  const filteredRecords = computed(() => {
    if (sourceFilter.value === 'all') {
      return activeRecords.value
    }
    return activeRecords.value.filter(item => item.sourceType === sourceFilter.value)
  })

  const latestRecord = computed<OtpRecord | null>(() => filteredRecords.value[0] ?? null)

  function startClock(): void {
    if (clockTimer !== null) {
      return
    }
    nowMs.value = Date.now()
    clockTimer = setInterval(() => {
      nowMs.value = Date.now()
    }, 1000)
  }

  function stopClock(): void {
    if (clockTimer !== null) {
      clearInterval(clockTimer)
      clockTimer = null
    }
  }

  async function fetchRecords(): Promise<void> {
    loading.value = true
    lastError.value = null
    try {
      records.value = await listOtpRecords(50)
      nowMs.value = Date.now()
    }
    catch (error) {
      lastError.value = normalizeAppError(error)
    }
    finally {
      loading.value = false
    }
  }

  async function copyRecord(record: OtpRecord): Promise<void> {
    lastError.value = null
    try {
      if (isDesktopRuntime()) {
        await copyOtpCode(record.id)
      }
      else if (typeof navigator !== 'undefined' && navigator.clipboard) {
        await navigator.clipboard.writeText(record.code)
      }
      records.value = records.value.map(item =>
        item.id === record.id ? { ...item, copied: true } : item,
      )
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function removeRecord(id: string): Promise<void> {
    lastError.value = null
    try {
      await deleteOtpRecord(id)
      records.value = records.value.filter(item => item.id !== id)
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function purgeExpired(): Promise<number> {
    lastError.value = null
    try {
      const count = await cleanupExpiredOtps()
      await fetchRecords()
      return count
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function triggerNotchPreview(): Promise<OtpRecord> {
    lastError.value = null
    try {
      return await previewNotchHud()
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function triggerPopupPreview(): Promise<OtpRecord> {
    lastError.value = null
    try {
      return await previewOtpPopup()
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function subscribeDesktopEvents(): Promise<void> {
    if (subscribed || !isDesktopRuntime()) {
      return
    }
    subscribed = true
    try {
      const unlistenReceived = await listen<OtpRecord>('otp:received', (event) => {
        const incoming = event.payload
        const rest = records.value.filter(item => item.id !== incoming.id)
        records.value = [incoming, ...rest]
        nowMs.value = Date.now()
      })
      const unlistenUpdated = await listen('otp:updated', () => {
        void fetchRecords()
      })
      const unlistenExpired = await listen('otp:expired', () => {
        void fetchRecords()
      })
      unlisteners.push(unlistenReceived, unlistenUpdated, unlistenExpired)
    }
    catch {
      subscribed = false
    }
  }

  function disposeDesktopEvents(): void {
    while (unlisteners.length > 0) {
      const fn = unlisteners.pop()
      fn?.()
    }
    subscribed = false
  }

  return {
    records,
    loading,
    sourceFilter,
    lastError,
    nowMs,
    activeRecords,
    filteredRecords,
    latestRecord,
    startClock,
    stopClock,
    fetchRecords,
    copyRecord,
    removeRecord,
    purgeExpired,
    triggerNotchPreview,
    triggerPopupPreview,
    subscribeDesktopEvents,
    disposeDesktopEvents,
  }
})
