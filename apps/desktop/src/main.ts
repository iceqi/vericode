import '@codex-proxy/ui/styles.css'
import '@/styles/app.css'
import { createPinia } from 'pinia'
import { createApp } from 'vue'
import App from '@/App.vue'
import { i18n } from '@/i18n'
import { router } from '@/router'
import { useThemeStore } from '@/stores/theme'

const app = createApp(App)
const pinia = createPinia()

app.use(pinia)

const themeStore = useThemeStore(pinia)
themeStore.initializeTheme()

app.use(i18n)
app.use(router)

app.mount('#app')
