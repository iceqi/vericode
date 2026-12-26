import { createRouter, createWebHashHistory, type RouteRecordRaw } from 'vue-router'

export const routes: RouteRecordRaw[] = [
  {
    path: '/',
    name: 'otp',
    component: () => import('@/views/OtpCenterView.vue'),
  },
  {
    path: '/totp',
    name: 'totp',
    component: () => import('@/views/TotpView.vue'),
  },
  {
    path: '/notch',
    name: 'notch',
    meta: { standalone: true },
    component: () => import('@/views/NotchHudView.vue'),
  },
  {
    path: '/popup',
    name: 'popup',
    meta: { standalone: true },
    component: () => import('@/views/OtpPopupView.vue'),
  },
  {
    path: '/mailboxes',
    name: 'mailboxes',
    component: () => import('@/views/MailboxesView.vue'),
  },
  {
    path: '/ai',
    name: 'ai',
    component: () => import('@/views/AiConfigView.vue'),
  },
  {
    path: '/rules',
    name: 'rules',
    component: () => import('@/views/RulesView.vue'),
  },
  {
    path: '/devices',
    name: 'devices',
    component: () => import('@/views/DevicesView.vue'),
  },
  {
    path: '/settings',
    name: 'settings',
    component: () => import('@/views/SettingsView.vue'),
  },
  {
    path: '/:pathMatch(.*)*',
    redirect: '/',
  },
]

export const router = createRouter({
  history: createWebHashHistory(),
  routes,
})
