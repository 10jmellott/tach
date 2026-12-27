<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCard,
  AyuIcon,
  AyuSelect,
  AyuSwitch,
  AyuTable,
  useToast,
} from '@10jmellott/ayu-radix'
import type { TableColumn } from '@10jmellott/ayu-radix/components/Table.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import TelemetrySparkline from '@/components/TelemetrySparkline.vue'
import { downloadTextFile, exportProfileReport, profileSlug, type ProfileExportFormat } from '@/utils/profileExport'

const store = useBenchStore()
const toast = useToast()
const probing = ref(false)
const quickDryRun = ref(true)

const monitorTopology = computed(() => {
  const raw = store.activeProfile?.monitorConfigJson
  if (!raw) return { primary: '—', secondary: undefined }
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

const profileSubtitle = computed(() => {
  const p = store.activeProfile
  if (!p) return 'Select or create a hardware profile to start measuring.'
  return [
    p.gpuArchitecture,
    `${Math.round(p.vramMb / 1024)} GB ${p.gpuMemoryType ?? ''}`.trim(),
    p.driverVersion,
    p.cpuName,
    `${p.ramGb} GB ${p.ramType ?? 'RAM'}${p.ramSpeedMts ? `-${p.ramSpeedMts}` : ''}`,
  ]
    .filter(Boolean)
    .join(' · ')
})

const presetOptions = computed(() =>
  store.presets.map((p) => ({
    value: p.id,
    label: `[${p.moduleType === 'comfyui' ? 'IMG' : p.moduleType.toUpperCase()}] ${p.id} — ${p.presetName}`,
  }))
)

const tempSeries = computed(() => store.telemetryHistory.map((s) => s.gpuTempC))
const powerSeries = computed(() => store.telemetryHistory.map((s) => s.powerW))
const vramSeries = computed(() => store.telemetryHistory.map((s) => s.vramUsedMb))
const clockSeries = computed(() => store.telemetryHistory.map((s) => s.coreClockMhz))

// Group latest completed run per preset for the active card scoreboard
const activeCompletedRuns = computed(() =>
  store.activeProfileRuns.filter((r) => !r.isWarmup && r.status === 'completed')
)

const scoreboardEntries = computed(() => {
  const byPreset = new Map<string, (typeof activeCompletedRuns.value)[number]>()
  for (const run of activeCompletedRuns.value) {
    const prev = byPreset.get(run.presetId)
    if (!prev || run.startedAtUtc > prev.startedAtUtc) {
      byPreset.set(run.presetId, run)
    }
  }
  return Array.from(byPreset.values()).sort((a, b) => a.presetId.localeCompare(b.presetId))
})

const domainSummary = computed(() => {
  const avg = (vals: number[]) => (vals.length ? vals.reduce((a, b) => a + b, 0) / vals.length : null)
  const calc = (mt: 'llm' | 'comfyui' | 'gaming') => {
    const subset = scoreboardEntries.value.filter((r) => r.moduleType === mt)
    return {
      count: subset.length,
      primary: avg(subset.map((r) => r.primaryMetricValue).filter((v): v is number => v != null)),
      eff: avg(subset.map((r) => r.efficiencyValue).filter((v): v is number => v != null)),
    }
  }
  return {
    llm: calc('llm'),
    comfy: calc('comfyui'),
    gaming: calc('gaming'),
  }
})

const scoreboardCols: TableColumn[] = [
  { key: 'presetId', label: 'Preset', mono: true },
  { key: 'module', label: 'Module', mono: true },
  { key: 'result', label: 'Result', mono: true },
  { key: 'efficiency', label: 'Efficiency', mono: true },
  { key: 'cv', label: 'CV%', mono: true },
  { key: 'action', label: '' },
]

const scoreboardRows = computed(() =>
  scoreboardEntries.value.map((r) => ({
    id: r.presetId,
    presetId: r.presetId,
    module: r.moduleType === 'comfyui' ? 'IMG' : r.moduleType.toUpperCase(),
    result: r.primaryMetricValue != null ? `${r.primaryMetricValue.toFixed(1)} ${r.primaryMetricLabel}` : '—',
    efficiency: r.efficiencyValue != null ? `${r.efficiencyValue.toFixed(2)} ${r.efficiencyLabel}` : '—',
    cv: r.cvPct != null ? `${r.cvPct.toFixed(1)}%` : '—',
    unstable: r.cvPct != null && r.cvPct > 5,
    action: 'Run',
  }))
)

const systemSpecs = computed(() => {
  const p = store.activeProfile
  if (!p) return []
  const gpuSpec = [
    p.gpuArchitecture,
    p.gpuMemoryType,
    p.gpuMemoryBusBit ? `${p.gpuMemoryBusBit}-bit` : null,
    p.gpuMemoryBandwidthGbps ? `${p.gpuMemoryBandwidthGbps} GB/s` : null,
    p.gpuPcieInterface,
    p.gpuTdpW ? `${p.gpuTdpW}W` : null,
  ]
    .filter(Boolean)
    .join(' · ')
  const cpuSpec = [
    p.cpuName,
    p.cpuCores && p.cpuThreads ? `${p.cpuCores}C/${p.cpuThreads}T` : null,
    p.cpuSocket ? `(${p.cpuSocket})` : null,
  ]
    .filter(Boolean)
    .join(' ')
  const boardSpec = [p.chipsetName, p.motherboardModel, p.biosVersion ? `BIOS ${p.biosVersion}` : null]
    .filter(Boolean)
    .join(' · ')
  const ramSpec = [
    `${p.ramGb} GB`,
    p.ramType,
    p.ramSpeedMts ? `${p.ramSpeedMts} MT/s` : null,
    p.ramTimings ? `(${p.ramTimings})` : null,
    p.ramChannels,
    p.ramEcc ? 'ECC' : null,
  ]
    .filter(Boolean)
    .join(' ')
  return [
    { key: 'GPU', val: p.gpuName },
    { key: 'GPU Specs', val: gpuSpec || '—' },
    { key: 'Native FP8', val: p.gpuFp8Native ? 'Yes (Hardware FP8)' : 'No (Fallback)' },
    { key: 'Driver / VBIOS', val: `${p.driverVersion} · ${p.vbios ?? '—'}` },
    { key: 'CPU', val: cpuSpec },
    { key: 'Chipset / Board', val: boardSpec || '—' },
    { key: 'System Memory', val: ramSpec },
    { key: 'Storage', val: p.storageSpec ?? '—' },
    { key: 'PSU', val: p.psuSpec ?? '—' },
    { key: 'OS / Power Plan', val: [p.osVersion, p.powerPlan].filter(Boolean).join(' · ') || '—' },
    { key: 'Cooling', val: p.chassisCooling ?? '—' },
    { key: 'ReBAR / HAGS', val: `${p.rebarEnabled ? 'Enabled' : 'Off'} / ${p.hagsEnabled ? 'On' : 'Off'}` },
    {
      key: 'Displays',
      val: monitorTopology.value.secondary
        ? `${monitorTopology.value.primary} + ${monitorTopology.value.secondary}`
        : monitorTopology.value.primary,
    },
    { key: 'Ambient', val: p.ambientTempC != null ? `${p.ambientTempC.toFixed(1)} °C` : 'Unrecorded' },
  ]
})

const endpointStrip = computed(() => [
  { key: 'ollama', label: 'Ollama', url: store.settings.ollamaEndpoint },
  { key: 'openai', label: 'OpenAI SSE', url: store.settings.openaiEndpoint },
  { key: 'comfyui', label: 'ComfyUI', url: store.settings.comfyuiEndpoint },
  { key: 'presentmon', label: 'PresentMon', url: store.settings.presentmonPath },
])

function healthFor(url: string) {
  return store.endpointHealth.find((e) => e.endpointUrl === url)
}

async function testEndpoints() {
  probing.value = true
  try {
    const res = await store.checkEndpoints()
    const online = res.filter((r) => r.reachable).length
    toast.push({
      title: 'Endpoint probe complete',
      description: `${online}/${res.length} local endpoints responded.`,
      variant: online > 0 ? 'success' : 'info',
    })
  } finally {
    probing.value = false
  }
}

async function launchPreset(presetId: string) {
  store.selectedPresetId = presetId
  store.setActiveView('monitor')
  await store.startRun(store.activeProfileId, presetId, quickDryRun.value)
  toast.push({
    title: quickDryRun.value ? 'Dry-run started' : 'Benchmark started',
    description: `${presetId} running on ${store.activeProfile?.label ?? store.activeProfileId}.`,
    variant: 'info',
  })
}

async function handleExport(format: ProfileExportFormat) {
  const p = store.activeProfile
  if (!p) return
  const payload = exportProfileReport(p, store.activeProfileRuns, format)
  if (format === 'markdown' && navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(payload)
      toast.push({ title: 'Markdown copied', description: `${p.label} summary copied.`, variant: 'success' })
      return
    } catch {
      // Fall through to download
    }
  }
  const ext = format === 'markdown' ? 'md' : format
  const mime = format === 'csv' ? 'text/csv' : format === 'json' ? 'application/json' : 'text/markdown'
  downloadTextFile(payload, `tach-${profileSlug(p.label)}-results.${ext}`, mime)
  toast.push({ title: `Exported ${format.toUpperCase()}`, description: `Saved ${p.label} results.`, variant: 'success' })
}
</script>

<template>
  <section class="gbs-stack">
    <!-- Active Card Header -->
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <span class="gbs-eyebrow">Active Hardware Profile</span>
        <h1 class="gbs-page-title">{{ store.activeProfile?.label ?? 'Active System Overview' }}</h1>
        <p class="gbs-page-subtitle">{{ profileSubtitle }}</p>
      </div>
      <div class="gbs-actions">
        <AyuButton
          size="sm"
          variant="ghost"
          :disabled="!store.activeProfile"
          @click="store.activeProfile && store.openProfileBuilder({ mode: 'edit', editingProfileId: store.activeProfile.id })"
        >
          <AyuIcon name="edit" size="sm" />
          Edit Profile
        </AyuButton>
        <AyuButton
          size="sm"
          variant="secondary"
          @click="store.openProfileBuilder({ mode: 'create', editingProfileId: null })"
        >
          <AyuIcon name="grid" size="sm" />
          New Profile
        </AyuButton>
        <AyuButton size="sm" variant="primary" @click="store.setActiveView('monitor')">
          <AyuIcon name="terminal" size="sm" />
          Open Runner
        </AyuButton>
      </div>
    </div>

    <!-- Section 1: Live Telemetry Instrument Strip -->
    <div class="gbs-grid-4">
      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>Core Temp</span>
            <AyuBadge tone="info" variant="soft" mono>°C</AyuBadge>
          </div>
          <div class="gbs-kpi-value">{{ store.latestTelemetry?.gpuTempC.toFixed(1) ?? '--' }}°</div>
          <TelemetrySparkline :values="tempSeries" label="GPU core temperature history" tone="secondary" />
          <div class="gbs-kpi-meta">
            <span>Hotspot {{ store.latestTelemetry?.hotspotTempC.toFixed(1) ?? '--' }}°C</span>
            <span>Cap {{ store.settings.thermalCoreLimitC }}°C</span>
          </div>
        </div>
      </AyuCard>

      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>Board Power</span>
            <AyuBadge tone="primary" variant="soft" mono>TBP</AyuBadge>
          </div>
          <div class="gbs-kpi-value">{{ store.latestTelemetry?.powerW.toFixed(0) ?? '--' }} W</div>
          <TelemetrySparkline :values="powerSeries" label="Total board power history in watts" tone="primary" />
          <div class="gbs-kpi-meta">
            <span>{{ store.latestTelemetry?.fanRpm ?? 0 }} RPM</span>
            <span>Util {{ store.latestTelemetry?.gpuUtilPct.toFixed(0) ?? 0 }}%</span>
          </div>
        </div>
      </AyuCard>

      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>VRAM Usage</span>
            <AyuBadge tone="warning" variant="soft" mono>{{ activeVramLabel }}</AyuBadge>
          </div>
          <div class="gbs-kpi-value">
            {{ store.latestTelemetry ? (store.latestTelemetry.vramUsedMb / 1024).toFixed(1) : '--' }} GB
          </div>
          <TelemetrySparkline :values="vramSeries" label="VRAM usage history in MiB" tone="warning" />
          <div class="gbs-kpi-meta">
            <span>{{ store.latestTelemetry?.vramUsedMb.toFixed(0) ?? 0 }} MiB</span>
            <span>RAM {{ store.latestTelemetry?.ramUsedGb?.toFixed(1) ?? '--' }} GB</span>
          </div>
        </div>
      </AyuCard>

      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>Core Clock</span>
            <AyuBadge tone="success" variant="soft" mono>MHz</AyuBadge>
          </div>
          <div class="gbs-kpi-value">{{ store.latestTelemetry?.coreClockMhz.toFixed(0) ?? '--' }}</div>
          <TelemetrySparkline :values="clockSeries" label="GPU core clock history in MHz" tone="success" />
          <div class="gbs-kpi-meta">
            <span>Mem {{ store.latestTelemetry?.memClockMhz.toFixed(0) ?? '--' }} MHz</span>
            <span>CPU {{ store.latestTelemetry?.cpuUtilPct?.toFixed(0) ?? '--' }}%</span>
          </div>
        </div>
      </AyuCard>
    </div>

    <!-- Section 2: Quick Benchmark Bar -->
    <AyuCard variant="panel" padding="md">
      <div class="gbs-quick-bar">
        <div class="gbs-quick-bar__select">
          <AyuSelect
            v-model="store.selectedPresetId"
            :options="presetOptions"
            mode="native"
            aria-label="Select benchmark preset"
          />
        </div>
        <AyuSwitch v-model="quickDryRun" label="Dry-Run" />
        <AyuButton
          variant="primary"
          :disabled="store.isRunActive || !store.activeProfile"
          @click="launchPreset(store.selectedPresetId)"
        >
          <AyuIcon name="terminal" size="sm" />
          Run Benchmark
        </AyuButton>
      </div>
    </AyuCard>

    <!-- Section 3: Active Card Performance Scoreboard -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <div class="gbs-stack-sm">
          <h2 class="gbs-section-title">Measured Performance</h2>
          <span class="gbs-muted-sm tabular-nums">
            {{ scoreboardEntries.length }} preset(s) measured · {{ activeCompletedRuns.length }} completed run(s)
          </span>
        </div>
        <div v-if="store.activeProfile" class="gbs-actions">
          <AyuButton size="sm" variant="ghost" @click="handleExport('csv')">CSV</AyuButton>
          <AyuButton size="sm" variant="ghost" @click="handleExport('markdown')">MD</AyuButton>
          <AyuButton size="sm" variant="ghost" @click="handleExport('json')">JSON</AyuButton>
        </div>
      </div>

      <div class="gbs-domain-strip">
        <div class="gbs-domain-cell">
          <span class="gbs-eyebrow">LLM Decode</span>
          <strong class="gbs-domain-val tabular-nums">
            {{ domainSummary.llm.primary != null ? `${domainSummary.llm.primary.toFixed(1)} tok/s` : '—' }}
          </strong>
          <span class="gbs-muted-sm tabular-nums">
            {{ domainSummary.llm.eff != null ? `${domainSummary.llm.eff.toFixed(2)} tok/s/W` : 'No runs' }}
          </span>
        </div>
        <div class="gbs-domain-cell">
          <span class="gbs-eyebrow">Generative</span>
          <strong class="gbs-domain-val tabular-nums">
            {{ domainSummary.comfy.primary != null ? `${domainSummary.comfy.primary.toFixed(1)} s` : '—' }}
          </strong>
          <span class="gbs-muted-sm tabular-nums">
            {{ domainSummary.comfy.eff != null ? `${domainSummary.comfy.eff.toFixed(2)} img/Wh` : 'No runs' }}
          </span>
        </div>
        <div class="gbs-domain-cell">
          <span class="gbs-eyebrow">Gaming</span>
          <strong class="gbs-domain-val tabular-nums">
            {{ domainSummary.gaming.primary != null ? `${domainSummary.gaming.primary.toFixed(1)} FPS` : '—' }}
          </strong>
          <span class="gbs-muted-sm tabular-nums">
            {{ domainSummary.gaming.eff != null ? `${domainSummary.gaming.eff.toFixed(2)} FPS/W` : 'No runs' }}
          </span>
        </div>
      </div>

      <div v-if="scoreboardRows.length" class="gbs-table-region" tabindex="0" role="region" aria-label="Active card measured results">
        <AyuTable :columns="scoreboardCols" :rows="scoreboardRows" compact striped>
          <template #cell-cv="{ row, value }">
            <AyuBadge :tone="row.unstable ? 'warning' : 'success'" variant="soft" mono>
              {{ value }}
            </AyuBadge>
          </template>
          <template #cell-action="{ row }">
            <AyuButton size="sm" variant="soft" @click="launchPreset(String(row.presetId))">
              Run
            </AyuButton>
          </template>
        </AyuTable>
      </div>
      <div v-else class="gbs-empty-state">
        <p class="gbs-muted-sm">
          No benchmarks recorded for <strong>{{ store.activeProfile?.label }}</strong> yet.
        </p>
        <AyuButton size="sm" variant="primary" @click="launchPreset(store.selectedPresetId)">
          Run Selected Preset
        </AyuButton>
      </div>
    </AyuCard>

    <!-- Section 4: Active System Record -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">Active System Record</h2>
        <AyuButton size="sm" variant="ghost" @click="store.setActiveView('catalog')">
          Hardware Catalog
        </AyuButton>
      </div>
      <dl class="gbs-spec-grid">
        <div v-for="item in systemSpecs" :key="item.key" class="gbs-spec-row">
          <dt class="gbs-spec-key">{{ item.key }}</dt>
          <dd class="gbs-spec-val" :title="item.val">{{ item.val }}</dd>
        </div>
      </dl>
    </AyuCard>

    <!-- Compact Local Services Strip -->
    <AyuCard variant="panel" padding="md">
      <div class="gbs-endpoints-strip">
        <div class="gbs-endpoints-items">
          <div v-for="ep in endpointStrip" :key="ep.key" class="gbs-ep-chip">
            <AyuBadge
              :tone="healthFor(ep.url)?.reachable ? 'success' : 'neutral'"
              variant="soft"
              dot
              mono
            >
              {{ ep.label }}
            </AyuBadge>
            <span class="gbs-ep-url">{{ ep.url }}</span>
          </div>
        </div>
        <AyuButton size="sm" variant="soft" :loading="probing" @click="testEndpoints">
          <AyuIcon name="rotateCcw" size="sm" />
          Probe Endpoints
        </AyuButton>
      </div>
    </AyuCard>
  </section>
</template>

<style scoped>
.gbs-muted-sm {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}

.gbs-quick-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.gbs-quick-bar__select {
  flex: 1 1 320px;
  min-width: 240px;
}

.gbs-domain-strip {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--space-3);
}

@media (max-width: 680px) {
  .gbs-domain-strip {
    grid-template-columns: 1fr;
  }
}

.gbs-domain-cell {
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
  padding: var(--space-3);
  border-radius: var(--radius-panel);
  background-color: var(--bg-panel);
  border: var(--border-width-thin) solid var(--border-default);
}

.gbs-domain-val {
  font-family: var(--font-code);
  font-size: var(--text-title-md);
  color: var(--text-strong);
}

.gbs-empty-state {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  padding: var(--space-4);
  border-radius: var(--radius-panel);
  background-color: var(--bg-panel);
  border: var(--border-width-thin) dashed var(--border-default);
}

.gbs-endpoints-strip {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
}

.gbs-endpoints-items {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.gbs-ep-chip {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
}

.gbs-ep-url {
  font-family: var(--font-code);
  font-size: 11px;
  color: var(--text-muted);
}
</style>
