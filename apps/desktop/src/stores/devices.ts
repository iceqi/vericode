import { defineStore } from 'pinia'
import { ref } from 'vue'
import { type AppError, normalizeAppError } from '@/services/errors'
import {
  cancelDevicePairing,
  getLanServerStatus,
  type LanServerStatus,
  listNetworkInterfaces,
  listPairedDevices,
  type NetworkInterfaceInfo,
  type PairedDevice,
  type PairingSessionInfo,
  restartLanServer,
  revokeDevice,
  setDeviceAllowReceive,
  startDevicePairing,
} from '@/services/ipc'

export const useDevicesStore = defineStore('devices', () => {
  const devices = ref<PairedDevice[]>([])
  const lanStatus = ref<LanServerStatus | null>(null)
  const interfaces = ref<NetworkInterfaceInfo[]>([])
  const pairingSession = ref<PairingSessionInfo | null>(null)
  const loading = ref(false)
  const pairingLoading = ref(false)
  const lastError = ref<AppError | null>(null)

  async function fetchAll(): Promise<void> {
    loading.value = true
    lastError.value = null
    try {
      const [deviceList, status, ifaceList] = await Promise.all([
        listPairedDevices(),
        getLanServerStatus(),
        listNetworkInterfaces(),
      ])
      devices.value = deviceList
      lanStatus.value = status
      interfaces.value = ifaceList
    }
    catch (error) {
      lastError.value = normalizeAppError(error)
    }
    finally {
      loading.value = false
    }
  }

  async function restartServer(): Promise<LanServerStatus> {
    lastError.value = null
    try {
      const status = await restartLanServer()
      lanStatus.value = status
      return status
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function beginPairing(): Promise<PairingSessionInfo> {
    pairingLoading.value = true
    lastError.value = null
    try {
      const session = await startDevicePairing()
      pairingSession.value = session
      lanStatus.value = await getLanServerStatus()
      return session
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
    finally {
      pairingLoading.value = false
    }
  }

  async function stopPairing(): Promise<void> {
    pairingSession.value = null
    try {
      await cancelDevicePairing()
    }
    catch {
      // Best effort cleanup.
    }
  }

  async function toggleReceive(id: string, allowReceive: boolean): Promise<PairedDevice> {
    lastError.value = null
    try {
      const updated = await setDeviceAllowReceive(id, allowReceive)
      devices.value = devices.value.map(d => (d.id === updated.id ? updated : d))
      return updated
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  async function revoke(id: string): Promise<void> {
    lastError.value = null
    try {
      await revokeDevice(id)
      devices.value = devices.value.filter(d => d.id !== id)
    }
    catch (error) {
      const normalized = normalizeAppError(error)
      lastError.value = normalized
      throw normalized
    }
  }

  return {
    devices,
    lanStatus,
    interfaces,
    pairingSession,
    loading,
    pairingLoading,
    lastError,
    fetchAll,
    restartServer,
    beginPairing,
    stopPairing,
    toggleReceive,
    revoke,
  }
})
