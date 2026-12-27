<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import {
  AyuAlert,
  AyuBadge,
  AyuIcon,
  AyuSpinner,
  AyuTheme,
  AyuToastViewport,
  AyuToggleGroup,
  useAyuTheme,
} from '@10jmellott/ayu-radix'
import type { AyuAppearance } from '@10jmellott/ayu-radix'
import { useBenchStore } from '@/composables/useBenchStore'
import type { ViewId } from '@/types/bench'
import TachLogo from '@/components/TachLogo.vue'
import UacElevationModal from '@/components/UacElevationModal.vue'

interface NavItem {
  id: ViewId
  label: string
  icon: 'dashboard' | 'terminal' | 'widgets' | 'folder' | 'grid' | 'layers' | 'settings'
  badge?: string | number
}

interface NavSection {
  id: string
  label: string
  items: NavItem[]
}

const { appearance, accentColor, radius, scaling, panelBackground } = useAyuTheme()
const store = useBenchStore()
const mobileSidebarOpen = ref(false)

onMounted(() => {
  if (typeof window !== 'undefined' && !window.localStorage.getItem('ayu-radix-theme-config')) {
    appearance.value = 'mirage'
  }
  void store.init()
})

const themeOptions = [
  { value: 'light', label: 'Light', icon: 'sun', iconOnly: true },
  { value: 'mirage', label: 'Mirage', icon: 'contrast', iconOnly: true },
  { value: 'dark', label: 'Dark', icon: 'moon', iconOnly: true },
]

function vendorTone(vendor: string) {
  const v = vendor.toUpperCase()
  if (v === 'NVIDIA') return 'success'
  if (v === 'AMD') return 'warning'
  if (v === 'INTEL') return 'info'
  if (v === 'APPLE') return 'primary'
  return 'neutral'
}

const navSections = computed<NavSection[]>(() => [
  {
    id: 'benchmark',
    label: 'Benchmark',
    items: [
      { id: 'dashboard', label: 'Overview', icon: 'dashboard' },
      {
        id: 'monitor',
        label: 'Run',
        icon: 'terminal',
      },
      { id: 'suite', label: 'Benchmarks', icon: 'widgets', badge: store.presets.filter((p) => p.moduleType !== 'gaming').length },
      {
        id: 'history',
        label: 'Results',
        icon: 'folder',
        badge: store.activeProfileRuns.length || undefined,
      },
    ],
  },
  {
    id: 'system',
    label: 'System',
    items: [
      { id: 'catalog', label: 'Hardware', icon: 'grid', badge: store.catalog?.gpus.length || undefined },
      { id: 'compare', label: 'Compare', icon: 'layers' },
      { id: 'settings', label: 'Settings', icon: 'settings' },
    ],
  },
])

function isBuiltInIcon(icon: NavItem['icon']): boolean {
  return icon === 'dashboard' || icon === 'widgets' || icon === 'grid' || icon === 'layers'
}

function onSelectNav(id: ViewId) {
  store.setActiveView(id)
  mobileSidebarOpen.value = false
}

function toggleSidebar() {
  mobileSidebarOpen.value = !mobileSidebarOpen.value
}

function closeSidebar() {
  mobileSidebarOpen.value = false
}

function onAppearanceChange(value: string | string[]) {
  const next = Array.isArray(value) ? value[0] : value
  if (next === 'light' || next === 'mirage' || next === 'dark') {
    appearance.value = next as AyuAppearance
  }
}

const liveReadout = computed(() => {
  const t = store.latestTelemetry
  if (!t) return '--°C · --W · -- RPM'
  return `${t.gpuTempC.toFixed(0)}°C · ${t.powerW.toFixed(0)}W · ${t.fanRpm ?? 0} RPM`
})

const activeCardMeta = computed(() => {
  const p = store.activeProfile
  if (!p) return 'No active profile'
  return `${Math.round(p.vramMb / 1024)} GB ${p.gpuMemoryType ?? 'VRAM'}`
})

const phaseTone = computed(() => {
  const p = store.orchestratorState.phase
  if (p === 'aborted' || p === 'failed' || p === 'failed_oom') return 'error'
  if (p === 'cooldown_gate' || p === 'warmup_run') return 'warning'
  if (p === 'measured_run' || p === 'preflight' || p === 'idle_baseline') return 'info'
  if (p === 'complete') return 'success'
  return 'neutral'
})
</script>

<template>
  <AyuTheme
    :appearance="appearance"
    :accent-color="accentColor"
    :radius="radius"
    :scaling="scaling"
    :panel-background="panelBackground"
  >
    <a href="#main-workspace" class="skip-link visually-hidden">Skip to workspace</a>

    <div class="ayu-desktop-layout gbs-shell">
      <header class="gbs-header">
        <div class="gbs-header__left">
          <button
            type="button"
            class="gbs-menu-trigger"
            aria-label="Toggle navigation sidebar"
            :aria-expanded="mobileSidebarOpen"
            @click="toggleSidebar"
          >
            <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <line x1="4" x2="20" y1="6" y2="6" />
              <line x1="4" x2="20" y1="12" y2="12" />
              <line x1="4" x2="20" y1="18" y2="18" />
            </svg>
          </button>

          <div class="gbs-brand">
            <TachLogo :size="18" />
            <span class="gbs-brand__title">Tach</span>
            <AyuBadge
              v-if="store.runtimeMode === 'browser'"
              tone="neutral"
              variant="soft"
              mono
            >
              SIM
            </AyuBadge>
          </div>
        </div>

        <div v-if="store.activeProfile" class="gbs-header-center">
          <AyuBadge
            :tone="vendorTone(store.activeProfile.gpuVendor)"
            variant="soft"
            dot
          >
            {{ store.activeProfile.gpuVendor }}
          </AyuBadge>
        </div>

        <div class="gbs-header__actions">
          <span class="gbs-live-pill tabular-nums" title="Live GPU core temp, board power, fan speed">
            {{ liveReadout }}
          </span>
          <AyuToggleGroup
            :model-value="appearance"
            :options="themeOptions"
            size="sm"
            variant="soft"
            aria-label="Color theme"
            @update:model-value="onAppearanceChange"
          />
        </div>
      </header>

      <div class="gbs-shell__body">
        <div
          v-if="mobileSidebarOpen"
          class="gbs-sidebar-backdrop"
          aria-hidden="true"
          @click="closeSidebar"
        />

        <aside
          class="gbs-sidebar"
          :class="{ 'is-open': mobileSidebarOpen }"
        >
          <nav class="gbs-sidebar-nav" aria-label="Primary navigation">
            <div v-for="section in navSections" :key="section.id" class="gbs-nav-section">
              <div class="gbs-nav-section__label">{{ section.label }}</div>
              <button
                v-for="item in section.items"
                :key="item.id"
                type="button"
                class="gbs-nav-item ayu-sidenav__item"
                :class="{ 'is-active': store.activeView === item.id }"
                :aria-current="store.activeView === item.id ? 'page' : undefined"
                @click="onSelectNav(item.id)"
              >
                <span class="gbs-nav-item__icon" aria-hidden="true">
                  <AyuIcon v-if="isBuiltInIcon(item.icon)" :name="item.icon" size="sm" />
                  <svg v-else-if="item.icon === 'terminal'" viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <polyline points="4 17 10 11 4 5" />
                    <line x1="12" x2="20" y1="19" y2="19" />
                  </svg>
                  <svg v-else-if="item.icon === 'folder'" viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />
                  </svg>
                  <svg v-else-if="item.icon === 'settings'" viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
                    <circle cx="12" cy="12" r="3" />
                  </svg>
                </span>
                <span class="gbs-nav-item__label">{{ item.label }}</span>
                <AyuSpinner v-if="item.id === 'monitor' && store.isRunActive" size="sm" class="gbs-nav-item__spinner" />
                <span v-else-if="item.badge !== undefined" class="gbs-nav-item__badge tabular-nums">
                  {{ item.badge }}
                </span>
              </button>
            </div>
          </nav>

          <div class="gbs-sidebar-foot">
            <div class="gbs-sidebar-foot__label">{{ store.activeProfile?.label ?? 'Active Card' }}</div>
            <div class="gbs-sidebar-foot__meta tabular-nums">
              <span>{{ activeCardMeta }}</span>
            </div>
          </div>
        </aside>

        <main class="gbs-shell__main">
          <div id="main-workspace" tabindex="-1" class="gbs-workspace">
            <AyuAlert
              v-if="store.thermalAlert"
              tone="error"
              title="Thermal Safety Guardrail Triggered"
              dismissible
              @dismiss="store.thermalAlert = null"
            >
              {{ store.thermalAlert.message }}
            </AyuAlert>

            <slot />
          </div>
        </main>
      </div>

      <footer class="gbs-status-bar" aria-label="System telemetry status">
        <div class="gbs-status-bar__left">
          <span class="gbs-status-item">SQLite {{ store.dbDiagnostics?.journalMode ?? 'WAL' }}</span>
          <span class="gbs-status-item">Sensor: <strong>{{ store.latestTelemetry?.provider ?? 'init' }}</strong></span>
        </div>

        <div class="gbs-status-bar__center">
          <span class="gbs-status-item">
            Thermal cap: {{ store.settings.thermalCoreLimitC }}°C / {{ store.settings.thermalHotspotLimitC }}°C
          </span>
        </div>

        <div class="gbs-status-bar__right">
          <AyuBadge :tone="phaseTone" variant="soft" mono>
            {{ store.orchestratorState.phase.toUpperCase() }}
          </AyuBadge>
          <span class="gbs-status-item">Local only</span>
        </div>
      </footer>
    </div>

    <AyuToastViewport />
    <UacElevationModal />
  </AyuTheme>
</template>

<style scoped>
.gbs-shell {
  display: flex;
  flex-direction: column;
  height: 100dvh;
  max-height: 100dvh;
  overflow: hidden;
  background-color: var(--bg-canvas);
  color: var(--text-primary);
}

.gbs-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  margin: var(--space-3) var(--space-3) 0;
  padding: var(--space-2) var(--space-4);
  background-color: color-mix(in srgb, var(--bg-elevated) 92%, transparent);
  backdrop-filter: blur(12px);
  border: var(--border-width-thin) solid var(--border-default);
  border-radius: var(--radius-4);
  box-shadow: var(--shadow-2);
  position: relative;
  flex-shrink: 0;
  z-index: var(--z-sticky);
}

.gbs-header__left,
.gbs-header__actions {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
}

.gbs-shell__body {
  display: flex;
  flex: 1 1 auto;
  min-height: 0;
  position: relative;
  gap: var(--space-3);
  padding: var(--space-3);
  overflow: hidden;
  align-items: stretch;
}

.gbs-sidebar {
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  gap: var(--space-4);
  width: 228px;
  flex-shrink: 0;
  min-height: 0;
  padding: var(--space-3);
  background-color: color-mix(in srgb, var(--bg-elevated) 94%, transparent);
  backdrop-filter: blur(12px);
  border: var(--border-width-thin) solid var(--border-default);
  border-radius: var(--radius-4);
  box-shadow: var(--shadow-2);
  overflow-y: auto;
  z-index: var(--z-sticky);
}

.gbs-sidebar-nav {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.gbs-nav-section {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.gbs-nav-section__label {
  padding: 0 var(--space-2) var(--space-1);
  font-family: var(--font-code);
  font-size: 11px;
  font-weight: var(--font-weight-semibold);
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--text-muted);
}

.gbs-nav-item {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
  padding: var(--space-2) var(--space-2);
  border: var(--border-width-thin) solid transparent;
  border-radius: var(--radius-3);
  background: transparent;
  color: var(--text-primary);
  font-family: var(--font-label);
  font-size: var(--text-label-md);
  font-weight: var(--font-weight-medium);
  text-align: left;
  cursor: pointer;
  transition: background-color var(--duration-hover) ease, color var(--duration-hover) ease;
}

.gbs-nav-item:hover {
  background-color: var(--bg-hover);
  color: var(--text-strong);
}

.gbs-nav-item:focus-visible {
  outline: 2px solid var(--accent-secondary);
  outline-offset: -2px;
}

.gbs-nav-item.is-active {
  background-color: var(--accent-primary-soft);
  color: var(--text-strong);
  font-weight: var(--font-weight-semibold);
}

.gbs-nav-item__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.gbs-nav-item.is-active .gbs-nav-item__icon {
  color: var(--accent-text);
}

.gbs-nav-item__label {
  flex: 1 1 auto;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.gbs-nav-item__spinner {
  flex-shrink: 0;
  margin-inline-start: auto;
}

.gbs-nav-item__badge {
  font-family: var(--font-code);
  font-size: 11px;
  color: var(--text-muted);
  padding: 1px var(--space-1);
  border-radius: var(--radius-2);
  background-color: var(--bg-panel);
}

.gbs-shell__main {
  flex: 1 1 auto;
  min-width: 0;
  min-height: 0;
  height: 100%;
  overflow-y: auto;
  overflow-x: hidden;
  padding-inline-end: var(--space-1);
}

.gbs-sidebar-backdrop {
  display: none;
}

.gbs-brand {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
}

.gbs-brand__title {
  font-family: var(--font-title);
  font-size: var(--text-label-lg);
  font-weight: var(--font-weight-bold);
  color: var(--text-strong);
  letter-spacing: -0.02em;
}

.gbs-header-center {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
}

.gbs-profile-switcher {
  min-width: 220px;
}

.gbs-live-pill {
  display: inline-flex;
  align-items: center;
  padding: 3px var(--space-3);
  border-radius: var(--radius-pill);
  background-color: var(--bg-panel);
  border: var(--border-width-thin) solid var(--border-default);
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-strong);
  white-space: nowrap;
}

.gbs-menu-trigger {
  display: none;
  align-items: center;
  justify-content: center;
  min-width: 32px;
  min-height: 32px;
  border: var(--border-width-thin) solid var(--border-default);
  border-radius: var(--radius-3);
  background-color: var(--bg-elevated);
  color: var(--text-strong);
  cursor: pointer;
}

.gbs-sidebar-foot {
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-3);
  background-color: var(--bg-panel);
  border: var(--border-width-thin) solid var(--border-default);
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
}

.gbs-sidebar-foot__label {
  font-family: var(--font-label);
  font-size: var(--text-label-sm);
  font-weight: var(--font-weight-semibold);
  color: var(--text-strong);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.gbs-sidebar-foot__meta {
  display: flex;
  justify-content: space-between;
  font-family: var(--font-code);
  font-size: 11px;
  color: var(--text-muted);
}

.gbs-status-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  margin: 0 var(--space-3) var(--space-3);
  padding: var(--space-1-5, 6px) var(--space-4);
  background-color: var(--accent-primary-soft);
  backdrop-filter: blur(12px);
  border: var(--border-width-thin) solid color-mix(in srgb, var(--accent-primary) 42%, var(--border-default));
  border-radius: var(--radius-4);
  box-shadow: var(--shadow-2);
  color: var(--accent-text);
  position: relative;
  z-index: var(--z-sticky);
  flex-shrink: 0;
}

.gbs-status-bar__left,
.gbs-status-bar__center,
.gbs-status-bar__right {
  display: inline-flex;
  align-items: center;
  gap: var(--space-3);
}

.gbs-status-item {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-family: var(--font-code);
  font-size: 11px;
}

@media (max-width: 900px) {
  .gbs-live-pill,
  .gbs-status-bar__center {
    display: none;
  }
}

@media (max-width: 719px) {
  .gbs-menu-trigger {
    display: inline-flex;
  }

  .gbs-header-center {
    display: none;
  }

  .gbs-sidebar {
    position: fixed;
    inset-block: var(--space-3);
    inset-inline-start: var(--space-3);
    top: var(--space-3);
    max-height: calc(100dvh - var(--space-3) * 2);
    z-index: var(--z-modal);
    transform: translateX(calc(-100% - var(--space-4)));
    transition: transform var(--duration-surface-enter) var(--ease-out-expo);
    box-shadow: var(--shadow-3);
  }

  .gbs-sidebar.is-open {
    transform: translateX(0);
  }

  .gbs-sidebar-backdrop {
    display: block;
    position: fixed;
    inset: 0;
    z-index: var(--z-popover);
    background-color: var(--bg-backdrop);
  }
}
</style>
