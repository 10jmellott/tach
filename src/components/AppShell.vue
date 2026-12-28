<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import {
  AyuAlert,
  AyuBadge,
  AyuSidebarNav,
  AyuTheme,
  AyuToastViewport,
  AyuToggleGroup,
  useAyuTheme,
  useToast,
} from '@10jmellott/ayu-radix'
import type { AyuAppearance } from '@10jmellott/ayu-radix'
import { useBenchStore } from '@/composables/useBenchStore'
import { isNativeRasterPreset } from '@/utils/gamingBench'
import type { ViewId } from '@/types/bench'
import TachLogo from '@/components/TachLogo.vue'
import UacElevationModal from '@/components/UacElevationModal.vue'

interface SidebarNavItem {
  id: ViewId
  label: string
  icon?: string
  badge?: string | number
}

interface SidebarNavSection {
  id: string
  label?: string
  items: SidebarNavItem[]
}

const { appearance, accentColor, radius, scaling, panelBackground } = useAyuTheme()
const store = useBenchStore()
const toast = useToast()
const mobileSidebarOpen = ref(false)

watch(
  () => store.runFailureAlert,
  (alert) => {
    if (!alert) return
    toast.push({
      title: alert.title,
      description: alert.message,
      variant: 'error',
    })
  }
)

let endpointTimer: ReturnType<typeof setInterval> | null = null

const endpointRecheckMs = computed(() =>
  store.fastRecheckActive || store.elevationStatus?.isElevated ? 15_000 : 60_000
)

function scheduleEndpointTimer(intervalMs: number) {
  if (endpointTimer) {
    clearInterval(endpointTimer)
    endpointTimer = null
  }
  endpointTimer = setInterval(() => {
    void store.checkEndpoints()
    if (intervalMs <= 15_000) {
      void store.pollTelemetryNow()
    }
  }, intervalMs)
}

watch(endpointRecheckMs, (ms) => {
  scheduleEndpointTimer(ms)
})

onMounted(() => {
  if (typeof window !== 'undefined' && !window.localStorage.getItem('ayu-radix-theme-config')) {
    appearance.value = 'mirage'
  }
  void store.init().then(() => {
    void store.checkEndpoints()
    if (store.elevationStatus?.isElevated || store.fastRecheckActive) {
      void store.pollTelemetryNow()
    }
  })
  scheduleEndpointTimer(endpointRecheckMs.value)
})

onUnmounted(() => {
  if (endpointTimer) {
    clearInterval(endpointTimer)
    endpointTimer = null
  }
})

const endpointStrip = computed(() => {
  const items: Array<{
    key: string
    label: string
    title: string
    tone: 'success' | 'error' | 'warning' | 'neutral'
    isMetrics?: boolean
  }> = []

  const candidates = [
    { key: 'ollama', label: 'Ollama', url: store.settings.ollamaEndpoint?.trim() || '' },
    { key: 'openai', label: 'OpenAI SSE', url: store.settings.openaiEndpoint?.trim() || '' },
    { key: 'comfyui', label: 'ComfyUI', url: store.settings.comfyuiEndpoint?.trim() || '' },
    {
      key: 'presentmon',
      label: 'PresentMon',
      url:
        store.settings.presentmonPath?.trim() &&
        store.settings.presentmonPath.trim() !== 'PresentMon.exe'
          ? store.settings.presentmonPath.trim()
          : '',
    },
  ]

  for (const ep of candidates) {
    if (!ep.url) continue
    const h = healthFor(ep.url)
    const tone: 'success' | 'error' | 'neutral' = h
      ? h.reachable
        ? 'success'
        : 'error'
      : 'neutral'
    items.push({
      key: ep.key,
      label: ep.label,
      title: h ? `${ep.url} — ${h.reachable ? 'Connected' : h.details || 'Not responding'}` : ep.url,
      tone,
    })
  }

  const providerSetting = store.settings.sensorProvider?.trim()
  if (providerSetting) {
    const sample = store.latestTelemetry
    const sampleProvider = sample?.provider?.trim().toLowerCase()
    const hasRealSample = Boolean(sampleProvider && sampleProvider !== 'simulated')
    if (providerSetting === 'simulated') {
      items.push({
        key: 'metrics',
        label: 'Metrics',
        title: 'Simulated telemetry active',
        tone: 'warning',
        isMetrics: true,
      })
    } else if (hasRealSample) {
      items.push({
        key: 'metrics',
        label: 'Metrics',
        title: `Reporting via ${sample!.provider} (${sample!.gpuTempC.toFixed(1)}°C, ${sample!.coreClockMhz.toFixed(0)} MHz)`,
        tone: 'success',
        isMetrics: true,
      })
    } else {
      items.push({
        key: 'metrics',
        label: 'Metrics',
        title: 'GPU metrics not reporting — open Settings → GPU Telemetry Setup',
        tone: 'error',
        isMetrics: true,
      })
    }
  }

  return items
})

function healthFor(url: string) {
  return store.endpointHealth.find((e) => e.endpointUrl === url)
}

const themeOptions = [
  { value: 'light', label: 'Light', icon: 'sun', iconOnly: true },
  { value: 'mirage', label: 'Mirage', icon: 'contrast', iconOnly: true },
  { value: 'dark', label: 'Dark', icon: 'moon', iconOnly: true },
]

const navSections = computed<SidebarNavSection[]>(() => [
  {
    id: 'benchmark',
    label: 'Benchmark',
    items: [
      { id: 'dashboard', label: 'Overview', icon: 'dashboard' },
      {
        id: 'monitor',
        label: 'Run',
        icon: 'terminal',
        badge: store.isRunActive ? 'LIVE' : undefined,
      },
      {
        id: 'suite',
        label: 'Benchmarks',
        icon: 'widgets',
        badge: store.presets.filter(
          (p) => !p.isArchived && (p.moduleType !== 'gaming' || isNativeRasterPreset(p.configJson))
        ).length,
      },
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

function onSelectNav(item: { id: string }) {
  store.setActiveView(item.id as ViewId)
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

const statusLiveMetrics = computed(() => {
  const t = store.latestTelemetry
  if (!t) return null
  const temp =
    t.hotspotTempC > t.gpuTempC + 0.1
      ? `${t.gpuTempC.toFixed(1)}°C / ${t.hotspotTempC.toFixed(1)}°C`
      : `${t.gpuTempC.toFixed(1)}°C`
  const vramGb = (t.vramUsedMb / 1024).toFixed(1)
  return `${temp} · ${t.coreClockMhz.toFixed(0)}/${t.memClockMhz.toFixed(0)} MHz · ${t.powerW.toFixed(0)}W · ${t.gpuUtilPct.toFixed(0)}% · ${vramGb} GB VRAM`
})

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
            <TachLogo :size="28" />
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
          <AyuSidebarNav
            :sections="navSections"
            :model-value="store.activeView"
            aria-label="Primary navigation"
            floating
            @select="onSelectNav"
          >
            <template #footer>
              <div class="gbs-sidebar-foot-stack">
                <div class="gbs-sidebar-foot">
                  <div class="gbs-sidebar-foot__label">{{ store.activeProfile?.label ?? 'Active Card' }}</div>
                  <div class="gbs-sidebar-foot__meta tabular-nums">
                    <span>{{ activeCardMeta }}</span>
                  </div>
                </div>

                <div v-if="endpointStrip.length" class="gbs-sidebar-foot" aria-label="Local endpoints status">
                  <div class="gbs-sidebar-foot__heading">Endpoints</div>
                  <div class="gbs-sidebar-endpoints">
                    <div
                      v-for="ep in endpointStrip"
                      :key="ep.key"
                      class="gbs-sidebar-ep"
                      :title="ep.title"
                    >
                      <AyuBadge
                        :tone="ep.tone"
                        variant="soft"
                        :dot="!ep.isMetrics"
                        mono
                      >
                        <svg
                          v-if="ep.isMetrics"
                          viewBox="0 0 24 24"
                          width="11"
                          height="11"
                          fill="none"
                          stroke="currentColor"
                          stroke-width="2.2"
                          stroke-linecap="round"
                          stroke-linejoin="round"
                          class="gbs-ep-icon"
                          aria-hidden="true"
                        >
                          <path d="M12 14l4-4" />
                          <path d="M3.34 19a10 10 0 1 1 17.32 0" />
                        </svg>
                        {{ ep.label }}
                      </AyuBadge>
                    </div>
                  </div>
                </div>
              </div>
            </template>
          </AyuSidebarNav>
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

            <AyuAlert
              v-if="store.runFailureAlert"
              tone="error"
              :title="store.runFailureAlert.title"
              dismissible
              @dismiss="store.runFailureAlert = null"
            >
              {{ store.runFailureAlert.message }}
            </AyuAlert>

            <slot />
          </div>
        </main>
      </div>

      <footer class="gbs-status-bar" aria-label="System telemetry status">
        <div class="gbs-status-bar__left">
          <span class="gbs-status-item">Sensor: <strong>{{ store.latestTelemetry?.provider ?? 'init' }}</strong></span>
        </div>

        <div class="gbs-status-bar__center">
          <span class="gbs-status-item tabular-nums">
            {{ statusLiveMetrics ?? 'Awaiting live GPU metrics' }}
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
  width: 228px;
  flex-shrink: 0;
  min-height: 0;
  z-index: var(--z-sticky);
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

.gbs-sidebar-foot-stack {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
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

.gbs-sidebar-foot__heading {
  font-family: var(--font-code);
  font-size: 10px;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--text-muted);
  margin-bottom: var(--space-1);
}

.gbs-sidebar-endpoints {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.gbs-sidebar-ep {
  display: flex;
  align-items: center;
  min-width: 0;
}

.gbs-ep-icon {
  flex-shrink: 0;
  margin-inline-end: 4px;
  vertical-align: -1px;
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

  .gbs-sidebar {
    position: fixed;
    inset-block: var(--space-3);
    inset-inline-start: var(--space-3);
    top: var(--space-3);
    max-height: calc(100dvh - var(--space-3) * 2);
    z-index: var(--z-modal);
    transform: translateX(calc(-100% - var(--space-4)));
    transition: transform var(--duration-surface-enter) var(--ease-out-expo);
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
