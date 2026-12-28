<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCard,
  AyuCode,
  AyuIcon,
  AyuProgress,
  AyuSpinner,
  AyuTable,
  useToast,
} from '@10jmellott/ayu-radix'
import type { TableColumn, TableRow } from '@10jmellott/ayu-radix/components/Table.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import { presetHasRandomSeeds } from '@/utils/comfyWorkflow'
import { apiLabel, formatUpscalerBadge, isNativeRasterPreset, parseNativeBenchConfig, sceneLabel } from '@/utils/gamingBench'
import { formatRunPhase } from '@/utils/labels'
import TelemetryChart from '@/components/TelemetryChart.vue'
import type { RunPhase, SuitePreset } from '@/types/bench'

const store = useBenchStore()
const toast = useToast()

const selectedLlmIds = ref<string[]>([])
const selectedImgIds = ref<string[]>([])
const selectedGamingIds = ref<string[]>([])
const iterationsInput = ref(String(store.settings.measuredIterations || 3))

watch(
  () => store.settings.measuredIterations,
  (val) => {
    if (val > 0) iterationsInput.value = String(val)
  }
)

watch(
  () => store.presets,
  (list) => {
    if (selectedLlmIds.value.length || selectedImgIds.value.length || selectedGamingIds.value.length) return
    const preselected = list.find(
      (p) => p.id === store.selectedPresetId && !p.isArchived && (p.moduleType !== 'gaming' || isNativeRasterPreset(p.configJson))
    )
    if (preselected?.moduleType === 'llm') selectedLlmIds.value = [preselected.id]
    else if (preselected?.moduleType === 'comfyui') selectedImgIds.value = [preselected.id]
    else if (preselected?.moduleType === 'gaming') selectedGamingIds.value = [preselected.id]
  },
  { immediate: true }
)

const totalIterations = computed(() => {
  const n = Math.round(Number(iterationsInput.value))
  if (!Number.isFinite(n) || n < 1) return 1
  return Math.min(20, n)
})

const selectedIds = computed(() => [
  ...selectedLlmIds.value,
  ...selectedImgIds.value,
  ...selectedGamingIds.value,
])

const PHASES: { id: RunPhase; label: string }[] = [
  { id: 'idle', label: 'Idle' },
  { id: 'preflight', label: 'Preflight' },
  { id: 'idle_baseline', label: 'Baseline' },
  { id: 'warmup_run', label: 'Warmup' },
  { id: 'cooldown_gate', label: 'Cooldown' },
  { id: 'measured_run', label: 'Measure' },
  { id: 'finalize', label: 'Finalize' },
  { id: 'complete', label: 'Complete' },
]

function parseConfig(p: SuitePreset): Record<string, unknown> {
  try {
    return JSON.parse(p.configJson) as Record<string, unknown>
  } catch {
    return {}
  }
}

const llmColumns: TableColumn[] = [
  { key: 'name', label: 'Benchmark' },
  { key: 'model', label: 'Model', mono: true },
  { key: 'context', label: 'Context', mono: true },
  { key: 'inputTokens', label: 'Input Tokens', mono: true },
  { key: 'maxTokens', label: 'Max Output', mono: true },
  { key: 'endpoint', label: 'Endpoint', mono: true },
]

const llmRows = computed<TableRow[]>(() =>
  store.presets
    .filter((p) => p.moduleType === 'llm' && !p.isArchived)
    .map((p) => {
      const cfg = parseConfig(p)
      return {
        id: p.id,
        name: p.presetName,
        model: cfg.modelName ? String(cfg.modelName) : '-',
        context: cfg.numCtx ? String(cfg.numCtx) : '-',
        inputTokens: cfg.targetInputTokens ? String(cfg.targetInputTokens) : '-',
        maxTokens: cfg.maxTokens ? String(cfg.maxTokens) : '-',
        endpoint: cfg.endpointType ? String(cfg.endpointType) : '-',
      }
    })
)

const imgColumns: TableColumn[] = [
  { key: 'name', label: 'Benchmark' },
  { key: 'size', label: 'Size', mono: true },
  { key: 'steps', label: 'Steps', mono: true },
  { key: 'batch', label: 'Batch', mono: true },
  { key: 'sampler', label: 'Sampler', mono: true },
]

const imgRows = computed<TableRow[]>(() =>
  store.presets
    .filter((p) => p.moduleType === 'comfyui' && !p.isArchived)
    .map((p) => {
      const cfg = parseConfig(p)
      return {
        id: p.id,
        name: p.presetName,
        size: cfg.resolution ? String(cfg.resolution) : '-',
        steps: cfg.steps ? String(cfg.steps) : '-',
        batch: cfg.batchSize ? String(cfg.batchSize) : '1',
        sampler: cfg.sampler ? String(cfg.sampler) : '-',
      }
    })
)

const gamingColumns: TableColumn[] = [
  { key: 'name', label: 'Benchmark' },
  { key: 'scene', label: 'Scene' },
  { key: 'api', label: 'API', mono: true },
  { key: 'resolution', label: 'Resolution', mono: true },
  { key: 'upscaler', label: 'Upscaler', mono: true },
  { key: 'quality', label: 'Quality / MSAA', mono: true },
]

const gamingRows = computed<TableRow[]>(() =>
  store.presets
    .filter((p) => p.moduleType === 'gaming' && !p.isArchived && isNativeRasterPreset(p.configJson))
    .map((p) => {
      const cfg = parseNativeBenchConfig(p.configJson)
      return {
        id: p.id,
        name: p.presetName,
        scene: sceneLabel(cfg.scene),
        api: apiLabel(cfg.api),
        resolution: cfg.resolution,
        upscaler: formatUpscalerBadge(cfg),
        quality: `${cfg.quality.toUpperCase()} · ${cfg.msaa}×`,
      }
    })
)

const activeBenchmark = computed(() =>
  store.presets.find((p) => p.id === store.orchestratorState.presetId) ?? null
)

const targetHardwareLine = computed(() => {
  const p = store.activeProfile
  const d = store.detectedSystem
  const gpu = (p?.gpuName && p.gpuName !== '-' ? p.gpuName : d?.gpuName) || '-'
  const cpu = (p?.cpuName && p.cpuName !== '-' ? p.cpuName : d?.cpuName) || '-'
  const ramGb = p?.ramGb && p.ramGb > 0 ? p.ramGb : d?.ramGb ?? 0
  const vramGb = p?.vramMb && p.vramMb > 0 ? Math.round(p.vramMb / 1024) : d?.vramMb ? Math.round(d.vramMb / 1024) : 0
  return [
    gpu,
    vramGb > 0 ? `${vramGb} GB` : null,
    cpu !== '-' ? cpu : null,
    ramGb > 0 ? `${ramGb} GB RAM` : null,
  ]
    .filter(Boolean)
    .join(' · ')
})

const currentPhaseIdx = computed(() =>
  PHASES.findIndex((p) => p.id === store.orchestratorState.phase)
)

const statusTone = computed(() => {
  const p = store.orchestratorState.phase
  if (p === 'aborted' || p === 'failed' || p === 'failed_oom') return 'error'
  if (p === 'complete') return 'success'
  if (p === 'cooldown_gate' || p === 'warmup_run') return 'warning'
  if (p === 'idle') return 'neutral'
  return 'info'
})

// Live wall-clock tick so ETA numbers stay responsive between sensor/step updates.
const nowMs = ref(Date.now())
let etaTimer: ReturnType<typeof setInterval> | null = null

function syncEtaTimer(active: boolean) {
  if (active && !etaTimer) {
    nowMs.value = Date.now()
    etaTimer = setInterval(() => {
      nowMs.value = Date.now()
    }, 500)
  } else if (!active && etaTimer) {
    clearInterval(etaTimer)
    etaTimer = null
  }
}

watch(() => store.isRunActive, syncEtaTimer, { immediate: true })
watch(
  () => [store.orchestratorState.updatedAtUtc, store.latestTelemetry?.timestampUtc],
  () => {
    nowMs.value = Date.now()
  }
)

onBeforeUnmount(() => {
  if (etaTimer) {
    clearInterval(etaTimer)
    etaTimer = null
  }
})

function formatDuration(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms) || ms < 0) return '--'
  const totalSec = Math.round(ms / 1000)
  if (totalSec < 60) return `${totalSec}s`
  const mins = Math.floor(totalSec / 60)
  const secs = totalSec % 60
  if (mins < 60) return `${mins}m ${secs.toString().padStart(2, '0')}s`
  const hrs = Math.floor(mins / 60)
  const remMins = mins % 60
  return `${hrs}h ${remMins}m`
}

const activeTotalIterations = computed(() => {
  const fromState = store.orchestratorState.totalIterations
  if (fromState > 0) return fromState
  const b = activeBenchmark.value
  if (b?.moduleType === 'comfyui' && !presetHasRandomSeeds(b.configJson)) return 1
  return totalIterations.value
})

const currentIterationDisplay = computed(() => Math.max(0, store.orchestratorState.iteration))

const totalVramMb = computed(() => {
  const p = store.activeProfile
  const d = store.detectedSystem
  if (p?.vramMb && p.vramMb > 0) return p.vramMb
  if (d?.vramMb && d.vramMb > 0) return d.vramMb
  return 0
})

const activeSessionCompletedRuns = computed(() => {
  const presetId = store.orchestratorState.presetId
  if (!presetId || !store.sessionRunIds.length) return []
  const allowedIds = new Set(store.sessionRunIds)
  return store.activeProfileRuns
    .filter((r) => !r.isWarmup && r.presetId === presetId && r.status === 'completed' && allowedIds.has(r.id))
    .sort((a, z) => a.iterationIndex - z.iterationIndex)
})

function median(values: number[]): number | null {
  if (!values.length) return null
  const sorted = [...values].sort((a, b) => a - b)
  const mid = Math.floor(sorted.length / 2)
  return sorted.length % 2 === 0 ? (sorted[mid - 1]! + sorted[mid]!) / 2 : sorted[mid]!
}

interface EtaSnapshot {
  sampledAtMs: number
  estSingleIterMs: number | null
  currentIterRemainingMs: number | null
  allItersRemainingMs: number | null
  allItersTotalMs: number | null
}

function computeEtaSnapshot(sampledAtMs: number): EtaSnapshot {
  const st = store.orchestratorState
  const b = activeBenchmark.value
  const totalIters = Math.max(1, activeTotalIterations.value)
  const completedCount = store.completedIterationDurationsMs.length
  const avgCompletedMs = completedCount
    ? store.completedIterationDurationsMs.reduce((a, c) => a + c, 0) / completedCount
    : null

  const runElapsedMs =
    store.runStartedAtMs !== null ? Math.max(0, sampledAtMs - store.runStartedAtMs) : null
  const iterElapsedMs =
    store.iterationStartedAtMs !== null ? Math.max(0, sampledAtMs - store.iterationStartedAtMs) : null

  const isNativeRasterMeasured =
    b?.moduleType === 'gaming' && !st.dryRun && st.phase === 'measured_run' && st.totalSteps > 0
  const hasStepProgress = st.totalSteps > 0 && st.currentStep > 0 && st.phase === 'measured_run'
  const stepFraction = hasStepProgress ? Math.min(1, st.currentStep / st.totalSteps) : 0

  // Anchor ETA estimates when a progress sample arrives so ticks count down
  // instead of re-deriving a slower pace during idle gaps between samples.
  let estSingleIterMs: number | null = null
  let currentIterRemainingMs: number | null = null

  if (isNativeRasterMeasured) {
    // For Native Raster, currentStep/totalSteps are measured seconds excluding startup/warmup.
    estSingleIterMs = st.totalSteps * 1000
    currentIterRemainingMs = Math.max(0, (st.totalSteps - st.currentStep) * 1000)
  } else if (hasStepProgress && iterElapsedMs !== null && iterElapsedMs >= 250 && stepFraction > 0) {
    estSingleIterMs = iterElapsedMs / stepFraction
    currentIterRemainingMs = Math.max(0, estSingleIterMs - iterElapsedMs)
  } else if (avgCompletedMs !== null) {
    estSingleIterMs = avgCompletedMs
    if (st.phase === 'measured_run' && iterElapsedMs !== null) {
      currentIterRemainingMs = Math.max(0, avgCompletedMs - iterElapsedMs)
    } else if (st.phase === 'finalize') {
      currentIterRemainingMs = 0
    } else {
      currentIterRemainingMs = avgCompletedMs
    }
  } else if (st.phase === 'measured_run' && st.progressPct > 25 && runElapsedMs !== null && runElapsedMs >= 500) {
    const measuredPct = Math.max(1, st.progressPct - 25)
    const totalMeasuredMs = (runElapsedMs / measuredPct) * 65
    estSingleIterMs = totalMeasuredMs / totalIters
    const currentIterIdx = Math.max(0, st.iteration - 1)
    const iterProgress = Math.max(0, Math.min(1, (measuredPct / 65) * totalIters - currentIterIdx))
    currentIterRemainingMs = Math.max(0, estSingleIterMs * (1 - iterProgress))
  }

  let allItersRemainingMs: number | null = null
  let allItersTotalMs: number | null = null

  if (estSingleIterMs !== null && currentIterRemainingMs !== null) {
    const currentIterNum = Math.max(1, st.iteration || 1)
    const remainingWholeIters =
      st.phase === 'finalize'
        ? 0
        : st.phase === 'measured_run' || st.phase === 'cooldown_gate'
          ? Math.max(0, totalIters - currentIterNum)
          : Math.max(0, totalIters - 1)
    const cooldownGateMs = st.dryRun ? 500 : 1200
    allItersRemainingMs =
      currentIterRemainingMs + remainingWholeIters * (estSingleIterMs + cooldownGateMs)
    if (runElapsedMs !== null) {
      allItersTotalMs = runElapsedMs + allItersRemainingMs
    } else {
      allItersTotalMs = estSingleIterMs * totalIters
    }
  } else if (st.progressPct > 8 && runElapsedMs !== null && runElapsedMs >= 500) {
    const estTotal = runElapsedMs / (st.progressPct / 100)
    allItersTotalMs = estTotal
    allItersRemainingMs = Math.max(0, estTotal - runElapsedMs)
  }

  return {
    sampledAtMs,
    estSingleIterMs,
    currentIterRemainingMs,
    allItersRemainingMs,
    allItersTotalMs,
  }
}

const etaSnapshot = ref<EtaSnapshot>(computeEtaSnapshot(nowMs.value))

watch(
  () => [
    store.orchestratorState.phase,
    store.orchestratorState.iteration,
    store.orchestratorState.totalIterations,
    store.orchestratorState.currentStep,
    store.orchestratorState.totalSteps,
    store.orchestratorState.progressPct,
    store.orchestratorState.updatedAtUtc,
    store.completedIterationDurationsMs.length,
    store.runStartedAtMs,
    store.iterationStartedAtMs,
    activeBenchmark.value?.moduleType,
  ],
  () => {
    const sampledAt = Date.now()
    nowMs.value = sampledAt
    etaSnapshot.value = computeEtaSnapshot(sampledAt)
  },
  { immediate: true }
)

const estimatedDurations = computed(() => {
  const snap = etaSnapshot.value
  const sinceSampleMs = Math.max(0, nowMs.value - snap.sampledAtMs)
  const runElapsedMs =
    store.runStartedAtMs !== null ? Math.max(0, nowMs.value - store.runStartedAtMs) : null
  const iterElapsedMs =
    store.iterationStartedAtMs !== null ? Math.max(0, nowMs.value - store.iterationStartedAtMs) : null
  const currentIterRemainingMs =
    snap.currentIterRemainingMs !== null ? Math.max(0, snap.currentIterRemainingMs - sinceSampleMs) : null
  const allItersRemainingMs =
    snap.allItersRemainingMs !== null ? Math.max(0, snap.allItersRemainingMs - sinceSampleMs) : null

  return {
    currentIterRemainingMs,
    allItersRemainingMs,
    allItersTotalMs: snap.allItersTotalMs,
    runElapsedMs,
    iterElapsedMs,
    estSingleIterMs: snap.estSingleIterMs,
    currentIterRemainingLabel: formatDuration(currentIterRemainingMs),
    allItersRemainingLabel: formatDuration(allItersRemainingMs),
    allItersTotalLabel: formatDuration(snap.allItersTotalMs),
    runElapsedLabel: formatDuration(runElapsedMs),
  }
})

interface HighlightMetric {
  key: string
  label: string
  value: string
  unit: string
  meta: string
  tone: 'neutral' | 'info' | 'success' | 'warning' | 'error'
}

const benchmarkHighlightMetrics = computed<HighlightMetric[]>(() => {
  const st = store.orchestratorState
  const b = activeBenchmark.value
  const moduleType = b?.moduleType
  const completed = activeSessionCompletedRuns.value
  const latestDone = completed.at(-1) ?? null
  const primaryValues = completed
    .map((r) => r.primaryMetricValue)
    .filter((v): v is number => v !== null && Number.isFinite(v))
  const medPrimary = median(primaryValues)
  const cards: HighlightMetric[] = []

  // Primary live reading
  if (moduleType === 'llm' || st.latestDecodeTps != null) {
    cards.push({
      key: 'primary-live',
      label: 'Live Decode Speed',
      value: st.latestDecodeTps != null ? st.latestDecodeTps.toFixed(1) : '--',
      unit: 'tok/s',
      meta: st.latestTtftMs != null ? `TTFT ${st.latestTtftMs.toFixed(1)} ms` : 'Awaiting first token',
      tone: 'info',
    })
  } else if (moduleType === 'gaming' || st.latestFps != null) {
    cards.push({
      key: 'primary-live',
      label: 'Live Frame Rate',
      value: st.latestFps != null ? st.latestFps.toFixed(1) : '--',
      unit: 'FPS',
      meta: st.latestFrameTimeMs != null ? `${st.latestFrameTimeMs.toFixed(2)} ms/frame` : 'Measuring frames',
      tone: 'info',
    })
  } else {
    const pct = st.totalSteps > 0 ? Math.round((st.currentStep / st.totalSteps) * 100) : 0
    cards.push({
      key: 'primary-live',
      label: 'Sampling Progress',
      value: st.totalSteps > 0 ? `${st.currentStep}/${st.totalSteps}` : '--',
      unit: 'steps',
      meta: st.totalSteps > 0 ? `${pct}% of current iteration` : 'Waiting for ComfyUI step',
      tone: 'info',
    })
  }

  // Secondary live metric
  if (moduleType === 'llm' || st.latestTtftMs != null) {
    cards.push({
      key: 'secondary-live',
      label: 'Time to First Token',
      value: st.latestTtftMs != null ? st.latestTtftMs.toFixed(1) : '--',
      unit: 'ms',
      meta: st.totalSteps > 0 ? `Token ${st.currentStep}/${st.totalSteps}` : 'Prefill latency',
      tone: 'neutral',
    })
  } else if (moduleType === 'gaming' || st.latestFrameTimeMs != null) {
    cards.push({
      key: 'secondary-live',
      label: 'Frame Time',
      value: st.latestFrameTimeMs != null ? st.latestFrameTimeMs.toFixed(2) : '--',
      unit: 'ms',
      meta: st.totalSteps > 0 ? `${st.currentStep}/${st.totalSteps}s elapsed` : 'Instantaneous',
      tone: 'neutral',
    })
  } else {
    cards.push({
      key: 'secondary-live',
      label: 'Iteration Elapsed',
      value: estimatedDurations.value.iterElapsedMs != null ? (estimatedDurations.value.iterElapsedMs / 1000).toFixed(1) : '--',
      unit: 's',
      meta: formatRunPhase(st.phase),
      tone: 'neutral',
    })
  }

  // Running median / last completed iteration result
  const medUnit =
    latestDone?.primaryMetricLabel ??
    (moduleType === 'llm' ? 'tok/s' : moduleType === 'gaming' ? 'FPS' : 's')
  cards.push({
    key: 'median-so-far',
    label: 'Median So Far',
    value: medPrimary !== null ? medPrimary.toFixed(2) : '--',
    unit: medUnit,
    meta: latestDone?.primaryMetricValue != null
      ? `Last iter #${latestDone.iterationIndex}: ${latestDone.primaryMetricValue.toFixed(2)} ${latestDone.primaryMetricLabel}`
      : 'Waiting for iter 1 completion',
    tone: completed.length > 0 ? 'success' : 'neutral',
  })

  // Completed iterations progress
  cards.push({
    key: 'iterations-so-far',
    label: 'Iterations Completed',
    value: `${completed.length}/${activeTotalIterations.value}`,
    unit: 'done',
    meta: `Active: iter ${currentIterationDisplay.value}/${activeTotalIterations.value}`,
    tone: completed.length > 0 ? 'success' : 'info',
  })

  return cards
})

function tempTone(tempC: number | null | undefined, limitC: number): 'neutral' | 'info' | 'success' | 'warning' | 'error' {
  if (tempC == null || !Number.isFinite(tempC)) return 'neutral'
  if (tempC >= limitC) return 'error'
  if (tempC >= limitC - 10) return 'warning'
  return 'info'
}

const throttleFlags = computed(() => store.latestTelemetry?.throttleFlags ?? 0)
const throttleActive = computed(() => throttleFlags.value !== 0)

const gpuTelemetryCards = computed<HighlightMetric[]>(() => {
  const t = store.latestTelemetry
  const vramPct =
    t && totalVramMb.value > 0 ? Math.min(100, Math.round((t.vramUsedMb / totalVramMb.value) * 100)) : null
  const fanDisplay =
    t?.fanRpm != null
      ? `${t.fanRpm.toFixed(0)}`
      : t?.fanPct != null
        ? `${t.fanPct.toFixed(0)}`
        : '--'
  const fanUnit = t?.fanRpm != null ? 'RPM' : t?.fanPct != null ? '%' : 'fan'
  const fanMeta =
    t?.fanRpm != null && t?.fanPct != null
      ? `${t.fanPct.toFixed(0)}% duty cycle`
      : t?.fanRpm != null
        ? 'Measured tachometer'
        : t?.fanPct != null
          ? 'Duty cycle'
          : 'Not reported'

  return [
    {
      key: 'gpu-temp',
      label: 'Core Temp',
      value: t ? t.gpuTempC.toFixed(1) : '--',
      unit: '°C',
      meta: `Limit ${store.settings.thermalCoreLimitC.toFixed(0)}°C`,
      tone: tempTone(t?.gpuTempC, store.settings.thermalCoreLimitC),
    },
    {
      key: 'hotspot-temp',
      label: 'Hotspot Temp',
      value: t ? t.hotspotTempC.toFixed(1) : '--',
      unit: '°C',
      meta: `Limit ${store.settings.thermalHotspotLimitC.toFixed(0)}°C`,
      tone: tempTone(t?.hotspotTempC, store.settings.thermalHotspotLimitC),
    },
    {
      key: 'mem-temp',
      label: 'Memory Temp',
      value: t?.memTempC != null ? t.memTempC.toFixed(1) : '--',
      unit: '°C',
      meta: t?.memTempC != null ? 'VRAM junction' : 'Not reported',
      tone: t?.memTempC != null ? tempTone(t.memTempC, 105) : 'neutral',
    },
    {
      key: 'power-w',
      label: 'Board Power',
      value: t ? t.powerW.toFixed(1) : '--',
      unit: 'W',
      meta: store.activeProfile?.gpuTdpW ? `TDP ${store.activeProfile.gpuTdpW}W` : 'Live board draw',
      tone: t && t.powerW > 0 ? 'info' : 'neutral',
    },
    {
      key: 'core-clock',
      label: 'Core Clock',
      value: t ? t.coreClockMhz.toFixed(0) : '--',
      unit: 'MHz',
      meta: 'Shader / graphics clock',
      tone: t && t.coreClockMhz > 0 ? 'success' : 'neutral',
    },
    {
      key: 'mem-clock',
      label: 'Memory Clock',
      value: t ? t.memClockMhz.toFixed(0) : '--',
      unit: 'MHz',
      meta: 'VRAM clock',
      tone: t && t.memClockMhz > 0 ? 'success' : 'neutral',
    },
    {
      key: 'gpu-util',
      label: 'GPU Utilization',
      value: t ? t.gpuUtilPct.toFixed(1) : '--',
      unit: '%',
      meta: 'Compute / 3D load',
      tone: t && t.gpuUtilPct >= 85 ? 'success' : t ? 'info' : 'neutral',
    },
    {
      key: 'vram-used',
      label: 'VRAM Used',
      value: t ? t.vramUsedMb.toFixed(0) : '--',
      unit: 'MiB',
      meta:
        t && vramPct !== null
          ? `${(t.vramUsedMb / 1024).toFixed(1)} / ${(totalVramMb.value / 1024).toFixed(0)} GB (${vramPct}%)`
          : t
            ? `${(t.vramUsedMb / 1024).toFixed(2)} GB allocated`
            : 'Dedicated memory',
      tone: vramPct !== null && vramPct >= 95 ? 'warning' : t ? 'info' : 'neutral',
    },
    {
      key: 'fan-speed',
      label: 'Fan Speed',
      value: fanDisplay,
      unit: fanUnit,
      meta: fanMeta,
      tone: t?.fanRpm != null || t?.fanPct != null ? 'info' : 'neutral',
    },
    {
      key: 'throttle',
      label: 'Throttle Status',
      value: t ? (throttleActive.value ? `0x${throttleFlags.value.toString(16).toUpperCase()}` : 'NONE') : '--',
      unit: 'flags',
      meta: throttleActive.value ? 'Throttling detected' : 'No throttle flags',
      tone: !t ? 'neutral' : throttleActive.value ? 'warning' : 'success',
    },
  ]
})

const systemTelemetryCards = computed<HighlightMetric[]>(() => {
  const t = store.latestTelemetry
  if (!t) return []
  const items: HighlightMetric[] = []
  if (t.cpuTempC != null) {
    items.push({
      key: 'cpu-temp',
      label: 'CPU Temp',
      value: t.cpuTempC.toFixed(1),
      unit: '°C',
      meta: 'Package',
      tone: tempTone(t.cpuTempC, 95),
    })
  }
  if (t.cpuPowerW != null) {
    items.push({
      key: 'cpu-power',
      label: 'CPU Power',
      value: t.cpuPowerW.toFixed(1),
      unit: 'W',
      meta: 'Package draw',
      tone: 'info',
    })
  }
  if (t.cpuUtilPct != null) {
    items.push({
      key: 'cpu-util',
      label: 'CPU Utilization',
      value: t.cpuUtilPct.toFixed(1),
      unit: '%',
      meta: 'Host load',
      tone: 'info',
    })
  }
  if (t.ramUsedGb != null) {
    items.push({
      key: 'ram-used',
      label: 'System RAM Used',
      value: t.ramUsedGb.toFixed(1),
      unit: 'GB',
      meta: store.activeProfile?.ramGb ? `of ${store.activeProfile.ramGb} GB` : 'Host memory',
      tone: 'neutral',
    })
  }
  return items
})

const latestSampleTimeLabel = computed(() => {
  const ts = store.latestTelemetry?.timestampUtc
  if (!ts) return 'Awaiting telemetry'
  const d = new Date(ts)
  if (Number.isNaN(d.getTime())) return 'Live'
  return `Updated ${d.toLocaleTimeString([], { hour12: false })}`
})

const metricsColumns: TableColumn[] = [
  { key: 'name', label: 'Benchmark' },
  { key: 'status', label: 'Status', mono: true },
  { key: 'iteration', label: 'Iteration', mono: true },
  { key: 'primary', label: 'Primary Metric', mono: true },
  { key: 'secondary', label: 'Secondary / Efficiency', mono: true },
  { key: 'clocks', label: 'Clocks', mono: true },
  { key: 'tempPower', label: 'Temp / Power', mono: true },
]

const metricsRows = computed<TableRow[]>(() => {
  const ids = selectedIds.value.length
    ? selectedIds.value
    : store.orchestratorState.presetId
      ? [store.orchestratorState.presetId]
      : []

  return ids
    .map((id) => store.presets.find((p) => p.id === id))
    .filter((b): b is SuitePreset => Boolean(b))
    .map((b) => {
      const isActive = store.orchestratorState.presetId === b.id && store.isRunActive
      const latestRun = store.activeProfileRuns
        .filter((r) => !r.isWarmup && r.presetId === b.id && r.status === 'completed')
        .sort((a, z) => z.startedAtUtc.localeCompare(a.startedAtUtc))[0]

      const status = isActive
        ? formatRunPhase(store.orchestratorState.phase)
        : latestRun
          ? 'Done'
          : 'Queued'

      const primary =
        isActive && b.moduleType === 'llm' && store.orchestratorState.latestDecodeTps != null
          ? `${store.orchestratorState.latestDecodeTps.toFixed(1)} tok/s`
          : isActive && b.moduleType === 'gaming' && store.orchestratorState.latestFps != null
            ? `${store.orchestratorState.latestFps.toFixed(1)} FPS`
            : latestRun?.primaryMetricValue != null
              ? latestRun.moduleType === 'gaming' && latestRun.low1pctFps != null
                ? `${latestRun.primaryMetricValue.toFixed(1)} FPS · 1% low ${latestRun.low1pctFps.toFixed(1)}`
                : `${latestRun.primaryMetricValue.toFixed(1)} ${latestRun.primaryMetricLabel}`
              : '-'

      const secondary =
        isActive && b.moduleType === 'llm' && store.orchestratorState.latestTtftMs != null
          ? `TTFT ${store.orchestratorState.latestTtftMs.toFixed(1)} ms`
          : isActive && b.moduleType === 'gaming' && store.orchestratorState.latestFrameTimeMs != null
            ? `${store.orchestratorState.latestFrameTimeMs.toFixed(2)} ms`
            : latestRun?.efficiencyValue != null
              ? `${latestRun.efficiencyValue.toFixed(2)} ${latestRun.efficiencyLabel}`
              : '-'

      const benchTotalIterations =
        isActive && store.orchestratorState.totalIterations > 0
          ? store.orchestratorState.totalIterations
          : b.moduleType === 'comfyui' && !presetHasRandomSeeds(b.configJson)
            ? 1
            : totalIterations.value
      const iteration = isActive
        ? `${store.orchestratorState.iteration}/${benchTotalIterations}`
        : latestRun
          ? `${latestRun.iterationIndex}/${benchTotalIterations}`
          : `0/${benchTotalIterations}`

      return {
        id: b.id,
        name: b.presetName,
        status,
        iteration,
        primary,
        secondary,
        clocks:
          isActive && store.latestTelemetry
            ? `${store.latestTelemetry.coreClockMhz.toFixed(0)} / ${store.latestTelemetry.memClockMhz.toFixed(0)} MHz`
            : '-',
        tempPower:
          isActive && store.latestTelemetry
            ? `${store.latestTelemetry.gpuTempC.toFixed(1)}°C / ${store.latestTelemetry.powerW.toFixed(0)}W`
            : '-',
      }
    })
})

async function handleStart() {
  const firstId = selectedIds.value[0]
  if (!firstId) {
    toast.push({
      title: 'No benchmark selected',
      description: 'Select one or more benchmarks from the LLM or Image tables before starting.',
      variant: 'warning',
    })
    return
  }

  const desiredIterations = totalIterations.value
  if (store.settings.measuredIterations !== desiredIterations) {
    try {
      await store.saveSettings({
        ...store.settings,
        measuredIterations: desiredIterations,
      })
    } catch {
      // Proceed with existing settings if validation fails
    }
  }

  store.selectedPresetId = firstId
  try {
    await store.startRunQueue(store.activeProfileId, selectedIds.value, false)
    toast.push({
      title: 'Benchmark started',
      description:
        selectedIds.value.length > 1
          ? `Running ${firstId} (${selectedIds.value.length} queued, ${desiredIterations} iterations each).`
          : `Running ${firstId} (${desiredIterations} iterations).`,
      variant: 'info',
    })
  } catch (err) {
    toast.push({
      title: 'Could not start run',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  }
}

async function handleAbort() {
  await store.abortRun()
  toast.push({
    title: 'Run cancelled',
    description: 'Stopping active benchmark and flushing telemetry state.',
    variant: 'warning',
  })
}
</script>

<template>
  <!-- ACTIVE RUN MODE -->
  <section v-if="store.isRunActive" class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <div class="gbs-active-title-row">
          <AyuSpinner size="sm" />
          <h1 class="gbs-page-title">{{ activeBenchmark?.presetName ?? store.orchestratorState.presetId ?? 'Running Benchmark' }}</h1>
        </div>
        <p class="gbs-page-subtitle">
          {{ targetHardwareLine }}
        </p>
      </div>
      <div class="gbs-actions">
        <AyuBadge :tone="statusTone" variant="soft">
          {{ formatRunPhase(store.orchestratorState.phase) }}
        </AyuBadge>
        <AyuButton variant="destructive" @click="handleAbort">
          <AyuIcon name="close" size="sm" />
          Cancel Run
        </AyuButton>
      </div>
    </div>

    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">Progress</h2>
        <span class="gbs-muted-sm tabular-nums">
          Iteration {{ currentIterationDisplay }}/{{ activeTotalIterations }}
        </span>
      </div>

      <ol class="gbs-stepper">
        <li
          v-for="(phase, idx) in PHASES"
          :key="phase.id"
          class="gbs-step"
          :class="{
            'gbs-step--active': store.orchestratorState.phase === phase.id,
            'gbs-step--done': currentPhaseIdx > idx,
          }"
        >
          <span class="gbs-step__dot" aria-hidden="true" />
          <span class="gbs-step__label">{{ phase.label }}</span>
        </li>
      </ol>

      <div class="gbs-eta-grid" data-testid="eta-grid">
        <div class="gbs-highlight-tile gbs-highlight-tile--accent">
          <div class="gbs-kpi-label">
            <span>Est. Remaining · This Iteration</span>
            <AyuBadge tone="info" variant="soft" mono>ITER {{ currentIterationDisplay }}/{{ activeTotalIterations }}</AyuBadge>
          </div>
          <div class="gbs-kpi-value" data-testid="eta-current-iter">
            {{ estimatedDurations.currentIterRemainingLabel }}
          </div>
          <div class="gbs-kpi-meta">
            <span>Step {{ store.orchestratorState.currentStep }}/{{ store.orchestratorState.totalSteps }}</span>
            <span>Iter elapsed {{ formatDuration(estimatedDurations.iterElapsedMs) }}</span>
          </div>
        </div>

        <div class="gbs-highlight-tile gbs-highlight-tile--accent">
          <div class="gbs-kpi-label">
            <span>Est. Remaining · All Iterations</span>
            <AyuBadge tone="success" variant="soft" mono>ALL {{ activeTotalIterations }}</AyuBadge>
          </div>
          <div class="gbs-kpi-value" data-testid="eta-all-iters">
            {{ estimatedDurations.allItersRemainingLabel }}
          </div>
          <div class="gbs-kpi-meta">
            <span>Total est. {{ estimatedDurations.allItersTotalLabel }}</span>
            <span>Elapsed {{ estimatedDurations.runElapsedLabel }}</span>
          </div>
        </div>
      </div>

      <AyuProgress
        :value="store.orchestratorState.progressPct"
        :max="100"
        :tone="store.orchestratorState.phase === 'aborted' ? 'error' : 'primary'"
        :label="store.orchestratorState.message"
        show-value
      />
    </AyuCard>

    <AyuCard variant="elevated" padding="lg" data-testid="results-so-far-card">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">Benchmark Results So Far</h2>
        <AyuBadge :tone="store.orchestratorState.phase === 'measured_run' ? 'info' : statusTone" variant="soft">
          {{ store.orchestratorState.phase === 'measured_run' ? 'Live Measuring' : formatRunPhase(store.orchestratorState.phase) }}
        </AyuBadge>
      </div>
      <div class="gbs-grid-4">
        <div
          v-for="metric in benchmarkHighlightMetrics"
          :key="metric.key"
          class="gbs-highlight-tile"
          :data-testid="`bench-metric-${metric.key}`"
        >
          <div class="gbs-kpi-label">
            <span>{{ metric.label }}</span>
            <AyuBadge :tone="metric.tone" variant="soft" mono>{{ metric.unit }}</AyuBadge>
          </div>
          <div class="gbs-kpi-value">{{ metric.value }}</div>
          <div class="gbs-kpi-meta">
            <span>{{ metric.meta }}</span>
          </div>
        </div>
      </div>
    </AyuCard>

    <AyuCard variant="elevated" padding="lg" data-testid="gpu-telemetry-card">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">Live GPU Telemetry</h2>
        <div class="gbs-actions">
          <AyuBadge v-if="store.latestTelemetry" tone="neutral" variant="soft" mono>
            {{ store.latestTelemetry.provider }}
          </AyuBadge>
          <AyuBadge :tone="store.latestTelemetry ? 'success' : 'neutral'" variant="soft" mono>
            {{ latestSampleTimeLabel }}
          </AyuBadge>
        </div>
      </div>
      <div class="gbs-gpu-grid">
        <div
          v-for="card in gpuTelemetryCards"
          :key="card.key"
          class="gbs-highlight-tile"
          :data-testid="`gpu-metric-${card.key}`"
        >
          <div class="gbs-kpi-label">
            <span>{{ card.label }}</span>
            <AyuBadge :tone="card.tone" variant="soft" mono>{{ card.unit }}</AyuBadge>
          </div>
          <div class="gbs-kpi-value gbs-kpi-value--compact">{{ card.value }}</div>
          <div class="gbs-kpi-meta">
            <span>{{ card.meta }}</span>
          </div>
        </div>
      </div>

      <template v-if="systemTelemetryCards.length">
        <div class="gbs-subhead">
          <span class="gbs-eyebrow">System Sensors</span>
        </div>
        <div class="gbs-grid-4" data-testid="system-telemetry-grid">
          <div
            v-for="card in systemTelemetryCards"
            :key="card.key"
            class="gbs-highlight-tile"
            :data-testid="`sys-metric-${card.key}`"
          >
            <div class="gbs-kpi-label">
              <span>{{ card.label }}</span>
              <AyuBadge :tone="card.tone" variant="soft" mono>{{ card.unit }}</AyuBadge>
            </div>
            <div class="gbs-kpi-value gbs-kpi-value--compact">{{ card.value }}</div>
            <div class="gbs-kpi-meta">
              <span>{{ card.meta }}</span>
            </div>
          </div>
        </div>
      </template>
    </AyuCard>

    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">Run Metrics</h2>
        <span class="gbs-muted-sm tabular-nums">
          {{ store.latestTelemetry?.gpuTempC.toFixed(1) ?? '--' }}°C core · {{ store.latestTelemetry?.hotspotTempC.toFixed(0) ?? '--' }}°C hotspot · {{ store.latestTelemetry?.coreClockMhz.toFixed(0) ?? '--' }} MHz core · {{ store.latestTelemetry?.memClockMhz.toFixed(0) ?? '--' }} MHz mem · {{ store.latestTelemetry?.powerW.toFixed(0) ?? '--' }}W
        </span>
      </div>
      <AyuTable :columns="metricsColumns" :rows="metricsRows" compact striped />
    </AyuCard>

    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">Live Output</h2>
        <AyuBadge tone="info" variant="soft" mono>
          Step {{ store.orchestratorState.currentStep }}/{{ store.orchestratorState.totalSteps }}
        </AyuBadge>
      </div>
      <div class="gbs-stream-box">
        <AyuCode block size="sm">{{ store.tokenOutputBuffer || 'Starting workload stream…' }}</AyuCode>
      </div>
    </AyuCard>

    <AyuCard variant="elevated" padding="lg">
      <TelemetryChart :samples="store.telemetryHistory.slice(-60)" title="Rolling 60s Telemetry Trace" />
    </AyuCard>
  </section>

  <!-- SETUP MODE -->
  <section v-else class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <h1 class="gbs-page-title">Run Benchmarks</h1>
        <p class="gbs-page-subtitle">
          Select the benchmarks to run on this machine and set the iteration count.
        </p>
      </div>
      <AyuBadge tone="neutral" variant="soft">Idle</AyuBadge>
    </div>

    <AyuCard variant="elevated" padding="md">
      <div class="gbs-launch-bar">
        <div class="gbs-target-strip">
          <span class="gbs-eyebrow">Local Machine</span>
          <span class="gbs-target-line">{{ targetHardwareLine }}</span>
        </div>

        <AyuButton
          variant="primary"
          :disabled="selectedIds.length === 0"
          @click="handleStart"
        >
          <AyuIcon name="terminal" size="sm" />
          Start Run
        </AyuButton>
      </div>
    </AyuCard>

    <!-- LLM Benchmarks Table -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <div>
          <h2 class="gbs-section-title">LLM Benchmarks</h2>
          <p class="gbs-muted-sm">Measures prompt processing, time to first token, and token generation rate.</p>
        </div>
        <AyuButton size="sm" variant="ghost" @click="store.setActiveView('suite')">
          Configure
        </AyuButton>
      </div>
      <AyuTable
        v-model:selected-ids="selectedLlmIds"
        :columns="llmColumns"
        :rows="llmRows"
        selectable
        striped
      />
    </AyuCard>

    <!-- Image Generation Benchmarks Table -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <div>
          <h2 class="gbs-section-title">Image Generation Benchmarks (ComfyUI)</h2>
          <p class="gbs-muted-sm">Measures image generation time, iterations per second, and peak VRAM usage. Uses the configured iteration count when a seed is randomized; otherwise runs 1 iteration because ComfyUI caches outputs internally.</p>
        </div>
        <AyuButton size="sm" variant="ghost" @click="store.setActiveView('suite')">
          Configure
        </AyuButton>
      </div>
      <AyuTable
        v-model:selected-ids="selectedImgIds"
        :columns="imgColumns"
        :rows="imgRows"
        selectable
        striped
      />
    </AyuCard>

    <!-- Native Raster Benchmarks Table -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <div>
          <h2 class="gbs-section-title">Native Raster Benchmarks (Rust / Vulkan / DX12 / OpenGL)</h2>
          <p class="gbs-muted-sm">
            Opens a dedicated native GPU window (outside the browser) to measure raw FPS, 1%/0.1% lows, frame times, and spatial upscaling (FSR1, CAS, Bicubic, Bilinear).
          </p>
        </div>
        <AyuButton size="sm" variant="ghost" @click="store.setActiveView('suite')">
          Configure
        </AyuButton>
      </div>
      <AyuTable
        v-model:selected-ids="selectedGamingIds"
        :columns="gamingColumns"
        :rows="gamingRows"
        selectable
        striped
      />
    </AyuCard>
  </section>
</template>

<style scoped>
.gbs-active-title-row {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.gbs-launch-bar {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-4);
}

.gbs-target-strip {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  flex: 1 1 auto;
}

.gbs-target-line {
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-strong);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.gbs-muted-sm {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
  margin: 0;
}

.gbs-stepper {
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--space-2);
}

@media (max-width: 780px) {
  .gbs-stepper {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

.gbs-step {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-control);
  border: var(--border-width-thin) solid var(--border-default);
  background-color: var(--bg-panel);
  color: var(--text-muted);
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
}

.gbs-step__dot {
  width: 8px;
  height: 8px;
  border-radius: var(--radius-full);
  background-color: var(--border-hover);
  flex-shrink: 0;
}

.gbs-step--done {
  border-color: var(--status-success);
  color: var(--text-primary);
}

.gbs-step--done .gbs-step__dot {
  background-color: var(--status-success);
}

.gbs-step--active {
  border-color: var(--accent-primary);
  background-color: var(--accent-primary-soft);
  color: var(--accent-text);
  font-weight: var(--font-weight-semibold);
}

.gbs-step--active .gbs-step__dot {
  background-color: var(--accent-primary);
}

.gbs-step__label {
  white-space: nowrap;
}

.gbs-stream-box {
  max-height: 360px;
  overflow-y: auto;
  overflow-x: hidden;
}

.gbs-stream-box :deep(pre) {
  white-space: pre-wrap;
  word-break: break-word;
}

.gbs-eta-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-3);
}

@media (max-width: 720px) {
  .gbs-eta-grid {
    grid-template-columns: 1fr;
  }
}

.gbs-gpu-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(185px, 1fr));
  gap: var(--space-3);
}

.gbs-highlight-tile {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  padding: var(--space-3);
  border-radius: var(--radius-panel);
  border: var(--border-width-thin) solid var(--border-default);
  background-color: var(--bg-panel);
  min-width: 0;
}

.gbs-highlight-tile--accent {
  border-color: var(--accent-primary);
  background-color: var(--accent-primary-soft);
}

.gbs-kpi-value--compact {
  font-size: var(--text-title-lg, var(--text-headline-sm));
}

.gbs-subhead {
  padding-top: var(--space-2);
  border-top: var(--border-width-thin) solid var(--border-default);
}
</style>
