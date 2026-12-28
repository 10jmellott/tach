<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCard,
  AyuIcon,
  AyuTable,
  useToast,
} from '@10jmellott/ayu-radix'
import type { TableColumn } from '@10jmellott/ayu-radix/components/Table.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import { bridge } from '@/services/tauriBridge'
import TelemetrySparkline from '@/components/TelemetrySparkline.vue'
import { downloadTextFile, exportProfileReport, profileSlug, type ProfileExportFormat } from '@/utils/profileExport'

const store = useBenchStore()
const toast = useToast()

async function refreshHardwareDetection() {
  try {
    const info = await store.detectSystemInfo()
    const p = store.activeProfile
    const primary = info.displays[0]?.spec || '-'
    const secondary = info.displays[1]?.spec || undefined
    const hdrEnabled = info.displays[0]?.hdrEnabled ?? false
    const payload = {
      label: p?.label && p.label !== '-' ? p.label : (info.gpuName || 'Detected System'),
      gpuVendor: info.gpuVendor || p?.gpuVendor || '-',
      gpuName: info.gpuName || p?.gpuName || '-',
      vramMb: info.vramMb ?? p?.vramMb ?? 0,
      driverVersion: info.driverVersion || p?.driverVersion || '-',
      vbios: p?.vbios ?? null,
      cpuName: info.cpuName || p?.cpuName || '-',
      ramGb: info.ramGb ?? p?.ramGb ?? 0,
      rebarEnabled: p?.rebarEnabled ?? false,
      hagsEnabled: info.hagsEnabled ?? p?.hagsEnabled ?? false,
      monitorConfigJson: JSON.stringify({
        primary,
        secondary,
        hdrEnabled,
        vrrMode: '-',
      }),
      ambientTempC: p?.ambientTempC ?? null,
      notes: p?.notes ?? 'Auto-detected from local system.',
      gpuCatalogId: p?.gpuCatalogId ?? null,
      gpuArchitecture: p?.gpuArchitecture ?? null,
      gpuMemoryType: p?.gpuMemoryType ?? null,
      gpuMemoryBusBit: p?.gpuMemoryBusBit ?? null,
      gpuMemoryBandwidthGbps: p?.gpuMemoryBandwidthGbps ?? null,
      gpuPcieInterface: p?.gpuPcieInterface ?? null,
      gpuTdpW: p?.gpuTdpW ?? null,
      gpuFp8Native: p?.gpuFp8Native ?? false,
      cpuCatalogId: p?.cpuCatalogId ?? null,
      cpuVendor: info.cpuVendor || p?.cpuVendor || null,
      cpuArchitecture: p?.cpuArchitecture ?? null,
      cpuSocket: p?.cpuSocket ?? null,
      cpuCores: info.cpuCores ?? p?.cpuCores ?? null,
      cpuThreads: info.cpuThreads ?? p?.cpuThreads ?? null,
      chipsetId: p?.chipsetId ?? null,
      chipsetName: p?.chipsetName ?? null,
      motherboardModel: info.motherboardModel || p?.motherboardModel || null,
      biosVersion: info.biosVersion || p?.biosVersion || null,
      ramCatalogId: p?.ramCatalogId ?? null,
      ramType: info.ramType || p?.ramType || null,
      ramSpeedMts: info.ramSpeedMts ?? p?.ramSpeedMts ?? null,
      ramTimings: p?.ramTimings ?? null,
      ramChannels: info.ramChannels || p?.ramChannels || null,
      ramEcc: info.ramEcc ?? p?.ramEcc ?? false,
      storageSpec: info.storageSpec || p?.storageSpec || null,
      psuSpec: p?.psuSpec ?? null,
      osVersion: info.osVersion || p?.osVersion || null,
      powerPlan: info.powerPlan || p?.powerPlan || null,
      chassisCooling: p?.chassisCooling ?? null,
    }
    if (p) {
      await store.updateProfile(p.id, payload)
    } else {
      await store.createProfile(payload)
    }
    toast.push({
      title: 'Hardware detected',
      description: `Displays: ${secondary ? `${primary} + ${secondary}` : primary}`,
      variant: 'success',
    })
  } catch (err) {
    toast.push({
      title: 'Detection failed',
      description: err instanceof Error ? err.message : String(err),
      variant: 'warning',
    })
  }
}

const monitorTopology = computed(() => {
  const raw = store.activeProfile?.monitorConfigJson
  if (!raw) return { primary: '-', secondary: undefined }
  try {
    const parsed = JSON.parse(raw) as { primary?: string; secondary?: string }
    return {
      primary: parsed.primary?.trim() || '-',
      secondary: parsed.secondary?.trim() || undefined,
    }
  } catch {
    return { primary: '-', secondary: undefined }
  }
})

const activeVramLabel = computed(() => {
  const mb = store.activeProfile?.vramMb
  return mb ? `${Math.round(mb / 1024)} GB` : 'VRAM'
})

const profileSubtitle = computed(() => {
  const p = store.activeProfile
  if (!p) return 'No hardware profile yet — click Detect Hardware or create one.'
  return [
    p.gpuArchitecture,
    p.vramMb > 0 ? `${Math.round(p.vramMb / 1024)} GB ${p.gpuMemoryType ?? ''}`.trim() : null,
    p.driverVersion && p.driverVersion !== '-' ? p.driverVersion : null,
    p.cpuName && p.cpuName !== '-' ? p.cpuName : null,
    p.ramGb > 0 ? `${p.ramGb} GB ${p.ramType ?? 'RAM'}${p.ramSpeedMts ? `-${p.ramSpeedMts}` : ''}` : null,
  ]
    .filter(Boolean)
    .join(' · ') || '-'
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

const showTelemetryStrip = computed(() => {
  if (store.settings.sensorProvider === 'simulated') return true
  const sample = store.latestTelemetry
  if (!sample) return false
  const provider = sample.provider?.trim().toLowerCase()
  return Boolean(provider && provider !== 'simulated')
})

const showLhmLaunchPrompt = computed(() =>
  Boolean(
    store.lhmExePath &&
      store.settings.sensorProvider !== 'simulated' &&
      !showTelemetryStrip.value
  )
)

const launchingLhm = ref(false)

async function handleLaunchLhm() {
  launchingLhm.value = true
  try {
    const msg = await bridge.launchLhm()
    void store.enableFastRecheck()
    toast.push({
      title: 'Launching LibreHardwareMonitor',
      description: `${msg} Rechecking Endpoints & GPU metrics every 15s.`,
      variant: 'info',
    })
  } catch (err) {
    toast.push({
      title: 'Launch failed',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  } finally {
    launchingLhm.value = false
  }
}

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
    result:
      r.primaryMetricValue != null
        ? r.moduleType === 'gaming' && r.low1pctFps != null
          ? `${r.primaryMetricValue.toFixed(1)} ${r.primaryMetricLabel} · 1% low ${r.low1pctFps.toFixed(1)}`
          : `${r.primaryMetricValue.toFixed(1)} ${r.primaryMetricLabel}`
        : '—',
    efficiency: r.efficiencyValue != null ? `${r.efficiencyValue.toFixed(2)} ${r.efficiencyLabel}` : '—',
    cv: r.cvPct != null ? `${r.cvPct.toFixed(1)}%` : '—',
    unstable: r.cvPct != null && r.cvPct > 5,
    action: 'Run',
  }))
)

const systemSpecs = computed(() => {
  const p = store.activeProfile
  const d = store.detectedSystem
  // Catalog entry for the GPU: explicit profile link first, otherwise match the detected/profile name.
  const gpuNameForMatch = ((p?.gpuName && p.gpuName !== '-' ? p.gpuName : d?.gpuName) || '').toLowerCase()
  const catGpu =
    store.catalog?.gpus.find((g) => g.id === p?.gpuCatalogId) ??
    (gpuNameForMatch
      ? store.catalog?.gpus.find((g) => {
          const m = g.modelName.toLowerCase()
          return gpuNameForMatch.includes(m) || m.includes(gpuNameForMatch)
        })
      : undefined)
  const specBus = p?.gpuMemoryBusBit ?? catGpu?.memoryBusBit
  const specBw = p?.gpuMemoryBandwidthGbps ?? catGpu?.memoryBandwidthGbps
  const specTdp = p?.gpuTdpW ?? d?.gpuTdpW ?? catGpu?.tdpW
  const gpuSpec = [
    p?.gpuArchitecture ?? catGpu?.architecture,
    p?.gpuMemoryType ?? catGpu?.memoryType,
    specBus ? `${specBus}-bit` : null,
    specBw ? `${specBw} GB/s` : null,
    p?.gpuPcieInterface ?? catGpu?.pcieInterface ?? d?.gpuPcieInterface,
    specTdp ? `${specTdp}W` : null,
  ]
    .filter(Boolean)
    .join(' · ')
  const cpuName = p?.cpuName && p.cpuName !== '-' ? p.cpuName : d?.cpuName || ''
  const cpuCores = p?.cpuCores ?? d?.cpuCores ?? null
  const cpuThreads = p?.cpuThreads ?? d?.cpuThreads ?? null
  const cpuSpec = [
    cpuName,
    cpuCores && cpuThreads ? `${cpuCores}C/${cpuThreads}T` : null,
    p?.cpuSocket ? `(${p.cpuSocket})` : null,
  ]
    .filter(Boolean)
    .join(' ')
  const boardSpec = [
    p?.chipsetName,
    p?.motherboardModel || d?.motherboardModel,
    (p?.biosVersion || d?.biosVersion) ? `BIOS ${p?.biosVersion || d?.biosVersion}` : null,
  ]
    .filter(Boolean)
    .join(' · ')
  const ramGb = p?.ramGb && p.ramGb > 0 ? p.ramGb : d?.ramGb ?? 0
  const ramSpec = [
    ramGb > 0 ? `${ramGb} GB` : null,
    p?.ramType || d?.ramType,
    (p?.ramSpeedMts || d?.ramSpeedMts) ? `${p?.ramSpeedMts || d?.ramSpeedMts} MT/s` : null,
    p?.ramTimings ? `(${p.ramTimings})` : null,
    p?.ramChannels || d?.ramChannels,
    (p?.ramEcc ?? d?.ramEcc) ? 'ECC' : null,
  ]
    .filter(Boolean)
    .join(' ')
  const detectedDisplays = d?.displays?.map((m) => m.spec).filter(Boolean).join(' + ') || ''
  const profileDisplays = monitorTopology.value.secondary
    ? `${monitorTopology.value.primary} + ${monitorTopology.value.secondary}`
    : monitorTopology.value.primary !== '-'
      ? monitorTopology.value.primary
      : ''
  const driverVal = (p?.driverVersion && p.driverVersion !== '-' ? p.driverVersion : d?.driverVersion) || '-'
  const osVal = [p?.osVersion || d?.osVersion, p?.powerPlan || d?.powerPlan].filter(Boolean).join(' · ') || '-'
  const hags = d?.hagsEnabled ?? p?.hagsEnabled ?? false
  const rebar = d?.rebarEnabled ?? p?.rebarEnabled ?? false
  const vbios = p?.vbios || d?.vbios || '-'
  const rows = [
    { key: 'GPU', val: (p?.gpuName && p.gpuName !== '-' ? p.gpuName : d?.gpuName) || '-' },
    { key: 'GPU Specs', val: gpuSpec || '-' },
    { key: 'Driver / VBIOS', val: `${driverVal} · ${vbios}` },
    { key: 'CPU', val: cpuSpec || '-' },
    { key: 'Chipset / Board', val: boardSpec || '-' },
    { key: 'System Memory', val: ramSpec || '-' },
    { key: 'Storage', val: p?.storageSpec || d?.storageSpec || '-' },
    { key: 'OS / Power Plan', val: osVal },
    { key: 'ReBAR / HAGS', val: `${rebar ? 'Enabled' : 'Off'} / ${hags ? 'On' : 'Off'}` },
    { key: 'Displays', val: profileDisplays || detectedDisplays || '-' },
  ]

  return rows
})

async function launchPreset(presetId: string) {
  store.selectedPresetId = presetId
  store.setActiveView('monitor')
  await store.startRun(store.activeProfileId, presetId, false)
  toast.push({
    title: 'Benchmark started',
    description: `${presetId} running on local machine.`,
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
          variant="secondary"
          :loading="store.detectingSystem"
          @click="refreshHardwareDetection"
        >
          <AyuIcon name="refresh" size="sm" />
          Detect Hardware
        </AyuButton>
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

    <!-- LHM Launch Prompt (shown when installed but not responding) -->
    <AyuCard v-if="showLhmLaunchPrompt" variant="panel" padding="md">
      <div class="gbs-card-head">
        <div>
          <h2 class="gbs-section-title">LibreHardwareMonitor Not Responding</h2>
          <p class="gbs-muted-sm">
            Launch it minimized in the background with its web server enabled (port 8085) to measure GPU clock speeds and temperatures.
          </p>
        </div>
        <AyuButton
          size="sm"
          variant="primary"
          :loading="launchingLhm"
          @click="handleLaunchLhm"
        >
          Launch LibreHardwareMonitor
        </AyuButton>
      </div>
    </AyuCard>

    <!-- Section 1: Live Telemetry Instrument Strip (shown only for real data or explicit simulation) -->
    <div v-if="showTelemetryStrip" class="gbs-grid-4">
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

    <!-- Section 2: Active Card Performance Scoreboard (shown only when runs exist) -->
    <AyuCard v-if="activeCompletedRuns.length > 0" variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <div class="gbs-stack-sm">
          <h2 class="gbs-section-title">Measured Performance</h2>
          <span class="gbs-muted-sm tabular-nums">
            {{ scoreboardEntries.length }} benchmark(s) measured · {{ activeCompletedRuns.length }} completed run(s)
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
            {{ domainSummary.llm.primary != null ? `${domainSummary.llm.primary.toFixed(1)} tok/s` : '-' }}
          </strong>
          <span class="gbs-muted-sm tabular-nums">
            {{ domainSummary.llm.eff != null ? `${domainSummary.llm.eff.toFixed(2)} tok/s/W` : '-' }}
          </span>
        </div>
        <div class="gbs-domain-cell">
          <span class="gbs-eyebrow">Generative</span>
          <strong class="gbs-domain-val tabular-nums">
            {{ domainSummary.comfy.primary != null ? `${domainSummary.comfy.primary.toFixed(1)} s` : '-' }}
          </strong>
          <span class="gbs-muted-sm tabular-nums">
            {{ domainSummary.comfy.eff != null ? `${domainSummary.comfy.eff.toFixed(2)} img/Wh` : '-' }}
          </span>
        </div>
        <div class="gbs-domain-cell">
          <span class="gbs-eyebrow">Gaming</span>
          <strong class="gbs-domain-val tabular-nums">
            {{ domainSummary.gaming.primary != null ? `${domainSummary.gaming.primary.toFixed(1)} FPS` : '-' }}
          </strong>
          <span class="gbs-muted-sm tabular-nums">
            {{ domainSummary.gaming.eff != null ? `${domainSummary.gaming.eff.toFixed(2)} FPS/W` : '-' }}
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
    </AyuCard>

    <!-- Section 4: Current Hardware -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">Current Hardware</h2>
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
</style>
