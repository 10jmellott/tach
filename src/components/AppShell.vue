<script setup lang="ts">
import { computed, onMounted } from 'vue'
import {
  AyuAlert,
  AyuBadge,
  AyuDesktopLayout,
  AyuHeader,
  AyuIcon,
  AyuSelect,
  AyuSidebarNav,
  AyuStatusBar,
  AyuTheme,
  AyuToastViewport,
  AyuToggleGroup,
  useAyuTheme,
} from '@10jmellott/ayu-radix'
import type { SidebarNavSection } from '@10jmellott/ayu-radix/components/SidebarNav.vue'
import type { AyuAppearance } from '@10jmellott/ayu-radix'
import { useBenchStore } from '@/composables/useBenchStore'
import type { ViewId } from '@/types/bench'
import TachLogo from '@/components/TachLogo.vue'
import UacElevationModal from '@/components/UacElevationModal.vue'

const { appearance, accentColor, radius, scaling, panelBackground } = useAyuTheme()
const store = useBenchStore()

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

const profileOptions = computed(() =>
  store.profiles.map((p) => ({ value: p.id, label: p.label }))
)

function vendorTone(vendor: string) {
  const v = vendor.toUpperCase()
  if (v === 'NVIDIA') return 'success'
  if (v === 'AMD') return 'warning'
  if (v === 'INTEL') return 'info'
  if (v === 'APPLE') return 'primary'
  return 'neutral'
}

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
      { id: 'suite', label: 'Suites', icon: 'widgets', badge: store.presets.length },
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

function onSelectNav(id: string) {
  store.setActiveView(id as ViewId)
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

    <AyuDesktopLayout
      :show-toolbar="false"
      :show-inspector="false"
      min-height="100dvh"
    >
      <template #menubar="{ toggleSidebar, isMobile }">
        <AyuHeader density="compact" variant="transparent" :bordered="false">
          <template #leading>
            <button
              v-if="isMobile"
              type="button"
              class="gbs-menu-trigger"
              aria-label="Toggle navigation sidebar"
              @click="toggleSidebar"
            >
              <AyuIcon name="menu" size="md" />
            </button>
          </template>

          <template #brand>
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
          </template>

          <div class="gbs-header-center">
            <div class="gbs-profile-switcher">
              <AyuSelect
                v-model="store.activeProfileId"
                :options="profileOptions"
                placeholder="Select profile"
                mode="native"
              />
            </div>
            <AyuBadge
              v-if="store.activeProfile"
              :tone="vendorTone(store.activeProfile.gpuVendor)"
              variant="soft"
              dot
            >
              {{ store.activeProfile.gpuVendor }}
            </AyuBadge>
          </div>

          <template #actions>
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
          </template>
        </AyuHeader>
      </template>

      <template #sidebar="{ closeSidebar }">
        <AyuSidebarNav
          :model-value="store.activeView"
          :sections="navSections"
          aria-label="Primary navigation"
          @update:model-value="(id) => { onSelectNav(id); closeSidebar(); }"
        >
          <template #footer>
            <div class="gbs-sidebar-foot">
              <div class="gbs-sidebar-foot__label">{{ store.activeProfile?.label ?? 'Active Card' }}</div>
              <div class="gbs-sidebar-foot__meta tabular-nums">
                <span>{{ activeCardMeta }}</span>
                <span>{{ store.presets.length }} presets</span>
              </div>
            </div>
          </template>
        </AyuSidebarNav>
      </template>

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

      <template #status-bar>
        <AyuStatusBar variant="surface" density="compact" bordered :live="false" aria-label="System telemetry status">
          <template #left>
            <span class="gbs-status-item">SQLite {{ store.dbDiagnostics?.journalMode ?? 'WAL' }}</span>
            <span class="gbs-status-item">Sensor: <strong>{{ store.latestTelemetry?.provider ?? 'init' }}</strong></span>
          </template>

          <template #default>
            <span class="gbs-status-item">
              Thermal cap: {{ store.settings.thermalCoreLimitC }}°C / {{ store.settings.thermalHotspotLimitC }}°C
            </span>
          </template>

          <template #right>
            <AyuBadge :tone="phaseTone" variant="soft" mono>
              {{ store.orchestratorState.phase.toUpperCase() }}
            </AyuBadge>
            <span class="gbs-status-item">Local only</span>
          </template>
        </AyuStatusBar>
      </template>
    </AyuDesktopLayout>

    <AyuToastViewport />
    <UacElevationModal />
  </AyuTheme>
</template>

<style scoped>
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
  border-radius: var(--radius-badge);
  background-color: var(--surface-panel-bg);
  border: var(--border-width-thin) solid var(--border-default);
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-strong);
  white-space: nowrap;
}

.gbs-menu-trigger {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 32px;
  min-height: 32px;
  border: var(--border-width-thin) solid var(--border-default);
  border-radius: var(--radius-control);
  background-color: var(--bg-elevated);
  color: var(--text-strong);
  cursor: pointer;
}

.gbs-sidebar-foot {
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-panel);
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

.gbs-status-item {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-family: var(--font-code);
  font-size: 11px;
}

@media (max-width: 900px) {
  .gbs-live-pill {
    display: none;
  }
}
</style>
