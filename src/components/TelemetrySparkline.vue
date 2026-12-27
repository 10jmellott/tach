<script setup lang="ts">
import { computed } from 'vue'

const props = withDefaults(
  defineProps<{
    values: number[]
    label: string
    tone?: 'primary' | 'secondary' | 'success' | 'warning' | 'error'
    height?: number
  }>(),
  {
    tone: 'primary',
    height: 36,
  }
)

const width = 200

const pathData = computed(() => {
  const vals = props.values
  if (vals.length < 2) return ''
  const min = Math.min(...vals)
  const max = Math.max(...vals)
  const span = max - min || 1
  const pad = 4
  const h = props.height - pad * 2
  return vals
    .map((v, idx) => {
      const x = (idx / (vals.length - 1)) * width
      const y = pad + h - ((v - min) / span) * h
      return `${idx === 0 ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`
    })
    .join(' ')
})

const areaData = computed(() => {
  if (!pathData.value) return ''
  return `${pathData.value} L${width},${props.height} L0,${props.height} Z`
})
</script>

<template>
  <svg
    class="gbs-sparkline"
    :class="`gbs-sparkline--${tone}`"
    :viewBox="`0 0 ${width} ${height}`"
    preserveAspectRatio="none"
    role="img"
    :aria-label="label"
  >
    <title>{{ label }}</title>
    <path v-if="areaData" :d="areaData" class="gbs-sparkline__area" />
    <path v-if="pathData" :d="pathData" class="gbs-sparkline__line" />
  </svg>
</template>

<style scoped>
.gbs-sparkline {
  width: 100%;
  height: 36px;
  display: block;
}

.gbs-sparkline--primary { --spark-color: var(--accent-primary); }
.gbs-sparkline--secondary { --spark-color: var(--accent-secondary); }
.gbs-sparkline--success { --spark-color: var(--status-success); }
.gbs-sparkline--warning { --spark-color: var(--status-warning); }
.gbs-sparkline--error { --spark-color: var(--status-error); }

.gbs-sparkline__line {
  fill: none;
  stroke: var(--spark-color);
  stroke-width: 1.5;
  vector-effect: non-scaling-stroke;
  stroke-linejoin: round;
  stroke-linecap: round;
}

.gbs-sparkline__area {
  fill: var(--spark-color);
  fill-opacity: 0.09;
  stroke: none;
}
</style>
