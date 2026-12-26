import { describe, expect, it } from 'vitest'
import { formatTotpCode, parseClientOtpAuthUri, totpPercentFor, totpRemainingFor } from '../totp'

describe('totp store helpers', () => {
  it('parses otpauth://totp URIs accurately', () => {
    const parsed = parseClientOtpAuthUri(
      'otpauth://totp/Google:alex%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Google&digits=6&period=30&algorithm=SHA1',
    )
    expect(parsed).toEqual({
      name: 'Google',
      issuer: 'Google',
      accountName: 'alex@example.com',
      secret: 'JBSWY3DPEHPK3PXP',
      digits: 6,
      periodSecs: 30,
      algorithm: 'SHA1',
    })
    expect(parseClientOtpAuthUri('JBSWY3DPEHPK3PXP')).toBeNull()
  })

  it('formats 6-digit and 8-digit TOTP codes and computes remaining countdown', () => {
    expect(formatTotpCode('482910')).toBe('482 910')
    expect(formatTotpCode('12345678')).toBe('1234 5678')
    expect(formatTotpCode(null)).toBe('------')
    expect(totpRemainingFor(30, 59_000)).toBe(1)
    expect(totpRemainingFor(30, 60_000)).toBe(30)
    expect(totpPercentFor(30, 45_000)).toBe(50)
  })
})
