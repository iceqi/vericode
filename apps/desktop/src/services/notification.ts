import { createNotification } from '@codex-proxy/ui'
import { currentUiLocale } from '@/i18n'

export const notification = createNotification({
  locale: currentUiLocale,
})
