<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCard,
  AyuCheckbox,
  AyuDataList,
  AyuIcon,
  AyuProgress,
  useToast,
} from '@10jmellott/ayu-radix'
import type { DataListItem } from '@10jmellott/ayu-radix/components/DataList.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import TelemetrySparkline from '@/components/TelemetrySparkline.vue'

const store = useBenchStore()
const toast = useToast()
const probing = ref(false)

const monitorTopology = computed(() => {
  const raw = store.activeProfile?.monitorConfigJson
  if (!raw) return { primary: '3840x2160@144Hz HDR', secondary: '2560x1440@144Hz SDR' }
  try {
    return JSON.parse(raw) as { primary: string; secondary?: string }
  } catch {
    return { primary: 'Unknown', secondary: undefined }
  }
})

const activeVramLabel = computed(() => {
  const mb = store.activeProfile?.vramMb
  return mb ? `${Math.round(mb / 1024)} GB` : 'VRAM'
})

const profileDataItems = computed<DataListItem[]>(() => {
  const p = store.activeProfile
  if (!p) return []
  const gpuSpecParts = [
    p.gpuArchitecture,
    p.gpuMemoryType,
    p.gpuMemoryBusBit ? `${p.gpuMemoryBusBit}-bit` : null,
    p.gpuMemoryBandwidthGbps ? `${p.gpuMemoryBandwidthGbps} GB/s` : null,
    p.gpuPcieInterface,
    p.gpuTdpW ? `${p.gpuTdpW}W` : null,
  ].filter(Boolean)
  const cpuSpec = [
    p.cpuName,
    p.cpuCores && p.cpuThreads ? `${p.cpuCores}C/${p.cpuThreads}T` : null,
    p.cpuSocket ? `(${p.cpuSocket})` : null,
  ].filter(Boolean).join(' ')
  const boardSpec = [
    p.chipsetName,
    p.motherboardModel,
    p.biosVersion ? `BIOS ${p.biosVersion}` : null,
  ].filter(Boolean).join(' · ') || 'Unspecified'
  const ramSpec = [
    `${p.ramGb} GB`,
    p.ramType,
    p.ramSpeedMts ? `${p.ramSpeedMts} MT/s` : null,
    p.ramTimings ? `CL ${p.ramTimings}` : null,
    p.ramChannels,
    p.ramEcc ? 'ECC' : null,
  ].filter(Boolean).join(' · ')
  const osSpec = [p.osVersion, p.powerPlan].filter(Boolean).join(' · ') || 'Unspecified'
  return [
    { label: 'GPU Model', value: p.gpuName, copyable: true },
    { label: 'Vendor / VRAM', value: `${p.gpuVendor} · ${(p.vramMb / 1024).toFixed(0)} GB`, mono: true },
    { label: 'GPU Specs', value: gpuSpecParts.join(' · ') || 'Unspecified', mono: true },
    { label: 'Native FP8', value: p.gpuFp8Native ? 'Yes (Hardware FP8)' : 'No (Fallback)', badgeTone: p.gpuFp8Native ? 'success' : 'neutral' },
    { label: 'Driver / VBIOS', value: `${p.driverVersion} · ${p.vbios ?? 'N/A'}`, mono: true },
    { label: 'CPU', value: cpuSpec },
    { label: 'Chipset / Board', value: boardSpec },
    { label: 'System Memory', value: ramSpec, mono: true },
    { label: 'Storage', value: p.storageSpec ?? 'Unspecified' },
    { label: 'PSU', value: p.psuSpec ?? 'Unspecified' },
    { label: 'OS / Power Plan', value: osSpec },
    { label: 'Cooling / Chassis', value: p.chassisCooling ?? 'Unspecified' },
    { label: 'ReBAR / HAGS', value: `${p.rebarEnabled ? 'Enabled' : 'Off'} / ${p.hagsEnabled ? 'On' : 'Off'}`, badgeTone: p.rebarEnabled && p.hagsEnabled ? 'success' : 'warning' },
    { label: 'Displays', value: monitorTopology.value.secondary ? `${monitorTopology.value.primary} + ${monitorTopology.value.secondary}` : monitorTopology.value.primary, mono: true },
    { label: 'Ambient Temp', value: p.ambientTempC != null ? `${p.ambientTempC.toFixed(1)} °C` : 'Unrecorded', mono: true },
  ]
})

const tempSeries = computed(() => store.telemetryHistory.map((s) => s.gpuTempC))
const powerSeries = computed(() => store.telemetryHistory.map((s) => s.powerW))
const vramSeries = computed(() => store.telemetryHistory.map((s) => s.vramUsedMb))
const clockSeries = computed(() => store.telemetryHistory.map((s) => s.coreClockMhz))

const llmCount = computed(() => store.presets.filter((p) => p.moduleType === 'llm').length)
const comfyCount = computed(() => store.presets.filter((p) => p.moduleType === 'comfyui').length)
const gamingCount = computed(() => store.presets.filter((p) => p.moduleType === 'gaming').length)

const checklistDone = computed(() => store.preswapSteps.filter((s) => s.completed).length)

async function testEndpoints() {
  probing.value = true
  try {
    const res = await store.checkEndpoints()
    const online = res.filter((r) => r.reachable).length
    toast.push({
      title: 'Endpoint probe complete',
      description: `${online}/${res.length} local inference endpoints responded.`,
      variant: online > 0 ? 'success' : 'info',
    })
  } finally {
    probing.value = false
  }
}

async function launchPreset(presetId: string) {
  store.selectedPresetId = presetId
  store.setActiveView('monitor')
  await store.startRun(store.activeProfileId, presetId, true)
  toast.push({
    title: 'Simulated dry-run started',
    description: `Running ${presetId} through the PRD §5.2 state machine.`,
    variant: 'info',
  })
}

function openNewProfile() {
  store.openProfileBuilder({ mode: 'create', editingProfileId: null })
}

function openEditActiveProfile() {
  if (!store.activeProfile) return
  store.openProfileBuilder({ mode: 'edit', editingProfileId: store.activeProfile.id })
}
</script>

<template>
  <section class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <h1 class="gbs-page-title">Hardware Profile Dashboard</h1>
        <p class="gbs-page-subtitle">
          Repeatable GPU, CPU, chipset, and memory validation harness with unified 500ms telemetry.
        </p>
      </div>
      <div class="gbs-actions">
        <AyuButton variant="secondary" @click="openNewProfile">
          <AyuIcon name="grid" size="sm" />
          New Profile
        </AyuButton>
        <AyuButton variant="secondary" :disabled="!store.activeProfile" @click="openEditActiveProfile">
          <AyuIcon name="edit" size="sm" />
          Edit Active Profile
        </AyuButton>
        <AyuButton variant="secondary" @click="launchPreset('LLM-Code-Gen')">
          <AyuIcon name="terminal" size="sm" />
          Run Selected Dry-Run
        </AyuButton>
        <AyuButton variant="primary" @click="store.setActiveView('monitor')">
          <AyuIcon name="arrowRight" size="sm" />
          Open Live Monitor
        </AyuButton>
      </div>
    </div>

    <!-- Live 4-Card Telemetry Strip -->
    <div class="gbs-grid-4">
      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>Core / Hotspot Temp</span>
            <AyuBadge tone="info" variant="soft" mono>°C</AyuBadge>
          </div>
          <div class="gbs-kpi-value">
            {{ store.latestTelemetry?.gpuTempC.toFixed(1) ?? '--' }}°
          </div>
          <TelemetrySparkline :values="tempSeries" label="GPU core temperature history" tone="secondary" />
          <div class="gbs-kpi-meta">
            <span>Hotspot: {{ store.latestTelemetry?.hotspotTempC.toFixed(1) ?? '--' }}°C</span>
            <span>Limit: {{ store.settings.thermalCoreLimitC }}°C</span>
          </div>
        </div>
      </AyuCard>

      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>Total Board Power</span>
            <AyuBadge tone="primary" variant="soft" mono>TBP</AyuBadge>
          </div>
          <div class="gbs-kpi-value">
            {{ store.latestTelemetry?.powerW.toFixed(0) ?? '--' }} W
          </div>
          <TelemetrySparkline :values="powerSeries" label="Total board power history in watts" tone="primary" />
          <div class="gbs-kpi-meta">
            <span>Fan: {{ store.latestTelemetry?.fanRpm ?? 0 }} RPM</span>
            <span>Util: {{ store.latestTelemetry?.gpuUtilPct.toFixed(0) ?? 0 }}%</span>
          </div>
        </div>
      </AyuCard>

      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>VRAM Allocation</span>
            <AyuBadge tone="warning" variant="soft" mono>{{ activeVramLabel }}</AyuBadge>
          </div>
          <div class="gbs-kpi-value">
            {{ store.latestTelemetry ? (store.latestTelemetry.vramUsedMb / 1024).toFixed(1) : '--' }} GB
          </div>
          <TelemetrySparkline :values="vramSeries" label="VRAM usage history in MiB" tone="warning" />
          <div class="gbs-kpi-meta">
            <span>{{ store.latestTelemetry?.vramUsedMb.toFixed(0) ?? 0 }} MiB</span>
            <span>Host RAM: {{ store.latestTelemetry?.ramUsedGb?.toFixed(1) ?? '--' }} GB</span>
          </div>
        </div>
      </AyuCard>

      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>GPU Core Clock</span>
            <AyuBadge tone="success" variant="soft" mono>MHz</AyuBadge>
          </div>
          <div class="gbs-kpi-value">
            {{ store.latestTelemetry?.coreClockMhz.toFixed(0) ?? '--' }}
          </div>
          <TelemetrySparkline :values="clockSeries" label="GPU core clock history in MHz" tone="success" />
          <div class="gbs-kpi-meta">
            <span>Mem: {{ store.latestTelemetry?.memClockMhz.toFixed(0) ?? '--' }} MHz</span>
            <span>CPU: {{ store.latestTelemetry?.cpuUtilPct?.toFixed(0) ?? '--' }}%</span>
          </div>
        </div>
      </AyuCard>
    </div>

    <div class="gbs-grid-2">
      <!-- Active Hardware Profile Snapshot -->
      <AyuCard variant="elevated" padding="lg">
        <div class="gbs-card-head">
          <h2 class="gbs-section-title">Active Profile Validation</h2>
          <AyuBadge v-if="store.activeProfile" tone="primary" variant="soft">
            {{ store.activeProfile.label }}
          </AyuBadge>
        </div>
        <AyuDataList :items="profileDataItems" orientation="horizontal" size="2" />
      </AyuCard>

      <!-- Workload Queue Readiness -->
      <AyuCard variant="elevated" padding="lg">
        <div class="gbs-card-head">
          <h2 class="gbs-section-title">Workload Queue Readiness</h2>
          <AyuButton size="sm" variant="soft" :loading="probing" @click="testEndpoints">
            <AyuIcon name="rotateCcw" size="sm" />
            Test Endpoints
          </AyuButton>
        </div>

        <div class="gbs-queue-list">
          <div class="gbs-queue-row">
            <div class="gbs-stack-sm">
              <strong>LLM Streaming Suite</strong>
              <span class="gbs-muted-sm">{{ llmCount }} prompt presets &times; 4-model matrix (OpenAI SSE / Ollama)</span>
            </div>
            <div class="gbs-actions">
              <AyuBadge tone="info" variant="soft" mono>{{ store.settings.ollamaEndpoint }}</AyuBadge>
              <AyuButton size="sm" variant="ghost" @click="store.setActiveView('suite')">Configure</AyuButton>
            </div>
          </div>

          <div class="gbs-queue-row">
            <div class="gbs-stack-sm">
              <strong>ComfyUI Generative Engine</strong>
              <span class="gbs-muted-sm">{{ comfyCount }} modern 16 GB presets (Z-Image, FLUX 3, Krea 2, Qwen 2.1)</span>
            </div>
            <div class="gbs-actions">
              <AyuBadge tone="info" variant="soft" mono>{{ store.settings.comfyuiEndpoint }}</AyuBadge>
              <AyuButton size="sm" variant="ghost" @click="store.setActiveView('suite')">Inspect</AyuButton>
            </div>
          </div>

          <div class="gbs-queue-row">
            <div class="gbs-stack-sm">
              <strong>Gaming Telemetry (PresentMon)</strong>
              <span class="gbs-muted-sm">{{ gamingCount }} titles · Hotkey {{ store.settings.globalHotkey }} &amp; CSV Import</span>
            </div>
            <div class="gbs-actions">
              <AyuBadge :tone="store.elevationStatus?.isWindows ? 'warning' : 'neutral'" variant="soft" mono>
                {{ store.elevationStatus?.isWindows ? 'WIN ETW' : 'CSV READY' }}
              </AyuBadge>
              <AyuButton size="sm" variant="ghost" @click="store.setActiveView('history')">Import</AyuButton>
            </div>
          </div>
        </div>

        <div v-if="store.endpointHealth.length" class="gbs-health-grid">
          <div v-for="ep in store.endpointHealth" :key="ep.endpointUrl" class="gbs-health-item">
            <AyuBadge :tone="ep.reachable ? 'success' : 'warning'" variant="soft" dot>
              {{ ep.serviceType.toUpperCase() }}
            </AyuBadge>
            <span class="gbs-muted-sm">{{ ep.details }}</span>
          </div>
        </div>
      </AyuCard>
    </div>

    <!-- Pre-Swap Execution Checklist (PRD §11.2) -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <div class="gbs-stack-sm">
          <h2 class="gbs-section-title">Pre-Swap Execution Checklist (PRD §11.2)</h2>
          <span class="gbs-muted-sm">Persisted locally in SQLite to track RX 6950 XT &rarr; RTX 4080 Super transition.</span>
        </div>
        <AyuBadge :tone="checklistDone === store.preswapSteps.length ? 'success' : 'primary'" variant="soft" mono>
          {{ checklistDone }}/{{ store.preswapSteps.length }} DONE
        </AyuBadge>
      </div>

      <AyuProgress :value="checklistDone" :max="Math.max(1, store.preswapSteps.length)" tone="primary" />

      <div class="gbs-checklist">
        <div v-for="step in store.preswapSteps" :key="step.id" class="gbs-check-row">
          <AyuCheckbox
            :model-value="step.completed"
            :label="`${step.id}. ${step.title}`"
            @update:model-value="(v) => store.togglePreswapStep(step.id, v)"
          />
          <span class="gbs-check-desc">{{ step.description }}</span>
        </div>
      </div>
    </AyuCard>
  </section>
</template>

<style scoped>
.gbs-muted-sm {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}

.gbs-queue-list {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.gbs-queue-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  padding: var(--space-3);
  border-radius: var(--radius-panel);
  background-color: var(--bg-panel);
  border: var(--border-width-thin) solid var(--border-default);
}

.gbs-health-grid {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  padding-top: var(--space-2);
  border-top: var(--border-width-thin) solid var(--border-default);
}

.gbs-health-item {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.gbs-checklist {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.gbs-check-row {
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-panel);
  background-color: var(--bg-panel);
  border: var(--border-width-thin) solid var(--border-default);
}

.gbs-check-desc {
  padding-inline-start: 28px;
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}
</style>
