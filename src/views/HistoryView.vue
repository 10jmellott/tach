<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCard,
  AyuDialog,
  AyuIcon,
  AyuInput,
  AyuSelect,
  AyuSwitch,
  AyuTable,
  useToast,
} from '@10jmellott/ayu-radix'
import type { TableColumn, TableRow } from '@10jmellott/ayu-radix/components/Table.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import RunDetailPage from '@/views/RunDetailPage.vue'
import { groupRuns, type RunGroup } from '@/utils/runGroups'
import { downloadTextFile, exportProfileReport, profileSlug, type ProfileExportFormat } from '@/utils/profileExport'
import { isNativeRasterPreset } from '@/utils/gamingBench'
import { formatRunStatus } from '@/utils/labels'

const store = useBenchStore()
const toast = useToast()

const search = ref('')
const moduleFilter = ref('all')
const profileFilter = ref('active')
const unstableOnly = ref(false)

const selectedGroupId = ref<string | null>(null)
const deletingRun = ref(false)

const importOpen = ref(false)
const importForm = ref({
  presetId: 'IMPORT-GAME-CSV',
  gameTitle: 'External Game Capture',
  api: 'DirectX 12',
  resolution: '2560x1440',
  presetLabel: 'High',
  upscalerMode: 'Native (100%)',
  rtEnabled: false,
  avgPowerW: '320',
  csvContent:
    'Application,PresentMode,SyncInterval,MsBetweenPresents,MsBetweenDisplayChange,MsGpuActive,MsUntilRenderComplete\nExternalGame.exe,Hardware Composed: Independent Flip,0,12.8,13.9,12.1,12.4\nExternalGame.exe,Hardware Composed: Independent Flip,0,13.1,13.9,12.4,12.6\nExternalGame.exe,Hardware Composed: Independent Flip,0,12.5,13.9,11.9,12.2\nExternalGame.exe,Hardware Composed: Independent Flip,0,34.8,27.8,14.2,15.0',
})

const moduleOptions = [
  { value: 'all', label: 'All Modules' },
  { value: 'llm', label: 'LLM Inference' },
  { value: 'comfyui', label: 'ComfyUI Generative' },
  { value: 'gaming', label: 'Gaming / Raster' },
]

const profileOptions = computed(() => [
  { value: 'active', label: `Current Card (${store.activeProfile?.label ?? 'Active'})` },
  { value: 'all', label: 'All Profiles' },
  ...store.profiles.map((p) => ({ value: p.id, label: p.label })),
])

const effectiveProfileId = computed(() =>
  profileFilter.value === 'active' ? store.activeProfileId : profileFilter.value
)

const gamingPresetOptions = computed(() => {
  const importable = store.presets
    .filter((p) => p.moduleType === 'gaming' && !isNativeRasterPreset(p.configJson))
    .map((p) => ({ value: p.id, label: `${p.id} — ${p.presetName}` }))
  importable.push({
    value: '__new_import__',
    label: '+ Create new import-only preset from Game Title',
  })
  return importable
})

watch(
  gamingPresetOptions,
  (opts) => {
    if (!opts.length) return
    if (!opts.some((o) => o.value === importForm.value.presetId)) {
      importForm.value.presetId = opts[0]!.value
    }
  },
  { immediate: true }
)

const cols: TableColumn[] = [
  { key: 'timestamp', label: 'Started (UTC)', mono: true },
  { key: 'profileLabel', label: 'Profile' },
  { key: 'presetId', label: 'Preset', mono: true },
  { key: 'iterations', label: 'Iterations', mono: true },
  { key: 'moduleType', label: 'Module' },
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

const filteredGroups = computed(() => groupRuns(filteredRuns.value))

const selectedGroup = computed<RunGroup | null>(
  () => groupRuns(store.runs).find((g) => g.id === selectedGroupId.value) ?? null
)

watch(
  [() => store.pendingRunId, () => store.runs],
  ([runId]) => {
    if (!runId) return
    const match = groupRuns(store.runs).find((g) => g.runs.some((r) => r.id === runId))
    if (match) {
      selectedGroupId.value = match.id
      store.pendingRunId = null
    }
  },
  { immediate: true }
)

const rows = computed(() =>
  filteredGroups.value.map((g: RunGroup) => ({
    id: g.id,
    timestamp: g.startedAtUtc.slice(0, 19).replace('T', ' '),
    profileLabel: g.profileLabel,
    presetId: g.presetId,
    iterations: String(g.runs.length),
    moduleType: g.moduleType === 'comfyui' ? 'IMG' : g.moduleType.toUpperCase(),
    metric: g.primaryMedian != null ? `${g.primaryMedian.toFixed(2)} ${g.primaryMetricLabel} (median)` : '—',
    efficiency: g.efficiencyMedian != null ? `${g.efficiencyMedian.toFixed(2)} ${g.efficiencyLabel}` : '—',
    cv: g.cvPct != null ? `${g.cvPct.toFixed(1)}%` : '—',
    unstable: g.cvPct != null && g.cvPct > 5,
    status: g.status,
  }))
)

function moduleBadgeTone(moduleType: string): 'info' | 'primary' | 'success' | 'neutral' {
  switch (moduleType) {
    case 'LLM':
      return 'info'
    case 'IMG':
      return 'primary'
    case 'GAMING':
      return 'success'
    default:
      return 'neutral'
  }
}

function onRowClick(row: TableRow) {
  selectedGroupId.value = row.id
}

async function handleDeleteRun() {
  const g = selectedGroup.value
  if (!g || deletingRun.value) return
  deletingRun.value = true
  try {
    for (const r of g.runs) await store.deleteRun(r.id)
    selectedGroupId.value = null
    toast.push({
      title: 'Run deleted',
      description: `Removed ${g.runs.length} iteration(s) of ${g.presetName} from history.`,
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
    let targetPresetId = importForm.value.presetId
    if (targetPresetId === '__new_import__') {
      const title = importForm.value.gameTitle.trim() || 'External Game Capture'
      const created = await store.createPreset(
        'gaming',
        `${title} (${importForm.value.resolution})`,
        JSON.stringify({
          importOnly: true,
          captureMode: 'imported',
          gameTitle: title,
          api: importForm.value.api,
          resolution: importForm.value.resolution,
          presetLabel: importForm.value.presetLabel,
          upscalerMode: importForm.value.upscalerMode,
        })
      )
      targetPresetId = created.id
      importForm.value.presetId = created.id
    }
    const cap = await store.importPresentMonCsv({
      profileId: store.activeProfileId,
      presetId: targetPresetId,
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
    <RunDetailPage
      v-if="selectedGroup"
      :group="selectedGroup"
      :deleting="deletingRun"
      @back="selectedGroupId = null"
      @delete="handleDeleteRun"
    />
    <template v-else>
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
        <h2 class="gbs-section-title">Recorded Runs ({{ filteredGroups.length }})</h2>
        <span class="gbs-muted-sm">Iterations of the same run are combined. Click a row for the full report.</span>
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
          <template #cell-moduleType="{ value }">
            <AyuBadge :tone="moduleBadgeTone(String(value))" variant="soft" mono>
              {{ value }}
            </AyuBadge>
          </template>
          <template #cell-cv="{ row, value }">
            <AyuBadge :tone="row.unstable ? 'warning' : 'success'" variant="soft" mono>
              {{ row.unstable ? `⚠ ${value}` : value }}
            </AyuBadge>
          </template>
          <template #cell-status="{ value }">
            <AyuBadge :tone="value === 'completed' ? 'success' : 'error'" variant="soft">
              {{ formatRunStatus(String(value)) }}
            </AyuBadge>
          </template>
        </AyuTable>
      </div>
      <p v-else class="gbs-muted-sm">No runs match the current filter criteria.</p>
    </AyuCard>
    </template>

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
