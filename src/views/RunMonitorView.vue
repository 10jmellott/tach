<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCard,
  AyuCode,
  AyuIcon,
  AyuProgress,
  AyuSelect,
  AyuSwitch,
  useToast,
} from '@10jmellott/ayu-radix'
import { useBenchStore } from '@/composables/useBenchStore'
import TelemetryChart from '@/components/TelemetryChart.vue'
import type { RunPhase } from '@/types/bench'

const store = useBenchStore()
const toast = useToast()
const dryRun = ref(true)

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

const profileOptions = computed(() =>
  store.profiles.map((p) => ({ value: p.id, label: p.label }))
)

const presetOptions = computed(() =>
  store.presets.map((p) => ({
    value: p.id,
    label: `[${p.moduleType === 'comfyui' ? 'IMG' : p.moduleType.toUpperCase()}] ${p.id} — ${p.presetName}`,
  }))
)

const targetHardwareLine = computed(() => {
  const p = store.activeProfile
  if (!p) return 'No hardware profile selected'
  return [
    p.gpuName,
    `${Math.round(p.vramMb / 1024)} GB ${p.gpuMemoryType ?? ''}`.trim(),
    p.gpuArchitecture,
    p.driverVersion,
    p.cpuName,
    `${p.ramGb} GB ${p.ramType ?? 'RAM'}`,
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

async function handleStart() {
  try {
    await store.startRun(store.activeProfileId, store.selectedPresetId, dryRun.value)
    toast.push({
      title: dryRun.value ? 'Dry-run started' : 'Live benchmark started',
      description: `${store.selectedPresetId} queued on ${store.activeProfile?.label ?? store.activeProfileId}.`,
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
    title: 'Abort signal sent',
    description: 'Stopping active workload and flushing telemetry state.',
    variant: 'warning',
  })
}
</script>

<template>
  <section class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <h1 class="gbs-page-title">Benchmark Runner</h1>
        <p class="gbs-page-subtitle">
          Deterministic pipeline with idle baseline, warmup, thermal cooldown gating, and 500ms telemetry.
        </p>
      </div>
      <AyuBadge :tone="statusTone" variant="soft" mono>
        {{ store.orchestratorState.phase.toUpperCase() }}
      </AyuBadge>
    </div>

    <!-- Launch Controls -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-stack">
        <div class="gbs-target-strip">
          <span class="gbs-eyebrow">Target</span>
          <span class="gbs-target-line">{{ targetHardwareLine }}</span>
        </div>
        <div class="gbs-monitor-controls">
          <div class="gbs-control-field">
            <AyuSelect
              v-model="store.activeProfileId"
              label="Hardware Profile"
              :options="profileOptions"
              mode="native"
              :disabled="store.isRunActive"
            />
          </div>
          <div class="gbs-control-field gbs-control-field--wide">
            <AyuSelect
              v-model="store.selectedPresetId"
              label="Benchmark Preset"
              :options="presetOptions"
              mode="native"
              :disabled="store.isRunActive"
            />
          </div>
          <div class="gbs-control-toggle">
            <AyuSwitch
              v-model="dryRun"
              label="Simulated Dry-Run"
              description="Accelerated loop without live local server"
              :disabled="store.isRunActive"
            />
          </div>
          <div class="gbs-actions">
            <AyuButton
              variant="primary"
              :disabled="store.isRunActive"
              @click="handleStart"
            >
              <AyuIcon name="terminal" size="sm" />
              Start Run
            </AyuButton>
            <AyuButton
              variant="destructive"
              :disabled="!store.isRunActive"
              @click="handleAbort"
            >
              <AyuIcon name="close" size="sm" />
              Abort
            </AyuButton>
          </div>
        </div>
      </div>
    </AyuCard>

    <!-- State Machine Stepper -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">State Machine Pipeline</h2>
        <span class="gbs-muted-sm tabular-nums">
          Iteration {{ store.orchestratorState.iteration }}/{{ store.orchestratorState.totalIterations }}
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

    <!-- Live Run Metrics -->
    <div class="gbs-grid-4">
      <AyuCard variant="panel" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label"><span>TTFT Latency</span></div>
          <div class="gbs-kpi-value">
            {{ store.orchestratorState.latestTtftMs != null ? `${store.orchestratorState.latestTtftMs.toFixed(1)} ms` : '—' }}
          </div>
        </div>
      </AyuCard>
      <AyuCard variant="panel" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label"><span>Decode Throughput</span></div>
          <div class="gbs-kpi-value">
            {{ store.orchestratorState.latestDecodeTps != null ? `${store.orchestratorState.latestDecodeTps.toFixed(1)} tok/s` : '—' }}
          </div>
        </div>
      </AyuCard>
      <AyuCard variant="panel" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label"><span>Core / Hotspot Temp</span></div>
          <div class="gbs-kpi-value">
            {{ store.latestTelemetry?.gpuTempC.toFixed(1) ?? '--' }}° / {{ store.latestTelemetry?.hotspotTempC.toFixed(0) ?? '--' }}°
          </div>
        </div>
      </AyuCard>
      <AyuCard variant="panel" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label"><span>Board Power (TBP)</span></div>
          <div class="gbs-kpi-value">
            {{ store.latestTelemetry?.powerW.toFixed(0) ?? '--' }} W
          </div>
        </div>
      </AyuCard>
    </div>

    <div class="gbs-grid-2">
      <AyuCard variant="elevated" padding="lg">
        <TelemetryChart :samples="store.telemetryHistory.slice(-60)" title="Rolling 60s Telemetry Trace" />
      </AyuCard>

      <AyuCard variant="elevated" padding="lg">
        <div class="gbs-card-head">
          <h2 class="gbs-section-title">Live Output / Step Stream</h2>
          <AyuBadge tone="info" variant="soft" mono>
            Step {{ store.orchestratorState.currentStep }}/{{ store.orchestratorState.totalSteps }}
          </AyuBadge>
        </div>
        <div class="gbs-stream-box">
          <AyuCode block size="sm">{{ store.tokenOutputBuffer || 'Waiting for workload stream… Click "Start Run" to execute the state machine.' }}</AyuCode>
        </div>
      </AyuCard>
    </div>
  </section>
</template>

<style scoped>
.gbs-target-strip {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-control);
  background-color: var(--bg-panel);
  border: var(--border-width-thin) solid var(--border-default);
}

.gbs-target-line {
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-strong);
}

.gbs-monitor-controls {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: var(--space-4);
}

.gbs-control-field {
  min-width: 210px;
}

.gbs-control-field--wide {
  min-width: 290px;
  flex: 1 1 290px;
}

.gbs-control-toggle {
  min-width: 230px;
}

.gbs-muted-sm {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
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
  max-height: 290px;
  overflow-y: auto;
  overflow-x: hidden;
}

.gbs-stream-box :deep(pre) {
  white-space: pre-wrap;
  word-break: break-word;
}
</style>
