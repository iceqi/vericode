<script setup lang="ts">
import { ZConfigProvider } from '@codex-proxy/ui'
import { computed, onMounted, watchEffect } from 'vue'
import { useRoute } from 'vue-router'
import AppShell from '@/components/AppShell.vue'
import { currentUiLocale } from '@/i18n'
import { useAppStore } from '@/stores/app'

const route = useRoute()
const appStore = useAppStore()

const isStandalone = computed(() => Boolean(route.meta.standalone))

watchEffect(() => {
  if (typeof document === 'undefined') {
    return
  }
  document.documentElement.classList.toggle('vc-notch-mode', isStandalone.value)
  document.body.classList.toggle('vc-notch-mode', isStandalone.value)
})

onMounted(() => {
  if (!isStandalone.value) {
    void appStore.refreshBootstrap()
  }
})
</script>

<template>
  <ZConfigProvider :locale="currentUiLocale">
    <RouterView v-if="isStandalone" />
    <AppShell v-else />
  </ZConfigProvider>
</template>
