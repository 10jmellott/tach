<script setup lang="ts">
import { computed, ref } from 'vue'
import { AyuBadge, AyuButton } from '@10jmellott/ayu-radix'
import type { PresetComparisonRow } from '@/types/bench'

const props = defineProps<{
  rows: PresetComparisonRow[]
  baselineLabel: string
  challengerLabel: string
  title?: string
}>()

const showDataTable = ref(false)

const normalizedRows = computed(() =>
  props.rows.map((row) => {
    const maxVal = Math.max(row.baselineMedian, row.challengerMedian, 0.001)
    return {
      ...row,
      aPct: Math.max(4, Math.round((row.baselineMedian / maxVal) * 100)),
      bPct: Math.max(4, Math.round((row.challengerMedian / maxVal) * 100)),
    }
  })
)
</script>

<template>
  <figure class="gbs-bar-chart">
    <figcaption class="gbs-section-title">{{ title ?? 'Card A vs Card B Throughput Comparison' }}</figcaption>
    <div class="gbs-row-between">
      <div class="gbs-actions">
        <span class="gbs-bar-legend gbs-bar-legend--a">{{ baselineLabel }}</span>
        <span class="gbs-bar-legend gbs-bar-legend--b">{{ challengerLabel }}</span>
        <AyuButton size="sm" variant="ghost" @click="showDataTable = !showDataTable">
          {{ showDataTable ? 'Hide table' : 'Accessible table' }}
        </AyuButton>
      </div>
    </div>

    <div class="gbs-bar-list">
      <div v-for="row in normalizedRows" :key="row.presetId" class="gbs-bar-row">
        <div class="gbs-bar-row__meta">
          <span class="gbs-bar-row__name">{{ row.presetId }}</span>
          <span class="gbs-bar-row__sub">{{ row.metricLabel }} · {{ row.higherIsBetter ? 'Higher is better' : 'Lower is better' }}</span>
        </div>

        <div class="gbs-bar-row__tracks">
          <div class="gbs-track">
            <span class="gbs-fill gbs-fill--a" :style="{ width: `${row.aPct}%` }" />
            <span class="gbs-track__val tabular-nums">{{ row.baselineMedian.toFixed(1) }} {{ row.unit }}</span>
          </div>
          <div class="gbs-track">
            <span class="gbs-fill gbs-fill--b" :style="{ width: `${row.bPct}%` }" />
            <span class="gbs-track__val tabular-nums">{{ row.challengerMedian.toFixed(1) }} {{ row.unit }}</span>
          </div>
        </div>

        <div class="gbs-bar-row__speedup">
          <AyuBadge :tone="row.speedup >= 1.25 ? 'success' : 'info'" variant="soft" mono>
            {{ row.speedup.toFixed(2) }}x
          </AyuBadge>
        </div>
      </div>
    </div>

    <div v-if="showDataTable" tabindex="0" role="region" aria-label="Comparison chart values" class="gbs-table-region">
      <table class="gbs-native-table">
        <caption class="visually-hidden">Paired benchmark comparison data</caption>
        <thead>
          <tr>
            <th scope="col">Preset</th>
            <th scope="col" class="gbs-num">{{ baselineLabel }}</th>
            <th scope="col" class="gbs-num">{{ challengerLabel }}</th>
            <th scope="col" class="gbs-num">Speedup</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in rows" :key="row.presetId">
            <th scope="row">{{ row.presetId }}</th>
            <td class="gbs-num">{{ row.baselineMedian.toFixed(2) }} {{ row.unit }}</td>
            <td class="gbs-num">{{ row.challengerMedian.toFixed(2) }} {{ row.unit }}</td>
            <td class="gbs-num">{{ row.speedup.toFixed(2) }}x</td>
          </tr>
        </tbody>
      </table>
    </div>
  </figure>
</template>

<style scoped>
.gbs-bar-chart {
  margin: 0;
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.gbs-bar-legend {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-label-sm);
  color: var(--text-primary);
}

.gbs-bar-legend::before {
  content: '';
  width: 10px;
  height: 10px;
  border-radius: var(--radius-1);
}

.gbs-bar-legend--a::before { background-color: var(--accent-secondary); }
.gbs-bar-legend--b::before { background-color: var(--accent-primary); }

.gbs-bar-list {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.gbs-bar-row {
  display: grid;
  grid-template-columns: minmax(170px, 220px) 1fr auto;
  align-items: center;
  gap: var(--space-3);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-panel);
  background-color: var(--bg-panel);
  border: var(--border-width-thin) solid var(--border-default);
}

.gbs-bar-row__meta {
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
  min-width: 0;
}

.gbs-bar-row__name {
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-strong);
  overflow: hidden;
  text-overflow: ellipsis;
}

.gbs-bar-row__sub {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}

.gbs-bar-row__tracks {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  min-width: 0;
}

.gbs-track {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.gbs-fill {
  height: 10px;
  border-radius: var(--radius-1);
  transition: width var(--duration-surface-enter) var(--ease-out-expo);
}

.gbs-fill--a { background-color: var(--accent-secondary); }
.gbs-fill--b { background-color: var(--accent-primary); }

.gbs-track__val {
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-primary);
  white-space: nowrap;
}

@media (max-width: 720px) {
  .gbs-bar-row {
    grid-template-columns: 1fr;
  }
}
</style>
