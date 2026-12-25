import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { OtpRecord } from '@/services/ipc'

const ipcMocks = vi.hoisted(() => ({
  listOtpRecords: vi.fn(),
  copyOtpCode: vi.fn(),
  deleteOtpRecord: vi.fn(),
  cleanupExpiredOtps: vi.fn(),
  previewNotchHud: vi.fn(),
  previewOtpPopup: vi.fn(),
  isDesktopRuntime: vi.fn(() => true),
}))

vi.mock('@/services/ipc', () => ipcMocks)

import {
  formatCountdown,
  formatOtpDisplay,
  remainingPercentFor,
  remainingSecondsFor,
  useOtpStore,
} from '@/stores/otps'

describe('useOtpStore & OTP helpers', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    setActivePinia(createPinia())
  })

  it('formats codes, countdowns, and remaining percentage cleanly', () => {
    expect(formatOtpDisplay('583921')).toBe('583 921')
    expect(formatOtpDisplay('12345678')).toBe('1234 5678')
    expect(formatCountdown(125)).toBe('02:05')

    const start = Date.parse('2026-12-25T10:00:00Z')
    const end = Date.parse('2026-12-25T10:10:00Z')
    const mid = Date.parse('2026-12-25T10:05:00Z')
    const rec = {
      receivedAt: new Date(start).toISOString(),
      expiresAt: new Date(end).toISOString(),
    }
    expect(remainingSecondsFor(rec, mid)).toBe(300)
    expect(remainingPercentFor(rec, mid)).toBe(50)
  })

  it('filters active records by source and marks records copied', async () => {
    const now = Date.now()
    const emailOtp: OtpRecord = {
      id: 'otp-1',
      code: '583921',
      sourceType: 'email',
      sourceName: 'Work Mail',
      sender: 'security@example.com',
      subject: 'Login Code',
      receivedAt: new Date(now).toISOString(),
      expiresAt: new Date(now + 300_000).toISOString(),
      copied: false,
      emailAccountId: 'acc-1',
      ruleId: null,
    }
    const smsOtp: OtpRecord = {
      ...emailOtp,
      id: 'otp-2',
      code: '492018',
      sourceType: 'sms',
      sourceName: 'Pixel',
    }
    const expiredOtp: OtpRecord = {
      ...emailOtp,
      id: 'otp-3',
      expiresAt: new Date(now - 10_000).toISOString(),
    }

    ipcMocks.listOtpRecords.mockResolvedValueOnce([emailOtp, smsOtp, expiredOtp])
    ipcMocks.copyOtpCode.mockResolvedValueOnce(undefined)

    const store = useOtpStore()
    await store.fetchRecords()
    expect(store.activeRecords).toHaveLength(2)

    store.sourceFilter = 'sms'
    expect(store.filteredRecords).toHaveLength(1)
    expect(store.latestRecord?.id).toBe('otp-2')

    await store.copyRecord(smsOtp)
    expect(store.latestRecord?.copied).toBe(true)
  })
})
