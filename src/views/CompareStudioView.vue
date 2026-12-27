<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCallout,
  AyuCard,
  AyuIcon,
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

const store = useBenchStore()
const toast = useToast()
const subTab = ref('overview')
const seeding = ref(false)

const profileOptions = computed(() =>
  store.profiles.map((p) => ({ value: p.id, label: p.label }))
)

const tabs: TabItem[] = [
  { id: 'overview', label: 'Overview & Charts', icon: 'dashboard' },
  { id: 'context', label: 'Context Scaling & Telemetry', icon: 'tune' },
  { id: 'diff', label: 'ComfyUI Visual Diff', icon: 'aspectRatio' },
]

const cols: TableColumn[] = [
  { key: 'presetId', label: 'Preset', mono: true },
  { key: 'moduleType', label: 'Module', mono: true },
  { key: 'cardA', label: 'Card A', mono: true },
  { key: 'cardB', label: 'Card B', mono: true },
  { key: 'speedup', label: 'Speedup', mono: true },
  { key: 'efficiency', label: 'Efficiency Δ%', mono: true },
  { key: 'stability', label: 'Stability (CV%)' },
  { key: 'backends', label: 'Backends' },
]

const tableRows = computed(() =>
  (store.comparisonReport?.rows ?? []).map((r) => ({
    id: r.presetId,
    presetId: r.presetId,
    moduleType: r.moduleType.toUpperCase(),
    cardA: `${r.baselineMedian.toFixed(1)} ${r.unit}`,
    cardB: `${r.challengerMedian.toFixed(1)} ${r.unit}`,
    speedup: `${r.speedup.toFixed(2)}x`,
    efficiency: `${r.efficiencyDeltaPct >= 0 ? '+' : ''}${r.efficiencyDeltaPct.toFixed(1)}%`,
    stability: r.unstableFlag
      ? `CV ${r.baselineCvPct.toFixed(1)}% / ${r.challengerCvPct.toFixed(1)}%`
      : `CV ${r.baselineCvPct.toFixed(1)}% / ${r.challengerCvPct.toFixed(1)}%`,
    unstableFlag: r.unstableFlag,
    backends: `${r.baselineBackend} → ${r.challengerBackend}`,
  }))
)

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
      title: 'Demo A/B dataset ready',
      description: `${count} run record(s) available for comparison.`,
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
      toast.push({ title: 'Markdown copied', description: 'Summary table copied to clipboard.', variant: 'success' })
      return
    } catch {
      // Fallback to download below
    }
  }
  const ext = format === 'markdown' ? 'md' : format
  const mime =
    format === 'html' ? 'text/html' : format === 'csv' ? 'text/csv' : format === 'json' ? 'application/json' : 'text/markdown'
  const blob = new Blob([payload], { type: mime })
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = `gpu-bench-ab-report.${ext}`
  link.click()
  URL.revokeObjectURL(url)
  toast.push({ title: `Exported ${format.toUpperCase()}`, description: `Downloaded gpu-bench-ab-report.${ext}`, variant: 'success' })
}
</script>

<template>
  <section class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <h1 class="gbs-page-title">A/B Comparison Studio</h1>
        <p class="gbs-page-subtitle">
          Side-by-side Card A baseline vs Card B challenger deltas, electro-thermal efficiency multipliers, and image parity diffing.
        </p>
      </div>
      <div class="gbs-actions">
        <AyuButton size="sm" variant="secondary" @click="handleExport('html')">Export HTML</AyuButton>
        <AyuButton size="sm" variant="secondary" @click="handleExport('csv')">Export CSV</AyuButton>
        <AyuButton size="sm" variant="secondary" @click="handleExport('json')">Export JSON</AyuButton>
        <AyuButton size="sm" variant="primary" @click="handleExport('markdown')">
          <AyuIcon name="copy" size="sm" />
          Copy Markdown
        </AyuButton>
      </div>
    </div>

    <!-- Profile Pin Bar -->
    <AyuCard variant="elevated" padding="md">
      <div class="gbs-pin-bar">
        <div class="gbs-pin-select">
          <AyuSelect
            v-model="store.baselineProfileId"
            label="Baseline (Card A)"
            :options="profileOptions"
            @update:model-value="store.refreshComparison()"
          />
        </div>
        <AyuBadge tone="neutral" variant="soft" mono>VS</AyuBadge>
        <div class="gbs-pin-select">
          <AyuSelect
            v-model="store.challengerProfileId"
            label="Challenger (Card B)"
            :options="profileOptions"
            @update:model-value="store.refreshComparison()"
          />
        </div>
        <AyuButton
          v-if="!store.comparisonReport || store.comparisonReport.rows.length === 0"
          variant="primary"
          :loading="seeding"
          @click="loadDemoDataset"
        >
          Load Demo A/B Dataset
        </AyuButton>
      </div>
    </AyuCard>

    <AyuCallout tone="warning" title="Methodological Fairness Controls (PRD §11.1)">
      Always verify backend tags (<strong>ROCm/Vulkan</strong> vs <strong>CUDA</strong>), isolate Native vs
      <strong>FSR/DLSS/Frame Gen</strong> presets, and confirm identical dual-monitor refresh/HDR settings across both cards.
    </AyuCallout>

    <template v-if="store.comparisonReport && store.comparisonReport.rows.length">
      <!-- Executive Delta KPIs -->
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
            <div class="gbs-kpi-meta"><span>Wall-time reduction factor</span></div>
          </div>
        </AyuCard>
        <AyuCard variant="elevated" padding="md">
          <div class="gbs-kpi-card">
            <div class="gbs-kpi-label"><span>Gaming Avg Speedup</span></div>
            <div class="gbs-kpi-value">
              {{ store.comparisonReport.avgGamingSpeedup != null ? `${store.comparisonReport.avgGamingSpeedup.toFixed(2)}x` : '—' }}
            </div>
            <div class="gbs-kpi-meta"><span>4K &amp; 1440p evaluation matrix</span></div>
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

      <AyuTabs v-model="subTab" :tabs="tabs" aria-label="A/B comparison views">
        <template #overview>
          <div class="gbs-stack">
            <AyuCard variant="elevated" padding="lg">
              <ComparisonBarChart
                :rows="store.comparisonReport.rows"
                :baseline-label="store.comparisonReport.baselineProfile.label"
                :challenger-label="store.comparisonReport.challengerProfile.label"
              />
            </AyuCard>

            <AyuCard variant="elevated" padding="lg">
              <h2 class="gbs-section-title">Paired Preset Matrix</h2>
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
            </AyuCard>
          </div>
        </template>

        <template #context>
          <div class="gbs-stack">
            <AyuCard variant="elevated" padding="lg">
              <h2 class="gbs-section-title">LLM Context Scaling Curve (TTFT: 100 &rarr; 8,192 Tokens)</h2>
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
              :baseline-label="store.comparisonReport.baselineProfile.label"
              :challenger-label="store.comparisonReport.challengerProfile.label"
              :ssim-score="0.946"
            />
          </AyuCard>
        </template>
      </AyuTabs>
    </template>

    <AyuCard v-else variant="elevated" padding="lg">
      <div class="gbs-stack">
        <h2 class="gbs-section-title">No paired runs yet</h2>
        <p class="gbs-page-subtitle">
          Execute identical presets on Card A and Card B, or load the paired demo dataset to inspect deltas and exports immediately.
        </p>
        <div>
          <AyuButton variant="primary" :loading="seeding" @click="loadDemoDataset">
            Load Demo A/B Dataset
          </AyuButton>
        </div>
      </div>
    </AyuCard>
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
</style>
