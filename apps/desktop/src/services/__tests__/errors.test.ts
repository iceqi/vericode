import { describe, expect, it } from 'vitest'
import { AppError, normalizeAppError } from '@/services/errors'

describe('normalizeAppError', () => {
  it('preserves structured Rust ErrorEnvelope objects', () => {
    const normalized = normalizeAppError({
      code: 'INVALID_INPUT',
      message: 'Ping message must not be empty',
      retryable: false,
    })

    expect(normalized).toBeInstanceOf(AppError)
    expect(normalized.code).toBe('INVALID_INPUT')
    expect(normalized.message).toBe('Ping message must not be empty')
    expect(normalized.retryable).toBe(false)
  })

  it('parses JSON-serialized ErrorEnvelope strings', () => {
    const normalized = normalizeAppError(
      JSON.stringify({ code: 'NETWORK_ERROR', message: 'timeout', retryable: true }),
    )

    expect(normalized.code).toBe('NETWORK_ERROR')
    expect(normalized.retryable).toBe(true)
  })

  it('wraps unknown errors without leaking undefined values', () => {
    const normalized = normalizeAppError(null, 'fallback')
    expect(normalized.code).toBe('UNKNOWN_ERROR')
    expect(normalized.message).toBe('fallback')
  })
})
