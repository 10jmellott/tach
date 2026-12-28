<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCallout,
  AyuCard,
  AyuCode,
  AyuDataList,
  AyuDialog,
  AyuIcon,
  AyuSelect,
  AyuTable,
} from '@10jmellott/ayu-radix'
import type { DataListItem } from '@10jmellott/ayu-radix/components/DataList.vue'
import type { TableColumn } from '@10jmellott/ayu-radix/components/Table.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import { useElectricityRate } from '@/composables/useElectricityRate'
import { bridge } from '@/services/tauriBridge'
import TelemetryChart from '@/components/TelemetryChart.vue'
import type { ArtifactPreviewPayload, RunDetail } from '@/types/bench'
import { maxOf, median, minOf, runEnergyWh, type RunGroup } from '@/utils/runGroups'
import { formatRunStatus } from '@/utils/labels'

const props = defineProps<{ group: RunGroup; deleting?: boolean }>()
const emit = defineEmits<{ back: []; delete: [] }>()

const store = useBenchStore()

const details = ref<RunDetail[]>([])
const loading = ref(true)
const loadError = ref<string | null>(null)
const chartRun = ref('all')

const deleteConfirmOpen = ref(false)

interface PreviewModalState {
  open: boolean
  title: string
  subtitle: string
  loading: boolean
  error: string | null
  payload: ArtifactPreviewPayload | null
  textFallback: string | null
}

const previewModal = ref<PreviewModalState>({
  open: false,
  title: '',
  subtitle: '',
  loading: false,
  error: null,
  payload: null,
  textFallback: null,
})

async function openFilePreview(title: string, path: string) {
  previewModal.value = {
    open: true,
    title,
    subtitle: path.split(/[/\\]/).pop() || path,
    loading: true,
    error: null,
    payload: null,
    textFallback: null,
  }
  try {
    const payload = await bridge.readArtifactPreview(path)
    previewModal.value.payload = payload
    previewModal.value.subtitle = payload.filename
  } catch (err) {
    previewModal.value.error = err instanceof Error ? err.message : String(err)
  } finally {
    previewModal.value.loading = false
  }
}

function openLlmPreview(row: { iter: number; model: string; tokens: string; ttft: string; tpot: string; decode: string; prefill: string; vram: string; shaRaw: string }) {
  previewModal.value = {
    open: true,
    title: `LLM Output — Iteration #${row.iter}`,
    subtitle: row.model,
    loading: false,
    error: null,
    payload: null,
    textFallback: [
      `Model: ${row.model}`,
      `Tokens (prompt / output): ${row.tokens}`,
      `TTFT: ${row.ttft}`,
      `TPOT (mean / p95): ${row.tpot}`,
      `Decode / Prefill: ${row.decode} / ${row.prefill} tok/s`,
      `Peak VRAM: ${row.vram}`,
      `Output SHA-256: ${row.shaRaw}`,
    ].join('\n'),
  }
}

function confirmDeleteRun() {
  deleteConfirmOpen.value = false
  emit('delete')
}

const { rate: rateNum } = useElectricityRate()

async function load() {
  loading.value = true
  loadError.value = null
  try {
    details.value = await Promise.all(props.group.runs.map((r) => store.getRunDetail(r.id)))
    chartRun.value = 'all'
  } catch (err) {
    loadError.value = err instanceof Error ? err.message : String(err)
  } finally {
    loading.value = false
  }
}
onMounted(load)
watch(() => props.group.id, load)

const measuredIds = computed(() => new Set(props.group.measured.map((r) => r.id)))
const measuredDetails = computed(() => details.value.filter((d) => measuredIds.value.has(d.run.id)))
const first = computed(() => details.value[0] ?? null)

const fmt = (v: number | null | undefined, digits = 1) => (v == null ? '—' : v.toFixed(digits))
const fmtCost = (v: number | null) => (v == null ? '—' : v < 0.01 ? `$${v.toFixed(4)}` : `$${v.toFixed(3)}`)

function durationOf(d: RunDetail): string {
  if (!d.run.endedAtUtc) return '—'
  const s = (Date.parse(d.run.endedAtUtc) - Date.parse(d.run.startedAtUtc)) / 1000
  return s >= 60 ? `${Math.floor(s / 60)}m ${Math.round(s % 60)}s` : `${s.toFixed(1)}s`
}

// ---- Metric cards -----------------------------------------------------------
interface Card {
  label: string
  value: string
  unit?: string
  sub: { k: string; v: string }[]
  tone?: 'warn'
}

const allTelemetry = computed(() => measuredDetails.value.flatMap((d) => d.telemetrySamples))

function statsSub(vals: number[], digits: number, unit: string) {
  return [
    { k: 'Median', v: `${fmt(median(vals), digits)} ${unit}` },
    { k: 'Max', v: `${fmt(maxOf(vals), digits)} ${unit}` },
    { k: 'Min', v: `${fmt(minOf(vals), digits)} ${unit}` },
  ]
}

const energies = computed(() =>
  measuredDetails.value.map(runEnergyWh).filter((x): x is number => x != null)
)
const totalEnergyWh = computed(() => (energies.value.length ? energies.value.reduce((a, b) => a + b, 0) : null))
const costTotal = computed(() => (totalEnergyWh.value == null ? null : (totalEnergyWh.value / 1000) * rateNum.value))
const costPerRun = computed(() => {
  const m = median(energies.value)
  return m == null ? null : (m / 1000) * rateNum.value
})

const cards = computed<Card[]>(() => {
  const g = props.group
  const out: Card[] = []
  const pv = g.measured.map((r) => r.primaryMetricValue).filter((x): x is number => x != null)
  out.push({
    label: g.primaryMetricLabel || 'Primary result',
    value: fmt(median(pv), 2),
    sub: statsSub(pv, 2, g.primaryMetricLabel),
  })
  if (g.moduleType === 'gaming') {
    const capLows = measuredDetails.value.flatMap((d) => d.gamingCaptures.map((c) => c.low1pctFps))
    const low1Vals = capLows.length
      ? capLows
      : g.measured.map((r) => r.low1pctFps).filter((x): x is number => x != null)
    if (low1Vals.length) {
      const cap01Lows = measuredDetails.value.flatMap((d) => d.gamingCaptures.map((c) => c.low01pctFps))
      const sub = statsSub(low1Vals, 1, 'FPS')
      if (cap01Lows.length) {
        sub.push({ k: '0.1% Low', v: `${fmt(median(cap01Lows), 1)} FPS` })
      }
      out.push({
        label: '1% Low',
        value: fmt(median(low1Vals), 1),
        unit: 'FPS',
        sub,
      })
    }
  }
  const ev = g.measured.map((r) => r.efficiencyValue).filter((x): x is number => x != null)
  if (ev.length) {
    out.push({
      label: g.efficiencyLabel || 'Efficiency',
      value: fmt(median(ev), 2),
      sub: statsSub(ev, 2, g.efficiencyLabel),
    })
  }
  out.push({
    label: 'Stability (CV)',
    value: g.cvPct != null ? `${g.cvPct.toFixed(1)}%` : '—',
    tone: g.cvPct != null && g.cvPct > 5 ? 'warn' : undefined,
    sub: [
      { k: 'Iterations', v: String(g.measured.length) },
      { k: 'Warm-ups', v: String(g.runs.length - g.measured.filter((r) => !r.isWarmup).length) },
    ],
  })
  const ts = allTelemetry.value
  if (ts.length) {
    const temps = ts.map((s) => s.gpuTempC)
    const power = ts.map((s) => s.powerW)
    const clk = ts.map((s) => s.coreClockMhz)
    const vram = ts.map((s) => s.vramUsedMb)
    out.push(
      { label: 'GPU Temp', value: fmt(median(temps)), unit: '°C', sub: [
        ...statsSub(temps, 1, '°C').slice(0, 2),
        { k: 'Hotspot max', v: `${fmt(maxOf(ts.map((s) => s.hotspotTempC)))} °C` },
      ] },
      { label: 'Board Power', value: fmt(median(power)), unit: 'W', sub: statsSub(power, 1, 'W') },
      { label: 'Core Clock', value: fmt(median(clk), 0), unit: 'MHz', sub: statsSub(clk, 0, 'MHz') },
      { label: 'VRAM Used', value: fmt(median(vram), 0), unit: 'MiB', sub: statsSub(vram, 0, 'MiB') }
    )
  }
  out.push({
    label: 'Energy Cost',
    value: fmtCost(costPerRun.value),
    unit: '/ iteration',
    sub: [
      { k: 'Total', v: fmtCost(costTotal.value) },
      { k: 'Energy', v: totalEnergyWh.value != null ? `${totalEnergyWh.value.toFixed(2)} Wh` : '—' },
      { k: 'Rate', v: `$${rateNum.value}/kWh` },
    ],
  })
  return out
})

// ---- Chart ------------------------------------------------------------------
const chartOptions = computed(() => [
  { value: 'all', label: 'All iterations (concatenated)' },
  ...details.value
    .filter((d) => d.telemetrySamples.length)
    .map((d) => ({ value: d.run.id, label: `Iteration #${d.run.iterationIndex}${d.run.isWarmup ? ' (warm-up)' : ''}` })),
])
const chartSamples = computed(() => {
  const list =
    chartRun.value === 'all'
      ? [...measuredDetails.value].sort((a, b) => a.run.iterationIndex - b.run.iterationIndex)
      : details.value.filter((d) => d.run.id === chartRun.value)
  return list.flatMap((d) => [...d.telemetrySamples].sort((a, b) => a.elapsedMs - b.elapsedMs))
})
const chartEndLabel = computed(() => {
  if (chartRun.value !== 'all') {
    const s = chartSamples.value.at(-1)
    return s ? `${(s.elapsedMs / 1000).toFixed(0)}s` : 'End'
  }
  return 'End'
})

// ---- Iteration table --------------------------------------------------------
const iterCols = computed<TableColumn[]>(() => [
  { key: 'iter', label: '#', mono: true },
  { key: 'started', label: 'Started (UTC)', mono: true },
  { key: 'duration', label: 'Duration', mono: true },
  { key: 'metric', label: 'Result', mono: true },
  ...(props.group.moduleType === 'gaming' ? [{ key: 'low1pct', label: '1% Low', mono: true }] : []),
  { key: 'eff', label: 'Efficiency', mono: true },
  { key: 'energy', label: 'Energy', mono: true },
  { key: 'cost', label: 'Cost', mono: true },
  { key: 'status', label: 'Status' },
])
const iterRows = computed(() =>
  details.value.map((d) => {
    const item = props.group.runs.find((r) => r.id === d.run.id)
    const e = runEnergyWh(d)
    const low1 = d.gamingCaptures[0]?.low1pctFps ?? item?.low1pctFps ?? null
    return {
      id: d.run.id,
      iter: d.run.isWarmup ? `${d.run.iterationIndex} (warm-up)` : String(d.run.iterationIndex),
      started: d.run.startedAtUtc.slice(0, 19).replace('T', ' '),
      duration: durationOf(d),
      metric: item?.primaryMetricValue != null ? `${item.primaryMetricValue.toFixed(2)} ${item.primaryMetricLabel}` : '—',
      low1pct: low1 != null ? `${low1.toFixed(1)} FPS` : '—',
      eff: item?.efficiencyValue != null ? `${item.efficiencyValue.toFixed(2)} ${item.efficiencyLabel}` : '—',
      energy: e != null ? `${e.toFixed(2)} Wh` : '—',
      cost: fmtCost(e != null ? (e / 1000) * rateNum.value : null),
      status: d.run.status,
    }
  })
)

// ---- Output -----------------------------------------------------------------
const llmRows = computed(() =>
  details.value.flatMap((d) => d.llmSamples.map((s) => ({ iter: d.run.iterationIndex, s })))
)
const comfyRows = computed(() =>
  details.value.flatMap((d) => d.comfyuiSamples.map((s) => ({ iter: d.run.iterationIndex, s })))
)
const gamingRows = computed(() =>
  details.value.flatMap((d) => d.gamingCaptures.map((g) => ({ iter: d.run.iterationIndex, g })))
)
const errors = computed(() => details.value.filter((d) => d.run.errorMessage))

const llmCols: TableColumn[] = [
  { key: 'iter', label: '#', mono: true },
  { key: 'model', label: 'Model', mono: true },
  { key: 'tokens', label: 'Prompt / Output tok', mono: true },
  { key: 'ttft', label: 'TTFT', mono: true },
  { key: 'tpot', label: 'TPOT mean / p95', mono: true },
  { key: 'decode', label: 'Decode t/s', mono: true },
  { key: 'prefill', label: 'Prefill t/s', mono: true },
  { key: 'vram', label: 'Peak VRAM', mono: true },
  { key: 'sha', label: 'Output' },
]
const llmTable = computed(() =>
  llmRows.value.map(({ iter, s }, i) => ({
    id: `${s.runId}-${i}`,
    iter,
    model: `${s.modelName} · ${s.quantLabel}`,
    tokens: `${s.promptTokens} / ${s.outputTokens}`,
    ttft: `${s.ttftMs.toFixed(1)} ms`,
    tpot: `${s.tpotMeanMs.toFixed(1)} / ${s.tpotP95Ms.toFixed(1)} ms`,
    decode: s.decodeTps.toFixed(1),
    prefill: s.prefillTps.toFixed(1),
    vram: `${s.peakVramMb.toFixed(0)} MiB${s.ramSpilloverFlag ? ' ⚠ spill' : ''}`,
    sha: 'Preview',
    shaRaw: s.outputSha256,
  }))
)

const comfyCols: TableColumn[] = [
  { key: 'iter', label: '#', mono: true },
  { key: 'wall', label: 'Wall', mono: true },
  { key: 'sampling', label: 'Sampling', mono: true },
  { key: 'sit', label: 's/it', mono: true },
  { key: 'energy', label: 'Energy', mono: true },
  { key: 'ssim', label: 'SSIM', mono: true },
  { key: 'artifact', label: 'Artifact' },
]
const comfyTable = computed(() =>
  comfyRows.value.map(({ iter, s }) => ({
    id: `${s.runId}-${s.id}`,
    iter,
    wall: `${s.wallTimeS.toFixed(2)} s`,
    sampling: `${s.samplingTimeS.toFixed(2)} s`,
    sit: s.avgSPerIt.toFixed(3),
    energy: `${s.energyWh.toFixed(3)} Wh`,
    ssim: s.ssimScore != null ? s.ssimScore.toFixed(3) : '—',
    artifact: s.artifactPath ?? '',
  }))
)

const gamingCols: TableColumn[] = [
  { key: 'iter', label: '#', mono: true },
  { key: 'api', label: 'API', mono: true },
  { key: 'resolution', label: 'Resolution', mono: true },
  { key: 'upscaler', label: 'Upscaler', mono: true },
  { key: 'fps', label: 'Avg FPS', mono: true },
  { key: 'lows', label: '1% / 0.1% Low', mono: true },
  { key: 'ft', label: 'p95 / p99 ms', mono: true },
  { key: 'busy', label: 'GPU Busy', mono: true },
  { key: 'hitches', label: 'Hitches', mono: true },
  { key: 'csv', label: 'Raw CSV' },
]
const gamingTable = computed(() =>
  gamingRows.value.map(({ iter, g }) => ({
    id: `${g.runId}-${g.id}`,
    iter,
    api: g.api,
    resolution:
      g.renderResolution && g.renderResolution !== g.resolution
        ? `${g.renderResolution} → ${g.resolution}`
        : g.resolution,
    upscaler: g.upscalerMode,
    fps: g.avgFps.toFixed(1),
    lows: `${g.low1pctFps.toFixed(1)} / ${g.low01pctFps.toFixed(1)}`,
    ft: `${g.p95Ms.toFixed(1)} / ${g.p99Ms.toFixed(1)}`,
    busy: `${g.gpuBusyPct.toFixed(1)}%`,
    hitches: g.stutterCount,
    captureMode: g.captureMode,
    csv: g.rawCsvPath,
  }))
)

// ---- Config & details -------------------------------------------------------
const prettyConfig = computed(() => {
  const raw = first.value?.preset.configJson ?? ''
  try {
    return JSON.stringify(JSON.parse(raw), null, 2)
  } catch {
    return raw
  }
})

const detailItems = computed<DataListItem[]>(() => {
  const d = first.value
  if (!d) return []
  const p = d.profile
  const g = props.group
  const items: DataListItem[] = [
    { label: 'Group ID', value: g.id, mono: true, copyable: true },
    { label: 'Preset', value: `${d.preset.id} (${d.preset.presetName})` },
    { label: 'Module', value: g.moduleType.toUpperCase(), mono: true },
    { label: 'Started', value: g.startedAtUtc.slice(0, 19).replace('T', ' ') + ' UTC', mono: true },
    { label: 'Ended', value: g.endedAtUtc ? g.endedAtUtc.slice(0, 19).replace('T', ' ') + ' UTC' : '—', mono: true },
    { label: 'Status', value: formatRunStatus(g.status), badgeTone: g.status === 'completed' ? 'success' : 'warning' },
    { label: 'Idle Baseline', value: `${fmt(d.run.idleTempC)}°C · ${fmt(d.run.idlePowerW)}W`, mono: true },
    { label: 'Profile', value: p.label },
    { label: 'GPU', value: `${p.gpuName} (${Math.round(p.vramMb / 1024)} GB ${p.gpuMemoryType ?? ''}, FP8:${p.gpuFp8Native ? 'Yes' : 'No'})` },
    { label: 'GPU Arch / PCIe', value: `${p.gpuArchitecture ?? '—'} · ${p.gpuPcieInterface ?? '—'} · ${p.gpuTdpW ?? '?'}W`, mono: true },
    { label: 'Driver / VBIOS', value: `${p.driverVersion} · ${p.vbios ?? '—'}`, mono: true },
    { label: 'CPU', value: `${p.cpuName}${p.cpuCores ? ` (${p.cpuCores}C/${p.cpuThreads ?? '?'}T)` : ''}` },
    { label: 'Motherboard', value: `${p.motherboardModel ?? '—'}${p.biosVersion ? ` (BIOS ${p.biosVersion})` : ''}` },
    { label: 'System RAM', value: `${p.ramGb} GB ${p.ramType ?? ''} @ ${p.ramSpeedMts ?? '?'} MT/s${p.ramTimings ? ` · ${p.ramTimings}` : ''}${p.ramEcc ? ' · ECC' : ''}`, mono: true },
    { label: 'Storage', value: `${p.storageSpec ?? '—'}` },
    { label: 'OS', value: `${p.osVersion ?? '—'}` },
    { label: 'ReBAR / HAGS', value: `${p.rebarEnabled ? 'On' : 'Off'} / ${p.hagsEnabled ? 'On' : 'Off'}`, mono: true },
    { label: 'Telemetry', value: allTelemetry.value.length ? `${allTelemetry.value.length} samples (${allTelemetry.value[0]!.provider})` : 'No samples recorded — check Settings → GPU Telemetry Setup', mono: true },
  ]
  const s = d.llmSamples[0]
  if (s) items.push({ label: 'Backend / Endpoint', value: `${s.backendTag} · ${s.endpointType}`, mono: true })
  const c = d.comfyuiSamples[0]
  if (c) items.push({ label: 'Workflow Hash', value: c.workflowHash, mono: true, copyable: true })
  const gc = d.gamingCaptures[0]
  if (gc) {
    items.push({
      label: 'Graphics API / Adapter',
      value: `${gc.api}${gc.adapterName ? ` · ${gc.adapterName}` : ''}`,
      mono: true,
    })
    const resLine =
      gc.renderResolution && gc.renderResolution !== gc.resolution
        ? `${gc.renderResolution} → ${gc.resolution}`
        : gc.resolution
    items.push({
      label: 'Render / Upscaler / MSAA',
      value: `${resLine} · ${gc.upscalerMode}${gc.msaaSamples ? ` · ${gc.msaaSamples}× MSAA` : ''}`,
      mono: true,
    })
    items.push({
      label: 'Capture Mode',
      value: gc.captureMode === 'automated' ? 'Native Rust Renderer' : 'Imported PresentMon CSV',
      mono: true,
    })
  }
  return items
})
</script>

<template>
  <section class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <AyuButton size="sm" variant="soft" @click="emit('back')">
          <AyuIcon name="chevron-left" size="sm" />
          Back to history
        </AyuButton>
        <h1 class="gbs-page-title">{{ group.presetId }} — {{ group.presetName }}</h1>
        <p class="gbs-page-subtitle">
          {{ group.profileLabel }} · {{ group.runs.length }} iteration{{ group.runs.length === 1 ? '' : 's' }} ·
          {{ group.startedAtUtc.slice(0, 19).replace('T', ' ') }} UTC
        </p>
      </div>
      <div class="gbs-actions">
        <AyuButton variant="destructive" :loading="deleting" @click="deleteConfirmOpen = true">
          <AyuIcon name="trash" size="sm" />
          {{ group.runs.length > 1 ? `Delete all ${group.runs.length} runs` : 'Delete Run' }}
        </AyuButton>
      </div>
    </div>

    <AyuCard v-if="loading" variant="elevated" padding="lg">
      <p class="muted">Loading run details…</p>
    </AyuCard>
    <AyuCard v-else-if="loadError" variant="elevated" padding="lg">
      <p class="muted">Failed to load run details: {{ loadError }}</p>
    </AyuCard>

    <template v-else>
      <div class="cards" role="list" aria-label="Key performance metrics">
        <AyuCard
          v-for="c in cards"
          :key="c.label"
          variant="elevated"
          padding="md"
          role="listitem"
        >
          <div class="metric" :class="{ 'metric--warn': c.tone === 'warn' }">
            <span class="metric__label">{{ c.label }}</span>
            <span class="metric__value">
              {{ c.value }}<small v-if="c.unit"> {{ c.unit }}</small>
            </span>
            <dl class="metric__sub">
              <div v-for="s in c.sub" :key="s.k">
                <dt>{{ s.k }}</dt>
                <dd>{{ s.v }}</dd>
              </div>
            </dl>
          </div>
        </AyuCard>
      </div>

      <AyuCard variant="elevated" padding="lg">
        <div class="gbs-card-head">
          <h2 class="gbs-section-title">GPU Metrics Over Run</h2>
          <AyuSelect v-if="chartOptions.length > 2" v-model="chartRun" :options="chartOptions" />
        </div>
        <TelemetryChart
          v-if="chartSamples.length >= 2"
          :samples="chartSamples"
          title="GPU telemetry"
          :height="280"
          start-label="Start"
          :end-label="chartEndLabel"
        />
        <p v-else class="muted">No GPU telemetry samples were recorded for this run.</p>
      </AyuCard>

      <AyuCard variant="elevated" padding="lg">
        <h2 class="gbs-section-title">Iterations</h2>
        <div class="gbs-table-region" tabindex="0" role="region" aria-label="Run iterations">
          <AyuTable :columns="iterCols" :rows="iterRows" compact striped>
            <template #cell-status="{ value }">
              <AyuBadge :tone="value === 'completed' ? 'success' : 'error'" variant="soft">
                {{ formatRunStatus(String(value)) }}
              </AyuBadge>
            </template>
          </AyuTable>
        </div>
      </AyuCard>

      <AyuCard variant="elevated" padding="lg">
        <h2 class="gbs-section-title">Output</h2>
        <div class="gbs-stack">
          <AyuCallout
            v-for="d in errors"
            :key="d.run.id"
            tone="error"
            :title="`Iteration #${d.run.iterationIndex} Error`"
          >
            {{ d.run.errorMessage }}
          </AyuCallout>
          <div v-if="llmTable.length" class="gbs-table-region" tabindex="0" role="region" aria-label="LLM output samples">
            <AyuTable :columns="llmCols" :rows="llmTable" compact striped>
              <template #cell-sha="{ row }">
                <button
                  type="button"
                  class="preview-link"
                  @click="openLlmPreview(row as any)"
                >
                  <span>Preview</span>
                  <svg class="preview-link__icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <path d="M15 3h6v6" />
                    <path d="M10 14 21 3" />
                    <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
                  </svg>
                </button>
              </template>
            </AyuTable>
          </div>
          <div v-if="comfyTable.length" class="gbs-table-region" tabindex="0" role="region" aria-label="ComfyUI output samples">
            <AyuTable :columns="comfyCols" :rows="comfyTable" compact striped>
              <template #cell-artifact="{ row, value }">
                <button
                  v-if="value"
                  type="button"
                  class="preview-link"
                  @click="openFilePreview(`ComfyUI Output — Iteration #${row.iter}`, String(value))"
                >
                  <span>Preview</span>
                  <svg class="preview-link__icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <path d="M15 3h6v6" />
                    <path d="M10 14 21 3" />
                    <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
                  </svg>
                </button>
                <span v-else class="muted">—</span>
              </template>
            </AyuTable>
          </div>
          <div v-if="gamingTable.length" class="gbs-table-region" tabindex="0" role="region" aria-label="Gaming captures">
            <AyuTable :columns="gamingCols" :rows="gamingTable" compact striped>
              <template #cell-csv="{ row, value }">
                <button
                  v-if="value"
                  type="button"
                  class="preview-link"
                  @click="openFilePreview(`${row.captureMode === 'automated' ? 'Frame Telemetry Capture' : 'PresentMon Capture'} — Iteration #${row.iter}`, String(value))"
                >
                  <span>Preview</span>
                  <svg class="preview-link__icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <path d="M15 3h6v6" />
                    <path d="M10 14 21 3" />
                    <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
                  </svg>
                </button>
                <span v-else class="muted">—</span>
              </template>
            </AyuTable>
          </div>
          <p v-if="!llmTable.length && !comfyTable.length && !gamingTable.length && !errors.length" class="muted">
            No output samples were recorded.
          </p>
        </div>
      </AyuCard>

      <div class="two-col">
        <AyuCard variant="elevated" padding="lg">
          <h2 class="gbs-section-title">Locked Preset Config</h2>
          <AyuCode block size="sm">{{ prettyConfig }}</AyuCode>
        </AyuCard>
        <AyuCard variant="elevated" padding="lg">
          <h2 class="gbs-section-title">Run Details</h2>
          <AyuDataList :items="detailItems" orientation="horizontal" size="2" />
        </AyuCard>
      </div>
    </template>

    <!-- Delete Run Confirmation Modal -->
    <AyuDialog
      v-model="deleteConfirmOpen"
      :title="group.runs.length > 1 ? `Delete ${group.runs.length} runs?` : 'Delete run?'"
      :description="`This will permanently remove ${group.runs.length} iteration(s) of ${group.presetName} and any saved artifacts. This action cannot be undone.`"
    >
      <template #footer>
        <div class="gbs-actions" style="justify-content: flex-end; width: 100%">
          <AyuButton variant="ghost" @click="deleteConfirmOpen = false">Cancel</AyuButton>
          <AyuButton variant="destructive" :loading="deleting" @click="confirmDeleteRun">
            <AyuIcon name="trash" size="sm" />
            Confirm Delete
          </AyuButton>
        </div>
      </template>
    </AyuDialog>

    <!-- Asset Preview Modal -->
    <AyuDialog
      v-model="previewModal.open"
      :title="previewModal.title"
      :description="previewModal.subtitle"
    >
      <div class="preview-body">
        <p v-if="previewModal.loading" class="muted">Loading asset preview…</p>
        <p v-else-if="previewModal.error" class="gbs-muted-err">{{ previewModal.error }}</p>
        <AyuCode v-else-if="previewModal.textFallback" block size="sm">{{ previewModal.textFallback }}</AyuCode>
        <template v-else-if="previewModal.payload">
          <img
            v-if="previewModal.payload.kind === 'image' && previewModal.payload.dataUrl"
            :src="previewModal.payload.dataUrl"
            :alt="previewModal.payload.filename"
            class="preview-media"
          />
          <video
            v-else-if="previewModal.payload.kind === 'video' && previewModal.payload.dataUrl"
            :src="previewModal.payload.dataUrl"
            controls
            class="preview-media"
          />
          <AyuCode
            v-else-if="previewModal.payload.kind === 'text' && previewModal.payload.textContent != null"
            block
            size="sm"
          >{{ previewModal.payload.textContent }}</AyuCode>
          <p v-else class="muted">Preview is not available for {{ previewModal.payload.filename }}.</p>
        </template>
      </div>
      <template #footer>
        <div class="gbs-actions" style="justify-content: flex-end; width: 100%">
          <AyuButton variant="secondary" @click="previewModal.open = false">Close</AyuButton>
        </div>
      </template>
    </AyuDialog>
  </section>
</template>

<style scoped>
.cards {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
  gap: var(--space-3);
}

.metric {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.metric__label {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}

.metric__value {
  font-family: var(--font-code);
  font-size: 1.75rem;
  font-weight: 600;
  color: var(--text-primary);
  font-variant-numeric: tabular-nums;
}

.metric__value small {
  font-size: var(--text-body-sm);
  font-weight: 400;
  color: var(--text-muted);
}

.metric--warn .metric__value {
  color: var(--status-warning, var(--status-error));
}

.metric__sub {
  margin: var(--space-2) 0 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: var(--text-code-sm);
  font-family: var(--font-code);
}

.metric__sub div {
  display: flex;
  justify-content: space-between;
  gap: var(--space-2);
}

.metric__sub dt {
  color: var(--text-muted);
}

.metric__sub dd {
  margin: 0;
  color: var(--text-primary);
}

.two-col {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(380px, 1fr));
  gap: var(--space-3);
  align-items: start;
}

.muted {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}

.gbs-muted-err {
  font-size: var(--text-body-sm);
  color: var(--status-error);
}

.preview-link {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--accent-primary);
  font: inherit;
  font-weight: var(--font-weight-medium);
  cursor: pointer;
  text-decoration: none;
}

.preview-link:hover {
  text-decoration: underline;
}

.preview-link__icon {
  flex-shrink: 0;
  opacity: 0.9;
}

.preview-body {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  max-height: 70vh;
  overflow: auto;
}

.preview-media {
  max-width: 100%;
  max-height: 62vh;
  width: auto;
  height: auto;
  margin: 0 auto;
  border-radius: var(--radius-control);
  border: var(--border-width-thin) solid var(--border-default);
  background: var(--bg-panel);
  object-fit: contain;
}
</style>
