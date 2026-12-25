export interface ErrorEnvelope {
  code: string
  message: string
  retryable: boolean
}

export class AppError extends Error {
  readonly code: string
  readonly retryable: boolean

  constructor(envelope: ErrorEnvelope) {
    super(envelope.message)
    this.name = 'AppError'
    this.code = envelope.code
    this.retryable = envelope.retryable
  }
}

function isErrorEnvelope(value: unknown): value is ErrorEnvelope {
  if (typeof value !== 'object' || value === null) {
    return false
  }
  const candidate = value as Record<string, unknown>
  return (
    typeof candidate.code === 'string'
    && typeof candidate.message === 'string'
    && typeof candidate.retryable === 'boolean'
  )
}

export function normalizeAppError(error: unknown, fallbackMessage = 'Unexpected error'): AppError {
  if (error instanceof AppError) {
    return error
  }
  if (isErrorEnvelope(error)) {
    return new AppError(error)
  }
  if (typeof error === 'string') {
    try {
      const parsed: unknown = JSON.parse(error)
      if (isErrorEnvelope(parsed)) {
        return new AppError(parsed)
      }
    }
    catch {
      // Plain string error from Tauri runtime.
    }
    return new AppError({
      code: 'RUNTIME_ERROR',
      message: error || fallbackMessage,
      retryable: false,
    })
  }
  if (error instanceof Error) {
    return new AppError({
      code: 'CLIENT_ERROR',
      message: error.message || fallbackMessage,
      retryable: false,
    })
  }
  return new AppError({
    code: 'UNKNOWN_ERROR',
    message: fallbackMessage,
    retryable: false,
  })
}
