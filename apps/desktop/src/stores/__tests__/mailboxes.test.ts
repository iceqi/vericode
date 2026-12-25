import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { EmailAccount } from '@/services/ipc'

const ipcMocks = vi.hoisted(() => ({
  listEmailAccounts: vi.fn(),
  createEmailAccount: vi.fn(),
  updateEmailAccount: vi.fn(),
  setEmailAccountEnabled: vi.fn(),
  deleteEmailAccount: vi.fn(),
}))

vi.mock('@/services/ipc', () => ipcMocks)

import { useMailboxStore } from '@/stores/mailboxes'

function makeAccount(overrides: Partial<EmailAccount> = {}): EmailAccount {
  return {
    id: 'acc-1',
    name: 'Work Mail',
    emailAddress: 'work@example.com',
    imapHost: 'imap.example.com',
    imapPort: 993,
    securityMode: 'tls',
    proxyMode: 'none',
    proxyHost: null,
    proxyPort: null,
    username: 'work@example.com',
    hasPassword: true,
    enabled: true,
    listenStatus: 'idle',
    lastError: null,
    createdAt: '2026-12-25T08:00:00Z',
    updatedAt: '2026-12-25T08:00:00Z',
    ...overrides,
  }
}

describe('useMailboxStore', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    setActivePinia(createPinia())
  })

  it('supports list, create, update, toggle, and delete lifecycle', async () => {
    const initial = makeAccount()
    ipcMocks.listEmailAccounts.mockResolvedValueOnce([initial])
    ipcMocks.createEmailAccount.mockResolvedValueOnce(
      makeAccount({ id: 'acc-2', name: 'Personal', emailAddress: 'me@example.com' }),
    )
    ipcMocks.updateEmailAccount.mockResolvedValueOnce(
      makeAccount({ id: 'acc-2', name: 'Personal Updated', emailAddress: 'me@example.com' }),
    )
    ipcMocks.setEmailAccountEnabled.mockResolvedValueOnce(
      makeAccount({ id: 'acc-2', name: 'Personal Updated', enabled: false, listenStatus: 'disabled' }),
    )
    ipcMocks.deleteEmailAccount.mockResolvedValueOnce(undefined)

    const store = useMailboxStore()
    await store.fetchAccounts()
    expect(store.accounts).toHaveLength(1)

    await store.createAccount({
      name: 'Personal',
      emailAddress: 'me@example.com',
      imapHost: 'imap.example.com',
      imapPort: 993,
      securityMode: 'tls',
      username: 'me@example.com',
      password: 'app-password',
      enabled: true,
    })
    expect(store.accounts).toHaveLength(2)
    expect(store.accounts[0].id).toBe('acc-2')

    await store.updateAccount({
      id: 'acc-2',
      name: 'Personal Updated',
      emailAddress: 'me@example.com',
      imapHost: 'imap.example.com',
      imapPort: 993,
      securityMode: 'tls',
      username: 'me@example.com',
      enabled: true,
    })
    expect(store.accounts[0].name).toBe('Personal Updated')

    await store.toggleAccount('acc-2', false)
    expect(store.accounts[0].enabled).toBe(false)
    expect(store.accounts[0].listenStatus).toBe('disabled')

    await store.removeAccount('acc-2')
    expect(store.accounts).toHaveLength(1)
    expect(store.accounts[0].id).toBe('acc-1')
  })
})
