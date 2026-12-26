import { invoke, isTauri } from '@tauri-apps/api/core'
import { AppError, normalizeAppError } from './errors'

export type ModuleState = 'ready' | 'idle' | 'degraded' | 'stopped'

export interface ModuleHealth {
  module: string
  state: ModuleState
  detail: string | null
}

export interface AppBootstrapInfo {
  appName: string
  appVersion: string
  platform: string
  arch: string
  hasNotch: boolean
  lanDefaultPort: number
  otpDefaultTtlMinutes: number
  serverTimeUtc: string
  modules: ModuleHealth[]
}

export interface PingRequest {
  message: string
}

export interface PingResponse {
  echo: string
  serverTimeUtc: string
}

export type EmailSecurityMode = 'tls' | 'start_tls' | 'none'
export type EmailProxyMode = 'none' | 'http' | 'socks5'

export type EmailSyncStatus =
  | 'idle'
  | 'connecting'
  | 'listening'
  | 'polling'
  | 'error'
  | 'disabled'

export interface EmailAccount {
  id: string
  name: string
  emailAddress: string
  imapHost: string
  imapPort: number
  securityMode: EmailSecurityMode
  proxyMode: EmailProxyMode
  proxyHost: string | null
  proxyPort: number | null
  username: string
  hasPassword: boolean
  enabled: boolean
  listenStatus: EmailSyncStatus
  lastError: string | null
  createdAt: string
  updatedAt: string
}

export interface CreateEmailAccountInput {
  name: string
  emailAddress: string
  imapHost: string
  imapPort: number
  securityMode: EmailSecurityMode
  proxyMode?: EmailProxyMode
  proxyHost?: string | null
  proxyPort?: number | null
  username: string
  password: string
  enabled: boolean
}

export interface UpdateEmailAccountInput {
  id: string
  name: string
  emailAddress: string
  imapHost: string
  imapPort: number
  securityMode: EmailSecurityMode
  proxyMode?: EmailProxyMode
  proxyHost?: string | null
  proxyPort?: number | null
  username: string
  password?: string
  enabled: boolean
}

export type NetworkBindMode = 'auto' | 'all_ipv4' | 'interface' | 'manual_ip'
export type LogLevel = 'error' | 'warn' | 'info' | 'debug'

export interface AppSettings {
  autoLaunch: boolean
  notificationsEnabled: boolean
  popupEnabled: boolean
  soundEnabled: boolean
  notchHudEnabled: boolean
  otpRetentionMinutes: number
  lanPort: number
  networkBindMode: NetworkBindMode
  networkBindValue: string | null
  logLevel: LogLevel
  dataDir: string
}

export interface UpdateAppSettingsInput {
  autoLaunch: boolean
  notificationsEnabled: boolean
  popupEnabled: boolean
  soundEnabled: boolean
  notchHudEnabled: boolean
  otpRetentionMinutes: number
  lanPort: number
  networkBindMode: NetworkBindMode
  networkBindValue: string | null
  logLevel: LogLevel
}

export function isDesktopRuntime(): boolean {
  return isTauri()
}

async function invokeCommand<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isDesktopRuntime()) {
    throw new AppError({
      code: 'IPC_UNAVAILABLE',
      message: 'Tauri desktop runtime is unavailable',
      retryable: false,
    })
  }

  try {
    return await invoke<T>(command, args)
  }
  catch (error) {
    throw normalizeAppError(error)
  }
}

export function getAppBootstrap(): Promise<AppBootstrapInfo> {
  return invokeCommand<AppBootstrapInfo>('get_app_bootstrap')
}

export function pingBackend(request: PingRequest): Promise<PingResponse> {
  return invokeCommand<PingResponse>('ping_backend', { request })
}

export function getAppSettings(): Promise<AppSettings> {
  return invokeCommand<AppSettings>('get_app_settings')
}

export function updateAppSettings(input: UpdateAppSettingsInput): Promise<AppSettings> {
  return invokeCommand<AppSettings>('update_app_settings', { input })
}

export function listEmailAccounts(): Promise<EmailAccount[]> {
  return invokeCommand<EmailAccount[]>('list_email_accounts')
}

export function createEmailAccount(input: CreateEmailAccountInput): Promise<EmailAccount> {
  return invokeCommand<EmailAccount>('create_email_account', { input })
}

export function updateEmailAccount(input: UpdateEmailAccountInput): Promise<EmailAccount> {
  return invokeCommand<EmailAccount>('update_email_account', { input })
}

export function setEmailAccountEnabled(id: string, enabled: boolean): Promise<EmailAccount> {
  return invokeCommand<EmailAccount>('set_email_account_enabled', {
    request: { id, enabled },
  })
}

export interface EmailConnectionTestInput {
  accountId?: string
  imapHost?: string
  imapPort?: number
  securityMode?: EmailSecurityMode
  proxyMode?: EmailProxyMode
  proxyHost?: string | null
  proxyPort?: number | null
  username?: string
  password?: string
}

export interface EmailConnectionTestResult {
  ok: boolean
  supportsIdle: boolean
  mailboxExists: number
  latencyMs: number
  message: string
}

export type OtpSourceType = 'email' | 'sms'

export interface OtpRecord {
  id: string
  code: string
  sourceType: OtpSourceType
  sourceName: string
  sender: string
  subject: string | null
  receivedAt: string
  expiresAt: string
  copied: boolean
  emailAccountId: string | null
  ruleId: string | null
}

export function deleteEmailAccount(id: string): Promise<void> {
  return invokeCommand<void>('delete_email_account', { id })
}

export function testEmailConnection(
  input: EmailConnectionTestInput,
): Promise<EmailConnectionTestResult> {
  return invokeCommand<EmailConnectionTestResult>('test_email_connection', { input })
}

export function syncEmailAccountNow(id: string): Promise<void> {
  return invokeCommand<void>('sync_email_account_now', { id })
}

export function listOtpRecords(limit = 50): Promise<OtpRecord[]> {
  return invokeCommand<OtpRecord[]>('list_otp_records', { limit })
}

export function markOtpCopied(id: string): Promise<void> {
  return invokeCommand<void>('mark_otp_copied', { id })
}

export function copyOtpCode(id: string): Promise<void> {
  return invokeCommand<void>('copy_otp_code', { id })
}

export function deleteOtpRecord(id: string): Promise<void> {
  return invokeCommand<void>('delete_otp_record', { id })
}

export function cleanupExpiredOtps(): Promise<number> {
  return invokeCommand<number>('cleanup_expired_otps')
}

export function getNotchOtp(): Promise<OtpRecord | null> {
  return invokeCommand<OtpRecord | null>('get_notch_otp')
}

export function hideNotchHud(): Promise<void> {
  return invokeCommand<void>('hide_notch_hud')
}

export function previewNotchHud(): Promise<OtpRecord> {
  return invokeCommand<OtpRecord>('preview_notch_hud')
}

export function getPopupOtp(): Promise<OtpRecord | null> {
  return invokeCommand<OtpRecord | null>('get_popup_otp')
}

export function hideOtpPopup(): Promise<void> {
  return invokeCommand<void>('hide_otp_popup')
}

export function previewOtpPopup(): Promise<OtpRecord> {
  return invokeCommand<OtpRecord>('preview_otp_popup')
}

export function playNotificationSound(): Promise<void> {
  return invokeCommand<void>('play_notification_sound')
}

export function openMainWindow(): Promise<void> {
  return invokeCommand<void>('open_main_window')
}

export type AiProviderKind = 'open_ai_compatible' | 'ollama'
export type RuleStatus = 'pending_review' | 'enabled' | 'disabled'
export type CodeType = 'numeric' | 'alphanumeric'

export interface AiProvider {
  id: string
  name: string
  kind: AiProviderKind
  baseUrl: string
  hasApiKey: boolean
  model: string
  timeoutSecs: number
  maxRetries: number
  enabled: boolean
  autoLearn: boolean
  autoEnableRule: boolean
  createdAt: string
  updatedAt: string
}

export interface CreateAiProviderInput {
  name: string
  kind: AiProviderKind
  baseUrl: string
  apiKey?: string
  model: string
  timeoutSecs: number
  maxRetries: number
  enabled: boolean
  autoLearn: boolean
  autoEnableRule: boolean
}

export interface UpdateAiProviderInput extends CreateAiProviderInput {
  id: string
}

export interface AiConnectionTestInput {
  providerId?: string
  kind?: AiProviderKind
  baseUrl?: string
  apiKey?: string
  model?: string
  timeoutSecs?: number
}

export interface AiConnectionTestResult {
  ok: boolean
  latencyMs: number
  model: string
  message: string
}

export interface RuleMatchCondition {
  sender_pattern: string | null
  subject_pattern: string | null
  body_anchors: string[]
}

export interface RuleExtractConfig {
  pattern: string
  capture_group: number
  code_type: CodeType
  code_length: number | null
}

export interface ParsingRuleSummary {
  id: string
  ruleName: string
  sourceLabel: string
  senderPattern: string | null
  status: RuleStatus
  currentVersion: number
  hitCount: number
  failCount: number
  learnCount: number
  lastHitAt: string | null
  createdSource: string
  createdAt: string
  updatedAt: string
  matchCond: RuleMatchCondition
  extract: RuleExtractConfig
  expiresMinutes: number | null
  confidence: number
}

export interface ParsingRuleVersion {
  id: string
  ruleId: string
  version: number
  matchCond: RuleMatchCondition
  extract: RuleExtractConfig
  expiresMinutes: number | null
  confidence: number
  createdSource: string
  createdAt: string
}

export interface SaveParsingRuleInput {
  id?: string
  ruleName: string
  sourceLabel: string
  status: RuleStatus
  matchCond: RuleMatchCondition
  extract: RuleExtractConfig
  expiresMinutes: number | null
  confidence: number
  createdSource: string
}

export interface TestParsingRuleInput {
  ruleId?: string
  ruleName?: string
  matchCond?: RuleMatchCondition
  extract?: RuleExtractConfig
  expiresMinutes?: number | null
  confidence?: number
  sender: string
  subject: string
  body: string
}

export interface RuleVerificationReport {
  passed: boolean
  extractedCode: string | null
  candidateCount: number
  expiresMinutes: number | null
  autoEnableEligible: boolean
  issues: string[]
}

export interface LearnRuleFromSampleInput {
  sender: string
  subject: string
  body: string
}

export interface LearnRuleOutcome {
  rule: ParsingRuleSummary | null
  verification: RuleVerificationReport
  status: string
  message: string
}

export interface AiLearningLogEntry {
  id: string
  providerId: string | null
  ruleId: string | null
  ruleVersion: number | null
  senderSummary: string
  status: string
  errorCode: string | null
  latencyMs: number | null
  createdAt: string
}

export interface AiLearningStats {
  totalAiCalls: number
  rulesGeneratedSuccess: number
  rulesValidationFailed: number
  localRuleHits: number
  aiFallbackCalls: number
  aiSuccessRate: number
  localHitRate: number
}

export function listAiProviders(): Promise<AiProvider[]> {
  return invokeCommand<AiProvider[]>('list_ai_providers')
}

export function createAiProvider(input: CreateAiProviderInput): Promise<AiProvider> {
  return invokeCommand<AiProvider>('create_ai_provider', { input })
}

export function updateAiProvider(input: UpdateAiProviderInput): Promise<AiProvider> {
  return invokeCommand<AiProvider>('update_ai_provider', { input })
}

export function deleteAiProvider(id: string): Promise<void> {
  return invokeCommand<void>('delete_ai_provider', { id })
}

export function testAiConnection(input: AiConnectionTestInput): Promise<AiConnectionTestResult> {
  return invokeCommand<AiConnectionTestResult>('test_ai_connection', { input })
}

export function getAiLearningStats(): Promise<AiLearningStats> {
  return invokeCommand<AiLearningStats>('get_ai_learning_stats')
}

export function listAiLearningLogs(limit = 30): Promise<AiLearningLogEntry[]> {
  return invokeCommand<AiLearningLogEntry[]>('list_ai_learning_logs', { limit })
}

export function listParsingRules(): Promise<ParsingRuleSummary[]> {
  return invokeCommand<ParsingRuleSummary[]>('list_parsing_rules')
}

export function saveParsingRule(input: SaveParsingRuleInput): Promise<ParsingRuleSummary> {
  return invokeCommand<ParsingRuleSummary>('save_parsing_rule', { input })
}

export function setParsingRuleStatus(id: string, status: RuleStatus): Promise<ParsingRuleSummary> {
  return invokeCommand<ParsingRuleSummary>('set_parsing_rule_status', {
    request: { id, status },
  })
}

export function deleteParsingRule(id: string): Promise<void> {
  return invokeCommand<void>('delete_parsing_rule', { id })
}

export function listRuleVersions(ruleId: string): Promise<ParsingRuleVersion[]> {
  return invokeCommand<ParsingRuleVersion[]>('list_rule_versions', { ruleId })
}

export function rollbackParsingRule(
  ruleId: string,
  targetVersion: number,
): Promise<ParsingRuleSummary> {
  return invokeCommand<ParsingRuleSummary>('rollback_parsing_rule', {
    request: { ruleId, targetVersion },
  })
}

export function testParsingRule(input: TestParsingRuleInput): Promise<RuleVerificationReport> {
  return invokeCommand<RuleVerificationReport>('test_parsing_rule', { input })
}

export function learnRuleFromSample(input: LearnRuleFromSampleInput): Promise<LearnRuleOutcome> {
  return invokeCommand<LearnRuleOutcome>('learn_rule_from_sample', { input })
}

export interface PairedDevice {
  id: string
  name: string
  platform: string
  lastIp: string | null
  allowReceive: boolean
  online: boolean
  lastSeenAt: string | null
  createdAt: string
  updatedAt: string
}

export interface PairingSessionInfo {
  pairingCode: string
  expiresAt: string
  nodeName: string
  ipAddresses: string[]
  port: number
  certFingerprint: string
  qrPayload: string
}

export interface NetworkInterfaceInfo {
  name: string
  ip: string
  isLoopback: boolean
}

export interface LanServerStatus {
  running: boolean
  bindAddress: string
  port: number
  advertisedIps: string[]
  mdnsActive: boolean
  udpDiscoveryActive: boolean
  certFingerprint: string
  lastError: string | null
}

export function getLanServerStatus(): Promise<LanServerStatus> {
  return invokeCommand<LanServerStatus>('get_lan_server_status')
}

export function listNetworkInterfaces(): Promise<NetworkInterfaceInfo[]> {
  return invokeCommand<NetworkInterfaceInfo[]>('list_network_interfaces')
}

export function restartLanServer(): Promise<LanServerStatus> {
  return invokeCommand<LanServerStatus>('restart_lan_server')
}

export function startDevicePairing(): Promise<PairingSessionInfo> {
  return invokeCommand<PairingSessionInfo>('start_device_pairing')
}

export function cancelDevicePairing(): Promise<void> {
  return invokeCommand<void>('cancel_device_pairing')
}

export function listPairedDevices(): Promise<PairedDevice[]> {
  return invokeCommand<PairedDevice[]>('list_paired_devices')
}

export function setDeviceAllowReceive(id: string, allowReceive: boolean): Promise<PairedDevice> {
  return invokeCommand<PairedDevice>('set_device_allow_receive', {
    request: { id, allowReceive },
  })
}

export function revokeDevice(id: string): Promise<void> {
  return invokeCommand<void>('revoke_device', { id })
}

export const REPOSITORY_URL = 'https://github.com/iceqi/vericode'

export async function openRepositoryUrl(): Promise<void> {
  if (isDesktopRuntime()) {
    await invokeCommand<void>('open_repository_url')
    return
  }
  if (typeof window !== 'undefined') {
    window.open(REPOSITORY_URL, '_blank', 'noopener,noreferrer')
  }
}

export type TotpAlgorithm = 'SHA1' | 'SHA256' | 'SHA512'

export interface TotpAccount {
  id: string
  name: string
  issuer: string
  accountName: string
  digits: number
  periodSecs: number
  algorithm: TotpAlgorithm
  hasSecret: boolean
  currentCode: string | null
  remainingSecs: number
  createdAt: string
  updatedAt: string
}

export interface CreateTotpAccountInput {
  name: string
  issuer?: string
  accountName?: string
  secret: string
  digits?: number
  periodSecs?: number
  algorithm?: TotpAlgorithm
}

export interface UpdateTotpAccountInput {
  id: string
  name: string
  issuer?: string
  accountName?: string
  secret?: string
  digits?: number
  periodSecs?: number
  algorithm?: TotpAlgorithm
}

export function listTotpAccounts(): Promise<TotpAccount[]> {
  return invokeCommand<TotpAccount[]>('list_totp_accounts')
}

export function createTotpAccount(input: CreateTotpAccountInput): Promise<TotpAccount> {
  return invokeCommand<TotpAccount>('create_totp_account', { input })
}

export function updateTotpAccount(input: UpdateTotpAccountInput): Promise<TotpAccount> {
  return invokeCommand<TotpAccount>('update_totp_account', { input })
}

export function deleteTotpAccount(id: string): Promise<void> {
  return invokeCommand<void>('delete_totp_account', { id })
}

export function copyTotpCode(id: string): Promise<TotpAccount> {
  return invokeCommand<TotpAccount>('copy_totp_code', { id })
}
