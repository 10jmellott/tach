<script setup lang="ts">
import { computed, ref } from 'vue'
import { AyuButton, AyuToggleGroup } from '@10jmellott/ayu-radix'
import type { TelemetrySample } from '@/types/bench'

const props = withDefaults(
  defineProps<{
    samples: TelemetrySample[]
    title?: string
    height?: number
    startLabel?: string
    endLabel?: string
  }>(),
  {
    title: 'Synchronized Telemetry Time-Series',
    height: 240,
    startLabel: '-60s',
    endLabel: 'Now',
  }
)

const activeSeries = ref<string[]>(['temp', 'hotspot', 'power', 'clock'])
const showTable = ref(false)
const hoverIndex = ref<number | null>(null)

const seriesOptions = [
  { value: 'temp', label: 'Core °C' },
  { value: 'hotspot', label: 'Hotspot °C' },
  { value: 'power', label: 'Power W' },
  { value: 'clock', label: 'Clock MHz' },
]

const W = 760
const PAD_L = 44
const PAD_R = 16
const PAD_T = 16
const PAD_B = 28

const chartW = computed(() => W - PAD_L - PAD_R)
const chartH = computed(() => props.height - PAD_T - PAD_B)

function buildPath(values: number[], min: number, max: number): string {
  if (values.length < 2) return ''
  const span = max - min || 1
  return values
    .map((v, idx) => {
      const x = PAD_L + (idx / (values.length - 1)) * chartW.value
      const y = PAD_T + chartH.value - ((v - min) / span) * chartH.value
      return `${idx === 0 ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`
    })
    .join(' ')
}

const tempPath = computed(() => buildPath(props.samples.map((s) => s.gpuTempC), 25, 115))
const hotspotPath = computed(() => buildPath(props.samples.map((s) => s.hotspotTempC), 25, 115))
const powerPath = computed(() => buildPath(props.samples.map((s) => s.powerW), 0, 380))
const clockPath = computed(() => buildPath(props.samples.map((s) => s.coreClockMhz), 0, 3000))

const hoveredSample = computed(() => {
  if (hoverIndex.value === null) return null
  return props.samples[hoverIndex.value] ?? null
})

function onToggleSeries(val: string | string[]) {
  activeSeries.value = Array.isArray(val) ? val : [val]
}

function onPointerMove(e: MouseEvent) {
  if (props.samples.length < 2) return
  const rect = (e.currentTarget as SVGSVGElement).getBoundingClientRect()
  const relX = ((e.clientX - rect.left) / rect.width) * W
  const clamped = Math.max(0, Math.min(1, (relX - PAD_L) / chartW.value))
  hoverIndex.value = Math.round(clamped * (props.samples.length - 1))
}

const hoverX = computed(() => {
  if (hoverIndex.value === null || props.samples.length < 2) return null
  return PAD_L + (hoverIndex.value / (props.samples.length - 1)) * chartW.value
})
</script>

<template>
  <figure class="gbs-chart">
    <figcaption class="gbs-section-title">{{ title }}</figcaption>
    <div class="gbs-row-between">
      <div class="gbs-actions">
        <AyuToggleGroup
          :model-value="activeSeries"
          :options="seriesOptions"
          type="multiple"
          size="sm"
          variant="soft"
          aria-label="Toggle telemetry chart traces"
          @update:model-value="onToggleSeries"
        />
        <AyuButton size="sm" variant="ghost" @click="showTable = !showTable">
          {{ showTable ? 'Hide table' : 'Data table' }}
        </AyuButton>
      </div>
    </div>

    <div class="gbs-chart__canvas">
      <svg
        :viewBox="`0 0 ${W} ${height}`"
        role="img"
        :aria-label="`${title} showing ${samples.length} samples`"
        class="gbs-chart__svg"
        @mousemove="onPointerMove"
        @mouseleave="hoverIndex = null"
      >
        <title>{{ title }}</title>
        <g class="gbs-chart__grid">
          <line v-for="i in 4" :key="i" :x1="PAD_L" :x2="W - PAD_R" :y1="PAD_T + ((i - 1) / 3) * chartH" :y2="PAD_T + ((i - 1) / 3) * chartH" />
        </g>

        <path v-if="activeSeries.includes('temp') && tempPath" :d="tempPath" class="gbs-trace gbs-trace--temp" />
        <path v-if="activeSeries.includes('hotspot') && hotspotPath" :d="hotspotPath" class="gbs-trace gbs-trace--hotspot" />
        <path v-if="activeSeries.includes('power') && powerPath" :d="powerPath" class="gbs-trace gbs-trace--power" />
        <path v-if="activeSeries.includes('clock') && clockPath" :d="clockPath" class="gbs-trace gbs-trace--clock" />

        <line v-if="hoverX !== null" :x1="hoverX" :x2="hoverX" :y1="PAD_T" :y2="PAD_T + chartH" class="gbs-chart__cursor" />

        <text :x="PAD_L - 6" :y="PAD_T + 4" class="gbs-chart__axis" text-anchor="end">100%</text>
        <text :x="PAD_L - 6" :y="PAD_T + chartH" class="gbs-chart__axis" text-anchor="end">0%</text>
        <text :x="PAD_L" :y="height - 6" class="gbs-chart__axis">{{ startLabel }}</text>
        <text :x="W - PAD_R" :y="height - 6" class="gbs-chart__axis" text-anchor="end">{{ endLabel }}</text>
      </svg>

      <div class="gbs-chart__legend tabular-nums">
        <span class="gbs-leg gbs-leg--temp">Core: {{ (hoveredSample ?? samples.at(-1))?.gpuTempC.toFixed(1) ?? '--' }}°C</span>
        <span class="gbs-leg gbs-leg--hotspot">Hotspot: {{ (hoveredSample ?? samples.at(-1))?.hotspotTempC.toFixed(1) ?? '--' }}°C</span>
        <span class="gbs-leg gbs-leg--power">Power: {{ (hoveredSample ?? samples.at(-1))?.powerW.toFixed(1) ?? '--' }}W</span>
        <span class="gbs-leg gbs-leg--clock">Clock: {{ (hoveredSample ?? samples.at(-1))?.coreClockMhz.toFixed(0) ?? '--' }} MHz</span>
      </div>
    </div>

    <div v-if="showTable" tabindex="0" role="region" aria-label="Telemetry samples table" class="gbs-table-region">
      <table class="gbs-native-table">
        <caption class="visually-hidden">Recent telemetry samples</caption>
        <thead>
          <tr>
            <th scope="col">Sample</th>
            <th scope="col" class="gbs-num">Core °C</th>
            <th scope="col" class="gbs-num">Hotspot °C</th>
            <th scope="col" class="gbs-num">Power W</th>
            <th scope="col" class="gbs-num">Clock MHz</th>
            <th scope="col" class="gbs-num">VRAM MiB</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="s in samples.slice(-10).reverse()" :key="s.id">
            <th scope="row">#{{ s.id }}</th>
            <td class="gbs-num">{{ s.gpuTempC.toFixed(1) }}</td>
            <td class="gbs-num">{{ s.hotspotTempC.toFixed(1) }}</td>
            <td class="gbs-num">{{ s.powerW.toFixed(1) }}</td>
            <td class="gbs-num">{{ s.coreClockMhz.toFixed(0) }}</td>
            <td class="gbs-num">{{ s.vramUsedMb.toFixed(0) }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </figure>
</template>

<style scoped>
.gbs-chart {
  margin: 0;
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.gbs-chart__canvas {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  padding: var(--space-3);
  border-radius: var(--radius-panel);
  background-color: var(--bg-panel);
  border: var(--border-width-thin) solid var(--border-default);
}

.gbs-chart__svg {
  width: 100%;
  height: auto;
  display: block;
}

.gbs-chart__grid line {
  stroke: var(--border-default);
  stroke-dasharray: 4 4;
  stroke-width: 1;
}

.gbs-chart__cursor {
  stroke: var(--text-muted);
  stroke-width: 1;
  stroke-dasharray: 3 3;
}

.gbs-chart__axis {
  fill: var(--text-muted);
  font-family: var(--font-code);
  font-size: 11px;
}

.gbs-trace {
  fill: none;
  stroke-width: 2;
  stroke-linejoin: round;
  stroke-linecap: round;
}

.gbs-trace--temp { stroke: var(--accent-secondary); }
.gbs-trace--hotspot { stroke: var(--status-error); }
.gbs-trace--power { stroke: var(--accent-primary); }
.gbs-trace--clock { stroke: var(--status-success); }

.gbs-chart__legend {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-4);
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-primary);
}

.gbs-leg::before {
  content: '';
  display: inline-block;
  width: 10px;
  height: 3px;
  border-radius: var(--radius-full);
  margin-inline-end: var(--space-1);
  vertical-align: middle;
}

.gbs-leg--temp::before { background-color: var(--accent-secondary); }
.gbs-leg--hotspot::before { background-color: var(--status-error); }
.gbs-leg--power::before { background-color: var(--accent-primary); }
.gbs-leg--clock::before { background-color: var(--status-success); }
</style>
