# Vericode UI 与主题规范

## 1. 组件库固定版本

Vericode 桌面端正式且唯一采用 **`@codex-proxy/ui`（`zyycn/codex-proxy-ui`）**，**严禁引入 Arco Design Vue** 或并行维护第二套样式体系。

| 项目 | 固定值 |
|---|---|
| 包名 | `@codex-proxy/ui` |
| 仓库 | `https://github.com/zyycn/codex-proxy-ui` |
| 固定版本 | `v0.19.1` |
| 对应 Git Commit | `9db240a16a084c2a604a5691e2c54c481526b8f8` |
| 安装来源 | `https://github.com/zyycn/codex-proxy-ui/releases/download/v0.19.1/codex-proxy-ui-0.19.1.tgz` |
| 完整性锁 | 通过 `apps/desktop/package-lock.json` 固定完整性摘要 |

## 2. 样式与主题接入方式

1. **样式入口**：在 `apps/desktop/src/main.ts` 仅引入一次 `@codex-proxy/ui/styles.css`。该文件已包含完整组件样式与基线，无需额外引入第二套 CSS 框架。
2. **主题算法与运行时**：完全复用 `@codex-proxy/ui/theme` 提供的公开 API，不重复实现主题引擎：
   - `createTheme` / `applyTheme` / `resolveThemeScheme` / `resolveThemeProfile`
   - `themeColorPresets` / `themePresets` / `themeProfiles`
   - `defaultThemeMode` / `defaultThemePresetId` / `defaultThemeColorId` / `defaultThemePrimaryColor`
   - `isThemeMode` / `isThemePresetId` / `isThemeColorId` / `normalizeThemeCustomization`
3. **启动顺序**：
   - `createApp` → `app.use(pinia)` → `themeStore.initializeTheme()` → `app.use(i18n)` → `app.use(router)` → `app.mount('#app')`
   - 确保首帧挂载前 `<style id="z-runtime-theme">` 与根元素 `data-theme` / `data-theme-color` 已就绪。
4. **本地持久化**：
   - 键名：`vericode-desktop-theme`（存储最小配置：`mode`、`preset`、`colorId`、`primaryColor`）。
   - 初始化时通过 `@codex-proxy/ui/theme` 的校验函数规范化，损坏值自动回退到默认值。
   - 监听 `window.matchMedia('(prefers-color-scheme: dark)')`，当 `mode === 'system'` 时实时响应系统明暗切换。

## 3. 主题能力要求

- **明暗模式**：支持 `light`（浅色）、`dark`（深色）、`system`（跟随系统）。
- **表面材质**：支持 `default`（默认）与 `soft`（柔光）。
- **预置配色**：支持组件库内置四套配色（`relay-blue`、`deep-teal`、`signal-violet`、`graphite`）及 `custom`（自定义品牌 HEX 主色）。
- **语义色独立**：`success`、`warning`、`error`、`info` 保持语义独立，不随品牌色漂移。
- **动态效果**：尊重系统 `prefers-reduced-motion: reduce`。

## 4. 界面设计约定

- **无边设计**：依靠表面色差（`--z-color-bg-layout` / `--z-color-bg-container` / `--z-color-bg-elevated`）、间距与轻量阴影表达层级，不堆叠装饰边框与无意义分隔线。
- **紧凑聚焦**：页面尽快进入数据、筛选与操作，避免大标题、口号和整屏装饰卡。
- **零硬编码颜色**：业务样式仅引用 `--z-*` 语义 Token，不允许在页面里写死浅色/深色 HEX。
- **文案简洁**：标题、标签、按钮、提示和错误文案结尾不加句号；与 `ZConfigProvider` 和 `createNotification` 共享同一套 Vue I18n 语言源（`zh-Hans` / `en` / `zh-Hant`）。
