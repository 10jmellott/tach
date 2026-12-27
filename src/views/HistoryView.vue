<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCard,
  AyuCode,
  AyuDataList,
  AyuDialog,
  AyuIcon,
  AyuInput,
  AyuSelect,
  AyuSwitch,
  AyuTable,
  useToast,
} from '@10jmellott/ayu-radix'
import type { DataListItem } from '@10jmellott/ayu-radix/components/DataList.vue'
import type { TableColumn, TableRow } from '@10jmellott/ayu-radix/components/Table.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import type { RunDetail, RunListItem } from '@/types/bench'
import { downloadTextFile, exportProfileReport, profileSlug, type ProfileExportFormat } from '@/utils/profileExport'

const store = useBenchStore()
const toast = useToast()

const search = ref('')
const moduleFilter = ref('all')
const profileFilter = ref('active')
const unstableOnly = ref(false)

const drawerOpen = ref(false)
const detail = ref<RunDetail | null>(null)
const deletingRun = ref(false)

const importOpen = ref(false)
const importForm = ref({
  presetId: 'GAME-POE2-4K',
  gameTitle: 'Path of Exile 2',
  api: 'DirectX 12',
  resolution: '3840x2160',
  presetLabel: 'High',
  upscalerMode: 'Native (100%)',
  rtEnabled: false,
  avgPowerW: '320',
  csvContent:
    'Application,PresentMode,SyncInterval,MsBetweenPresents,MsBetweenDisplayChange,MsGpuActive,MsUntilRenderComplete\nPathOfExile2.exe,Hardware Composed: Independent Flip,0,12.8,13.9,12.1,12.4\nPathOfExile2.exe,Hardware Composed: Independent Flip,0,13.1,13.9,12.4,12.6\nPathOfExile2.exe,Hardware Composed: Independent Flip,0,12.5,13.9,11.9,12.2\nPathOfExile2.exe,Hardware Composed: Independent Flip,0,34.8,27.8,14.2,15.0',
})

const moduleOptions = [
  { value: 'all', label: 'All Modules' },
  { value: 'llm', label: 'LLM Inference' },
  { value: 'comfyui', label: 'ComfyUI Generative' },
  { value: 'gaming', label: 'Gaming / PresentMon' },
]

const profileOptions = computed(() => [
  { value: 'active', label: `Current Card (${store.activeProfile?.label ?? 'Active'})` },
  { value: 'all', label: 'All Profiles' },
  ...store.profiles.map((p) => ({ value: p.id, label: p.label })),
])

const effectiveProfileId = computed(() =>
  profileFilter.value === 'active' ? store.activeProfileId : profileFilter.value
)

const gamingPresetOptions = computed(() =>
  store.presets
    .filter((p) => p.moduleType === 'gaming')
    .map((p) => ({ value: p.id, label: `${p.id} — ${p.presetName}` }))
)

const cols: TableColumn[] = [
  { key: 'timestamp', label: 'Started (UTC)', mono: true },
  { key: 'profileLabel', label: 'Profile' },
  { key: 'presetId', label: 'Preset', mono: true },
  { key: 'moduleType', label: 'Module', mono: true },
  { key: 'metric', label: 'Result', mono: true },
  { key: 'efficiency', label: 'Efficiency', mono: true },
  { key: 'cv', label: 'CV%', mono: true },
  { key: 'status', label: 'Status' },
]

const filteredRuns = computed(() =>
  store.runs.filter((r) => {
    if (moduleFilter.value !== 'all' && r.moduleType !== moduleFilter.value) return false
    if (effectiveProfileId.value !== 'all' && r.profileId !== effectiveProfileId.value) return false
    if (unstableOnly.value && !(r.cvPct != null && r.cvPct > 5)) return false
    if (search.value.trim()) {
      const q = search.value.trim().toLowerCase()
      return (
        r.presetId.toLowerCase().includes(q) ||
        r.presetName.toLowerCase().includes(q) ||
        r.profileLabel.toLowerCase().includes(q)
      )
    }
    return true
  })
)

const rows = computed(() =>
  filteredRuns.value.map((r: RunListItem) => ({
    id: r.id,
    timestamp: r.startedAtUtc.slice(0, 19).replace('T', ' '),
    profileLabel: r.profileLabel,
    presetId: r.presetId,
    moduleType: r.moduleType === 'comfyui' ? 'IMG' : r.moduleType.toUpperCase(),
    metric: r.primaryMetricValue != null ? `${r.primaryMetricValue.toFixed(2)} ${r.primaryMetricLabel}` : '—',
    efficiency: r.efficiencyValue != null ? `${r.efficiencyValue.toFixed(2)} ${r.efficiencyLabel}` : '—',
    cv: r.cvPct != null ? `${r.cvPct.toFixed(1)}%` : '—',
    unstable: r.cvPct != null && r.cvPct > 5,
    status: r.status.toUpperCase(),
  }))
)

const detailSummaryItems = computed<DataListItem[]>(() => {
  if (!detail.value) return []
  const d = detail.value
  const p = d.profile
  const items: DataListItem[] = [
    { label: 'Run ID', value: d.run.id, mono: true, copyable: true },
    { label: 'Profile', value: p.label },
    { label: 'GPU', value: `${p.gpuName} (${Math.round(p.vramMb / 1024)} GB ${p.gpuMemoryType ?? ''}, FP8:${p.gpuFp8Native ? 'Yes' : 'No'})` },
    { label: 'GPU Arch / PCIe', value: `${p.gpuArchitecture ?? '—'} · ${p.gpuPcieInterface ?? '—'} · ${p.gpuTdpW ?? '?'}W`, mono: true },
    { label: 'CPU', value: `${p.cpuName}${p.cpuCores ? ` (${p.cpuCores}C/${p.cpuThreads ?? '?'}T` : ''}${p.cpuSocket ? `, ${p.cpuSocket})` : p.cpuCores ? ')' : ''}` },
    { label: 'Chipset / Board', value: `${p.chipsetName ?? '—'} · ${p.motherboardModel ?? '—'}${p.biosVersion ? ` (BIOS ${p.biosVersion})` : ''}` },
    { label: 'System RAM', value: `${p.ramGb} GB ${p.ramType ?? ''} @ ${p.ramSpeedMts ?? '?'} MT/s${p.ramTimings ? ` · ${p.ramTimings}` : ''}${p.ramEcc ? ' · ECC' : ''}`, mono: true },
    { label: 'Storage / PSU', value: `${p.storageSpec ?? '—'} · ${p.psuSpec ?? '—'}` },
    { label: 'OS / Cooling', value: `${p.osVersion ?? '—'} · ${p.chassisCooling ?? '—'}` },
    { label: 'Preset', value: `${d.preset.id} (${d.preset.presetName})` },
    { label: 'Status', value: d.run.status.toUpperCase(), badgeTone: d.run.status === 'completed' ? 'success' : 'warning' },
    { label: 'Idle Baseline', value: `${d.run.idleTempC?.toFixed(1) ?? '--'}°C · ${d.run.idlePowerW?.toFixed(1) ?? '--'}W`, mono: true },
  ]
  if (d.llmSamples[0]) {
    const s = d.llmSamples[0]
    items.push(
      { label: 'Backend / Quant', value: `${s.backendTag} · ${s.quantLabel}`, mono: true },
      { label: 'TTFT / TPOT p95', value: `${s.ttftMs.toFixed(1)} ms / ${s.tpotP95Ms.toFixed(1)} ms`, mono: true },
      { label: 'Output SHA-256', value: s.outputSha256.slice(0, 16) + '…', mono: true, copyable: true }
    )
  }
  if (d.comfyuiSamples[0]) {
    const s = d.comfyuiSamples[0]
    items.push(
      { label: 'Workflow Hash', value: s.workflowHash, mono: true },
      { label: 'Wall / Energy', value: `${s.wallTimeS.toFixed(2)}s · ${s.energyWh.toFixed(3)} Wh`, mono: true },
      { label: 'SSIM Score', value: s.ssimScore != null ? s.ssimScore.toFixed(3) : '—', mono: true }
    )
  }
  if (d.gamingCaptures[0]) {
    const g = d.gamingCaptures[0]
    items.push(
      { label: '1% / 0.1% Lows', value: `${g.low1pctFps.toFixed(1)} / ${g.low01pctFps.toFixed(1)} FPS`, mono: true },
      { label: 'GPU Busy / Hitches', value: `${g.gpuBusyPct.toFixed(1)}% · ${g.stutterCount} hitches`, mono: true },
      { label: 'Raw CSV Path', value: g.rawCsvPath, mono: true, copyable: true }
    )
  }
  return items
})

async function onRowClick(row: TableRow) {
  detail.value = await store.getRunDetail(row.id)
  drawerOpen.value = true
}

async function handleDeleteRun() {
  if (!detail.value || deletingRun.value) return
  deletingRun.value = true
  try {
    const runId = detail.value.run.id
    const label = detail.value.preset.presetName
    await store.deleteRun(runId)
    drawerOpen.value = false
    detail.value = null
    toast.push({
      title: 'Run deleted',
      description: `Removed run for ${label} from history.`,
      variant: 'info',
    })
  } catch (err) {
    toast.push({
      title: 'Delete failed',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  } finally {
    deletingRun.value = false
  }
}

async function handleExport(format: ProfileExportFormat) {
  const targetId = effectiveProfileId.value === 'all' ? store.activeProfileId : effectiveProfileId.value
  const profile = store.profiles.find((p) => p.id === targetId) ?? store.activeProfile
  if (!profile) return
  const payload = exportProfileReport(profile, filteredRuns.value, format)
  if (format === 'markdown' && navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(payload)
      toast.push({ title: 'Markdown copied', description: `${profile.label} results copied.`, variant: 'success' })
      return
    } catch {
      // Fallback to download
    }
  }
  const ext = format === 'markdown' ? 'md' : format
  const mime = format === 'csv' ? 'text/csv' : 'text/markdown'
  downloadTextFile(payload, `tach-${profileSlug(profile.label)}-results.${ext}`, mime)
  toast.push({ title: `Exported ${format.toUpperCase()}`, description: `Saved ${profile.label} results.`, variant: 'success' })
}

async function handleImportCsv() {
  try {
    const cap = await store.importPresentMonCsv({
      profileId: store.activeProfileId,
      presetId: importForm.value.presetId,
      gameTitle: importForm.value.gameTitle,
      api: importForm.value.api,
      resolution: importForm.value.resolution,
      presetLabel: importForm.value.presetLabel,
      upscalerMode: importForm.value.upscalerMode,
      rtEnabled: importForm.value.rtEnabled,
      avgPowerW: Number(importForm.value.avgPowerW) || 280,
      csvContent: importForm.value.csvContent,
    })
    importOpen.value = false
    toast.push({
      title: 'PresentMon CSV imported',
      description: `${cap.gameTitle}: ${cap.avgFps.toFixed(1)} FPS avg (${cap.low1pctFps.toFixed(1)} 1% low).`,
      variant: 'success',
    })
  } catch (err) {
    toast.push({
      title: 'CSV import failed',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  }
}
</script>

<template>
  <section class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <h1 class="gbs-page-title">Results &amp; Run History</h1>
        <p class="gbs-page-subtitle">
          Measured benchmark runs, stability tracking (CV%), single-card export, and PresentMon CSV import.
        </p>
      </div>
      <div class="gbs-actions">
        <AyuButton size="sm" variant="secondary" @click="handleExport('csv')">Export CSV</AyuButton>
        <AyuButton size="sm" variant="secondary" @click="handleExport('markdown')">
          <AyuIcon name="copy" size="sm" />
          Export Markdown
        </AyuButton>
        <AyuButton size="sm" variant="primary" @click="importOpen = true">
          <AyuIcon name="inbox" size="sm" />
          Import PresentMon CSV
        </AyuButton>
      </div>
    </div>

    <AyuCard variant="elevated" padding="md">
      <div class="gbs-filter-bar">
        <AyuInput
          v-model="search"
          icon="search"
          placeholder="Search preset or profile…"
          style="flex: 1; min-width: 220px"
        />
        <AyuSelect v-model="moduleFilter" :options="moduleOptions" />
        <AyuSelect v-model="profileFilter" :options="profileOptions" />
        <AyuSwitch v-model="unstableOnly" label="CV &gt; 5% only" />
      </div>
    </AyuCard>

    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">Recorded Runs ({{ filteredRuns.length }})</h2>
        <span class="gbs-muted-sm">Click any row to inspect platform snapshot, hashes, and artifacts.</span>
      </div>

      <div v-if="rows.length" class="gbs-table-region" tabindex="0" role="region" aria-label="Recorded benchmark runs">
        <AyuTable
          :columns="cols"
          :rows="rows"
          compact
          striped
          interactive
          @row-click="onRowClick"
        >
          <template #cell-cv="{ row, value }">
            <AyuBadge :tone="row.unstable ? 'warning' : 'success'" variant="soft" mono>
              {{ row.unstable ? `⚠ ${value}` : value }}
            </AyuBadge>
          </template>
          <template #cell-status="{ value }">
            <AyuBadge :tone="value === 'COMPLETED' ? 'success' : 'error'" variant="soft" mono>
              {{ value }}
            </AyuBadge>
          </template>
        </AyuTable>
      </div>
      <p v-else class="gbs-muted-sm">No runs match the current filter criteria.</p>
    </AyuCard>

    <AyuDialog
      v-model="drawerOpen"
      variant="drawer"
      :title="detail ? `${detail.preset.id} — Run Detail` : 'Run Detail'"
      :description="detail ? `${detail.profile.label} · Iteration #${detail.run.iterationIndex}` : undefined"
    >
      <div v-if="detail" class="gbs-stack">
        <AyuDataList :items="detailSummaryItems" orientation="horizontal" size="2" />
        <div class="gbs-stack-sm">
          <h3 class="gbs-section-title">Locked Preset Config Snapshot</h3>
          <AyuCode block size="sm">{{ detail.preset.configJson }}</AyuCode>
        </div>
      </div>

      <template #footer>
        <div class="gbs-actions" style="justify-content: space-between; width: 100%">
          <AyuButton
            v-if="detail"
            variant="destructive"
            :loading="deletingRun"
            @click="handleDeleteRun"
          >
            <AyuIcon name="trash" size="sm" />
            Delete Run
          </AyuButton>
          <span v-else />
          <AyuButton variant="ghost" @click="drawerOpen = false">
            <AyuIcon name="close" size="sm" />
            Close
          </AyuButton>
        </div>
      </template>
    </AyuDialog>

    <AyuDialog
      v-model="importOpen"
      title="Import PresentMon CSV"
      description="Computes Average FPS, 1%/0.1% lows, p50–p99.9 frame times, GPU Busy %, hitch count, and FPS/W."
    >
      <form class="gbs-stack" @submit.prevent="handleImportCsv">
        <div class="gbs-form-grid">
          <AyuSelect v-model="importForm.presetId" label="Target Preset" :options="gamingPresetOptions" />
          <AyuInput v-model="importForm.gameTitle" label="Game Title" />
          <AyuInput v-model="importForm.resolution" label="Resolution" mono />
          <AyuInput v-model="importForm.avgPowerW" label="Avg Board Power (W)" inputmode="numeric" mono />
        </div>
        <div class="gbs-stack-sm">
          <label for="pm-csv-input" class="gbs-muted-sm">PresentMon CSV Payload</label>
          <textarea id="pm-csv-input" v-model="importForm.csvContent" class="gbs-textarea" />
        </div>
        <div class="gbs-actions" style="justify-content: flex-end">
          <AyuButton variant="secondary" @click="importOpen = false">Cancel</AyuButton>
          <AyuButton type="submit" variant="primary">Parse &amp; Import Capture</AyuButton>
        </div>
      </form>
    </AyuDialog>
  </section>
</template>

<style scoped>
.gbs-filter-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.gbs-muted-sm {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}
</style>
