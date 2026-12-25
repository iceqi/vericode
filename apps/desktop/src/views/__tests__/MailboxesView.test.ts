import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import { i18n } from '@/i18n'
import MailboxesView from '@/views/MailboxesView.vue'

const ipcMocks = vi.hoisted(() => ({
  isDesktopRuntime: vi.fn(() => true),
  getAppBootstrap: vi.fn(),
  listEmailAccounts: vi.fn(async () => []),
  createEmailAccount: vi.fn(async (input: Record<string, unknown>) => ({
    id: 'acc-new',
    ...input,
    hasPassword: true,
    listenStatus: 'idle',
    lastError: null,
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
  })),
  updateEmailAccount: vi.fn(),
  setEmailAccountEnabled: vi.fn(),
  deleteEmailAccount: vi.fn(),
  testEmailConnection: vi.fn(),
  syncEmailAccountNow: vi.fn(),
}))

vi.mock('@/services/ipc', () => ipcMocks)

describe('MailboxesView dialog form submission', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    document.body.innerHTML = ''
    setActivePinia(createPinia())
  })

  it('reads filled ZInput fields and submits createEmailAccount cleanly', async () => {
    const root = document.createElement('div')
    document.body.appendChild(root)

    const pinia = createPinia()
    setActivePinia(pinia)
    const app = createApp(MailboxesView)
    app.use(pinia)
    app.use(i18n)
    app.mount(root)
    await nextTick()

    // Click "添加邮箱" button
    const addBtn = Array.from(document.querySelectorAll('button')).find(b =>
      b.textContent?.includes('添加邮箱') || b.textContent?.includes('Add mailbox'),
    )
    expect(addBtn).toBeTruthy()
    addBtn!.click()
    await nextTick()
    await nextTick()

    const inputs = Array.from(document.querySelectorAll('.z-dialog input')) as HTMLInputElement[]
    expect(inputs.length).toBeGreaterThanOrEqual(4)

    // Simulate typing email, name, host, port, username, password
    const setVal = (el: HTMLInputElement, val: string) => {
      el.value = val
      el.dispatchEvent(new Event('input', { bubbles: true }))
      el.dispatchEvent(new Event('change', { bubbles: true }))
    }

    const emailInput = inputs.find(i => i.placeholder.includes('@'))!
    const hostInput = inputs.find(i => i.placeholder.includes('imap.'))!
    const pwInput = inputs.find(i => i.type === 'password')!

    expect(emailInput).toBeTruthy()
    expect(hostInput).toBeTruthy()
    expect(pwInput).toBeTruthy()

    setVal(emailInput, 'user@example.com')
    setVal(hostInput, 'imap.example.com')
    setVal(pwInput, 'secret-pass')
    await nextTick()

    const saveBtn = Array.from(document.querySelectorAll('.z-dialog button')).find(b =>
      b.textContent?.includes('保存') || b.textContent?.includes('Save'),
    ) as HTMLButtonElement | undefined
    expect(saveBtn).toBeTruthy()
    saveBtn!.click()
    await nextTick()
    await nextTick()

    expect(ipcMocks.createEmailAccount).toHaveBeenCalledTimes(1)
    expect(ipcMocks.createEmailAccount).toHaveBeenCalledWith(
      expect.objectContaining({
        emailAddress: 'user@example.com',
        imapHost: 'imap.example.com',
        username: 'user@example.com',
        password: 'secret-pass',
      }),
    )

    app.unmount()
  })

  it('compiles every i18n message key across all locales without syntax errors', () => {
    const locales = ['zh-Hans', 'zh-Hant', 'en'] as const
    const walkKeys = (obj: Record<string, unknown>, prefix = ''): string[] =>
      Object.entries(obj).flatMap(([k, v]) => {
        const key = prefix ? `${prefix}.${k}` : k
        if (v && typeof v === 'object' && !Array.isArray(v)) {
          return walkKeys(v as Record<string, unknown>, key)
        }
        return [key]
      })

    for (const locale of locales) {
      i18n.global.locale.value = locale
      const messages = i18n.global.getLocaleMessage(locale) as Record<string, unknown>
      for (const key of walkKeys(messages)) {
        expect(() => i18n.global.t(key)).not.toThrow()
      }
    }
    i18n.global.locale.value = 'zh-Hans'
  })
})
