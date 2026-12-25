import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { PairedDevice } from '@/services/ipc'

const ipcMocks = vi.hoisted(() => ({
  listPairedDevices: vi.fn(),
  getLanServerStatus: vi.fn(),
  listNetworkInterfaces: vi.fn(),
  restartLanServer: vi.fn(),
  startDevicePairing: vi.fn(),
  cancelDevicePairing: vi.fn(),
  setDeviceAllowReceive: vi.fn(),
  revokeDevice: vi.fn(),
}))

vi.mock('@/services/ipc', () => ipcMocks)

import { useDevicesStore } from '@/stores/devices'

const sampleDevice: PairedDevice = {
  id: 'dev-1',
  name: 'Pixel 9',
  platform: 'android',
  lastIp: '192.168.1.42',
  allowReceive: true,
  online: true,
  lastSeenAt: '2026-12-25T10:00:00Z',
  createdAt: '2026-12-25T09:00:00Z',
  updatedAt: '2026-12-25T10:00:00Z',
}

describe('useDevicesStore', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    setActivePinia(createPinia())
  })

  it('loads LAN status, toggles receive permission, and revokes devices', async () => {
    ipcMocks.listPairedDevices.mockResolvedValueOnce([sampleDevice])
    ipcMocks.getLanServerStatus.mockResolvedValueOnce({
      running: true,
      bindAddress: '0.0.0.0',
      port: 18765,
      advertisedIps: ['192.168.1.10'],
      mdnsActive: true,
      udpDiscoveryActive: true,
      certFingerprint: 'aabbcc',
      lastError: null,
    })
    ipcMocks.listNetworkInterfaces.mockResolvedValueOnce([])
    ipcMocks.setDeviceAllowReceive.mockResolvedValueOnce({ ...sampleDevice, allowReceive: false })
    ipcMocks.revokeDevice.mockResolvedValueOnce(undefined)

    const store = useDevicesStore()
    await store.fetchAll()
    expect(store.devices).toHaveLength(1)
    expect(store.lanStatus?.running).toBe(true)

    await store.toggleReceive('dev-1', false)
    expect(store.devices[0].allowReceive).toBe(false)

    await store.revoke('dev-1')
    expect(store.devices).toHaveLength(0)
  })
})
