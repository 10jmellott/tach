<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCallout,
  AyuCard,
  AyuCheckbox,
  AyuIcon,
  AyuProgress,
  AyuSelect,
  AyuTable,
  AyuTabs,
  useToast,
} from '@10jmellott/ayu-radix'
import type { TableColumn } from '@10jmellott/ayu-radix/components/Table.vue'
import type { TabItem } from '@10jmellott/ayu-radix/components/Tabs.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import ComparisonBarChart from '@/components/ComparisonBarChart.vue'
import ImageDiffSlider from '@/components/ImageDiffSlider.vue'
import TelemetryChart from '@/components/TelemetryChart.vue'
import type { ExportFormat } from '@/types/bench'
import { downloadTextFile } from '@/utils/profileExport'

const store = useBenchStore()
const toast = useToast()
const subTab = ref('overview')
const seeding = ref(false)

const profileOptions = computed(() =>
  store.profiles.map((p) => ({ value: p.id, label: p.label }))
)

const tabs = computed<TabItem[]>(() => [
  { id: 'overview', label: 'Overview & Charts', icon: 'dashboard' },
  { id: 'context', label: 'Telemetry & Context', icon: 'tune' },
  { id: 'diff', label: 'Visual Diff', icon: 'aspectRatio' },
  {
    id: 'checklist',
    label: 'Swap Checklist',
    icon: 'check',
    badge: store.preswapSteps.length ? `${checklistDone.value}/${store.preswapSteps.length}` : undefined,
  },
])

const checklistDone = computed(() => store.preswapSteps.filter((s) => s.completed).length)

const cols: TableColumn[] = [
  { key: 'presetId', label: 'Preset', mono: true },
  { key: 'moduleType', label: 'Module', mono: true },
  { key: 'baseline', label: 'Baseline', mono: true },
  { key: 'comparison', label: 'Comparison', mono: true },
  { key: 'speedup', label: 'Speedup', mono: true },
  { key: 'efficiency', label: 'Eff Δ%', mono: true },
  { key: 'stability', label: 'CV%' },
  { key: 'backends', label: 'Backends' },
]

const tableRows = computed(() =>
  (store.comparisonReport?.rows ?? []).map((r) => ({
    id: r.presetId,
    presetId: r.presetId,
    moduleType: r.moduleType === 'comfyui' ? 'IMG' : r.moduleType.toUpperCase(),
    baseline:
      r.baselineLow1pctFps != null
        ? `${r.baselineMedian.toFixed(1)} ${r.unit} · 1% low ${r.baselineLow1pctFps.toFixed(1)}`
        : `${r.baselineMedian.toFixed(1)} ${r.unit}`,
    comparison:
      r.challengerLow1pctFps != null
        ? `${r.challengerMedian.toFixed(1)} ${r.unit} · 1% low ${r.challengerLow1pctFps.toFixed(1)}`
        : `${r.challengerMedian.toFixed(1)} ${r.unit}`,
    speedup: `${r.speedup.toFixed(2)}x`,
    efficiency: `${r.efficiencyDeltaPct >= 0 ? '+' : ''}${r.efficiencyDeltaPct.toFixed(1)}%`,
    stability: `${r.baselineCvPct.toFixed(1)}% / ${r.challengerCvPct.toFixed(1)}%`,
    unstableFlag: r.unstableFlag,
    backends: `${r.baselineBackend} → ${r.challengerBackend}`,
  }))
)

const parityRows = computed(() => {
  const rep = store.comparisonReport
  if (!rep) return []
  const a = rep.baselineProfile
  const b = rep.challengerProfile
  const fmtMon = (raw: string) => {
    try {
      const m = JSON.parse(raw) as { primary?: string; secondary?: string; hdrEnabled?: boolean }
      const parts = [m.primary, m.secondary].filter((s): s is string => Boolean(s && s.trim() && s.trim() !== '-'))
      if (!parts.length) return '-'
      const joined = parts.join(' + ')
      if (/HDR|SDR/i.test(joined)) return joined
      return `${joined} ${m.hdrEnabled ? 'HDR' : 'SDR'}`
    } catch {
      return raw || '-'
    }
  }
  const fields: Array<{ spec: string; a: string; b: string }> = [
    { spec: 'GPU Model', a: a.gpuName || '-', b: b.gpuName || '-' },
    { spec: 'Architecture / VRAM', a: `${a.gpuArchitecture ?? '-'} · ${a.vramMb ? `${Math.round(a.vramMb / 1024)} GB` : '-'}`, b: `${b.gpuArchitecture ?? '-'} · ${b.vramMb ? `${Math.round(b.vramMb / 1024)} GB` : '-'}` },
    { spec: 'Memory / BW', a: `${a.gpuMemoryType ?? '-'} · ${a.gpuMemoryBusBit ?? '-'}b · ${a.gpuMemoryBandwidthGbps ?? '-'} GB/s`, b: `${b.gpuMemoryType ?? '-'} · ${b.gpuMemoryBusBit ?? '-'}b · ${b.gpuMemoryBandwidthGbps ?? '-'} GB/s` },
    { spec: 'PCIe / TDP / FP8', a: `${a.gpuPcieInterface ?? '-'} · ${a.gpuTdpW ?? '-'}W · FP8:${a.gpuFp8Native ? 'Yes' : 'No'}`, b: `${b.gpuPcieInterface ?? '-'} · ${b.gpuTdpW ?? '-'}W · FP8:${b.gpuFp8Native ? 'Yes' : 'No'}` },
    { spec: 'CPU / Socket', a: `${a.cpuName || '-'} (${a.cpuSocket ?? '-'})`, b: `${b.cpuName || '-'} (${b.cpuSocket ?? '-'})` },
    { spec: 'Chipset / Board', a: `${a.chipsetName ?? '-'} · ${a.motherboardModel ?? '-'}`, b: `${b.chipsetName ?? '-'} · ${b.motherboardModel ?? '-'}` },
    { spec: 'System Memory', a: `${a.ramGb ? `${a.ramGb} GB` : '-'} ${a.ramType ?? ''} @ ${a.ramSpeedMts ?? '-'} MT/s${a.ramEcc ? ' ECC' : ''}`, b: `${b.ramGb ? `${b.ramGb} GB` : '-'} ${b.ramType ?? ''} @ ${b.ramSpeedMts ?? '-'} MT/s${b.ramEcc ? ' ECC' : ''}` },
    { spec: 'Storage / PSU', a: `${a.storageSpec ?? '-'} · ${a.psuSpec ?? '-'}`, b: `${b.storageSpec ?? '-'} · ${b.psuSpec ?? '-'}` },
    { spec: 'OS / Power Plan', a: `${a.osVersion ?? '-'} · ${a.powerPlan ?? '-'}`, b: `${b.osVersion ?? '-'} · ${b.powerPlan ?? '-'}` },
    { spec: 'ReBAR / HAGS', a: `${a.rebarEnabled ? 'On' : '-'} / ${a.hagsEnabled ? 'On' : '-'}`, b: `${b.rebarEnabled ? 'On' : '-'} / ${b.hagsEnabled ? 'On' : '-'}` },
    { spec: 'Displays', a: fmtMon(a.monitorConfigJson), b: fmtMon(b.monitorConfigJson) },
    { spec: 'Cooling / Ambient', a: `${a.chassisCooling ?? '-'} · ${a.ambientTempC != null ? `${a.ambientTempC.toFixed(1)}°C` : '-'}`, b: `${b.chassisCooling ?? '-'} · ${b.ambientTempC != null ? `${b.ambientTempC.toFixed(1)}°C` : '-'}` },
  ]
  return fields.map((f) => ({
    id: f.spec,
    spec: f.spec,
    baseline: f.a,
    comparison: f.b,
    parity: f.a === f.b ? 'Match' : 'Diff',
    isMatch: f.a === f.b,
  }))
})

const parityCols: TableColumn[] = [
  { key: 'spec', label: 'Hardware / Platform Field' },
  { key: 'baseline', label: 'Baseline' },
  { key: 'comparison', label: 'Comparison' },
  { key: 'parity', label: 'Parity' },
]

const contextCurve = [
  { tokens: 100, aTtft: 145, bTtft: 68 },
  { tokens: 400, aTtft: 198, bTtft: 84 },
  { tokens: 2048, aTtft: 520, bTtft: 195 },
  { tokens: 8192, aTtft: 1680, bTtft: 610 },
]

async function loadDemoDataset() {
  seeding.value = true
  try {
    const count = await store.seedDemoData()
    toast.push({
      title: 'Demo comparison dataset ready',
      description: `${count} run record(s) available.`,
      variant: 'success',
    })
  } finally {
    seeding.value = false
  }
}

async function handleExport(format: ExportFormat) {
  const payload = await store.exportReport(format)
  if (format === 'markdown' && navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(payload)
      toast.push({ title: 'Markdown copied', description: 'Comparison table copied to clipboard.', variant: 'success' })
      return
    } catch {
      // Fallback to download below
    }
  }
  const ext = format === 'markdown' ? 'md' : format
  const mime =
    format === 'html' ? 'text/html' : format === 'csv' ? 'text/csv' : format === 'json' ? 'application/json' : 'text/markdown'
  downloadTextFile(payload, `tach-comparison.${ext}`, mime)
  toast.push({ title: `Exported ${format.toUpperCase()}`, description: `Downloaded tach-comparison.${ext}`, variant: 'success' })
}
</script>

<template>
  <section class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <h1 class="gbs-page-title">Compare Profiles</h1>
        <p class="gbs-page-subtitle">
          Optional side-by-side comparison between any two recorded hardware profiles.
        </p>
      </div>
      <div class="gbs-actions">
        <AyuButton size="sm" variant="secondary" @click="handleExport('html')">HTML</AyuButton>
        <AyuButton size="sm" variant="secondary" @click="handleExport('csv')">CSV</AyuButton>
        <AyuButton size="sm" variant="secondary" @click="handleExport('json')">JSON</AyuButton>
        <AyuButton size="sm" variant="primary" @click="handleExport('markdown')">
          <AyuIcon name="copy" size="sm" />
          Copy MD
        </AyuButton>
      </div>
    </div>

    <!-- Profile Pin Bar -->
    <AyuCard variant="elevated" padding="md">
      <div class="gbs-pin-bar">
        <div class="gbs-pin-select">
          <AyuSelect
            v-model="store.baselineProfileId"
            label="Baseline"
            :options="profileOptions"
            @update:model-value="store.refreshComparison()"
          />
        </div>
        <AyuBadge tone="neutral" variant="soft" mono>VS</AyuBadge>
        <div class="gbs-pin-select">
          <AyuSelect
            v-model="store.challengerProfileId"
            label="Comparison"
            :options="profileOptions"
            @update:model-value="store.refreshComparison()"
          />
        </div>
        <AyuButton
          v-if="!store.comparisonReport || store.comparisonReport.rows.length === 0"
          variant="secondary"
          :loading="seeding"
          @click="loadDemoDataset"
        >
          Load Demo Dataset
        </AyuButton>
      </div>
    </AyuCard>

    <AyuCallout
      v-if="store.comparisonReport?.fairnessWarnings.length"
      tone="warning"
      title="Methodological Fairness & Platform Parity Checks"
    >
      <ul class="gbs-warning-list">
        <li v-for="(w, idx) in store.comparisonReport.fairnessWarnings" :key="idx">{{ w }}</li>
      </ul>
    </AyuCallout>

    <AyuCard v-if="parityRows.length" variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">Hardware &amp; Platform Parity Matrix</h2>
        <AyuBadge tone="info" variant="soft" mono>
          {{ parityRows.filter((r) => !r.isMatch).length }} DIFFS
        </AyuBadge>
      </div>
      <div class="gbs-table-region" tabindex="0" role="region" aria-label="Hardware and platform parity matrix">
        <AyuTable :columns="parityCols" :rows="parityRows" compact striped>
          <template #cell-parity="{ row, value }">
            <AyuBadge :tone="row.isMatch ? 'success' : 'warning'" variant="soft" mono>{{ value }}</AyuBadge>
          </template>
        </AyuTable>
      </div>
    </AyuCard>

    <AyuTabs v-model="subTab" :tabs="tabs" aria-label="Comparison views">
      <template #overview>
        <div v-if="store.comparisonReport && store.comparisonReport.rows.length" class="gbs-stack">
          <div class="gbs-grid-4">
            <AyuCard variant="elevated" padding="md">
              <div class="gbs-kpi-card">
                <div class="gbs-kpi-label"><span>LLM Decode Speedup</span></div>
                <div class="gbs-kpi-value">
                  {{ store.comparisonReport.avgLlmSpeedup != null ? `${store.comparisonReport.avgLlmSpeedup.toFixed(2)}x` : '—' }}
                </div>
                <div class="gbs-kpi-meta"><span>Avg across paired presets</span></div>
              </div>
            </AyuCard>
            <AyuCard variant="elevated" padding="md">
              <div class="gbs-kpi-card">
                <div class="gbs-kpi-label"><span>ComfyUI Speedup</span></div>
                <div class="gbs-kpi-value">
                  {{ store.comparisonReport.avgComfySpeedup != null ? `${store.comparisonReport.avgComfySpeedup.toFixed(2)}x` : '—' }}
                </div>
                <div class="gbs-kpi-meta"><span>Wall-time reduction</span></div>
              </div>
            </AyuCard>
            <AyuCard variant="elevated" padding="md">
              <div class="gbs-kpi-card">
                <div class="gbs-kpi-label"><span>Gaming Avg Speedup</span></div>
                <div class="gbs-kpi-value">
                  {{ store.comparisonReport.avgGamingSpeedup != null ? `${store.comparisonReport.avgGamingSpeedup.toFixed(2)}x` : '—' }}
                </div>
                <div class="gbs-kpi-meta"><span>Matched titles</span></div>
              </div>
            </AyuCard>
            <AyuCard variant="elevated" padding="md">
              <div class="gbs-kpi-card">
                <div class="gbs-kpi-label"><span>Avg Efficiency Delta</span></div>
                <div class="gbs-kpi-value">
                  {{ store.comparisonReport.avgEfficiencyDeltaPct != null ? `${store.comparisonReport.avgEfficiencyDeltaPct >= 0 ? '+' : ''}${store.comparisonReport.avgEfficiencyDeltaPct.toFixed(1)}%` : '—' }}
                </div>
                <div class="gbs-kpi-meta"><span>tok/s/W · img/Wh · FPS/W</span></div>
              </div>
            </AyuCard>
          </div>

          <AyuCard variant="elevated" padding="lg">
            <ComparisonBarChart
              :rows="store.comparisonReport.rows"
              :baseline-label="store.comparisonReport.baselineProfile.label"
              :challenger-label="store.comparisonReport.challengerProfile.label"
            />
          </AyuCard>

          <AyuCard variant="elevated" padding="lg">
            <h2 class="gbs-section-title">Paired Preset Matrix</h2>
            <div class="gbs-table-region" tabindex="0" role="region" aria-label="Paired preset comparison matrix">
              <AyuTable :columns="cols" :rows="tableRows" compact striped>
                <template #cell-speedup="{ value }">
                  <AyuBadge tone="success" variant="soft" mono>{{ value }}</AyuBadge>
                </template>
                <template #cell-stability="{ row, value }">
                  <AyuBadge :tone="row.unstableFlag ? 'warning' : 'success'" variant="soft" mono>
                    {{ row.unstableFlag ? `⚠ ${value}` : value }}
                  </AyuBadge>
                </template>
              </AyuTable>
            </div>
          </AyuCard>
        </div>

        <AyuCard v-else variant="elevated" padding="lg">
          <div class="gbs-stack">
            <h2 class="gbs-section-title">No shared presets between selected profiles</h2>
            <p class="gbs-page-subtitle">
              Run matching presets on both profiles from Overview or Run, or load the paired demo dataset.
            </p>
            <div class="gbs-actions">
              <AyuButton variant="primary" @click="store.setActiveView('monitor')">Go to Run</AyuButton>
              <AyuButton variant="secondary" :loading="seeding" @click="loadDemoDataset">Load Demo Dataset</AyuButton>
            </div>
          </div>
        </AyuCard>
      </template>

      <template #context>
        <div class="gbs-stack">
          <AyuCard variant="elevated" padding="lg">
            <h2 class="gbs-section-title">LLM Context Scaling Reference (TTFT: 100 &rarr; 8,192 Tokens)</h2>
            <div class="gbs-context-grid">
              <div v-for="pt in contextCurve" :key="pt.tokens" class="gbs-context-row">
                <span class="gbs-context-tok">{{ pt.tokens.toLocaleString() }} tok</span>
                <div class="gbs-context-bars">
                  <div class="gbs-ctx-bar gbs-ctx-bar--a" :style="{ width: `${Math.max(4, (pt.aTtft / 1700) * 100)}%` }" />
                  <div class="gbs-ctx-bar gbs-ctx-bar--b" :style="{ width: `${Math.max(4, (pt.bTtft / 1700) * 100)}%` }" />
                </div>
                <span class="gbs-context-val tabular-nums">{{ pt.aTtft }}ms vs {{ pt.bTtft }}ms</span>
              </div>
            </div>
          </AyuCard>

          <AyuCard variant="elevated" padding="lg">
            <TelemetryChart :samples="store.telemetryHistory.slice(-60)" title="Overlaid Electro-Thermal Telemetry Snapshot" />
          </AyuCard>
        </div>
      </template>

      <template #diff>
        <AyuCard variant="elevated" padding="lg">
          <ImageDiffSlider
            :baseline-label="store.comparisonReport?.baselineProfile.label ?? 'Baseline'"
            :challenger-label="store.comparisonReport?.challengerProfile.label ?? 'Comparison'"
            :ssim-score="0.946"
          />
        </AyuCard>
      </template>

      <template #checklist>
        <AyuCard variant="elevated" padding="lg">
          <div class="gbs-card-head">
            <div class="gbs-stack-sm">
              <h2 class="gbs-section-title">GPU Swap Checklist</h2>
              <span class="gbs-muted-sm">Persisted locally in SQLite to track clean hardware transitions.</span>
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
      </template>
    </AyuTabs>
  </section>
</template>

<style scoped>
.gbs-pin-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: var(--space-3);
}

.gbs-pin-select {
  min-width: 240px;
  flex: 1 1 240px;
}

.gbs-context-grid {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.gbs-context-row {
  display: grid;
  grid-template-columns: 96px 1fr 140px;
  align-items: center;
  gap: var(--space-3);
}

.gbs-context-tok,
.gbs-context-val {
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-strong);
}

.gbs-context-bars {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.gbs-ctx-bar {
  height: 10px;
  border-radius: var(--radius-1);
}

.gbs-ctx-bar--a { background-color: var(--accent-secondary); }
.gbs-ctx-bar--b { background-color: var(--accent-primary); }

.gbs-warning-list {
  margin: 0;
  padding-inline-start: var(--space-4);
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.gbs-muted-sm {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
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
