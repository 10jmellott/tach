<script setup lang="ts">
import { computed, ref, watch } from 'vue'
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
  { id: 'idle', label: 'IDLE' },
  { id: 'preflight', label: 'PREFLIGHT' },
  { id: 'idle_baseline', label: 'BASELINE' },
  { id: 'warmup_run', label: 'WARMUP' },
  { id: 'cooldown_gate', label: 'COOLDOWN' },
  { id: 'measured_run', label: 'MEASURE' },
  { id: 'finalize', label: 'FINALIZE' },
  { id: 'complete', label: 'COMPLETE' },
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
        ? store.orchestratorState.phase.toUpperCase()
        : latestRun
          ? 'DONE'
          : 'QUEUED'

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
        b.moduleType === 'comfyui' && !presetHasRandomSeeds(b.configJson) ? 1 : totalIterations.value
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
        <AyuBadge :tone="statusTone" variant="soft" mono>
          {{ store.orchestratorState.phase.toUpperCase() }}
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
          Iteration {{ store.orchestratorState.iteration }}/{{
            activeBenchmark?.moduleType === 'comfyui' && !presetHasRandomSeeds(activeBenchmark.configJson)
              ? 1
              : totalIterations
          }}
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

      <AyuProgress
        :value="store.orchestratorState.progressPct"
        :max="100"
        :tone="store.orchestratorState.phase === 'aborted' ? 'error' : 'primary'"
        :label="store.orchestratorState.message"
        show-value
      />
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
      <AyuBadge tone="neutral" variant="soft" mono>IDLE</AyuBadge>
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
</style>
