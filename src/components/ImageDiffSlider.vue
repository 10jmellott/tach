<script setup lang="ts">
import { computed, ref, useId } from 'vue'
import { AyuBadge, AyuToggleGroup } from '@10jmellott/ayu-radix'

const props = withDefaults(
  defineProps<{
    baselineLabel: string
    challengerLabel: string
    presetLabel?: string
    ssimScore?: number
    baselineImageUrl?: string | null
    challengerImageUrl?: string | null
  }>(),
  {
    presetLabel: 'IMG-Krea2-Turbo-Photo · Seed 309142 · 1024x1024',
    ssimScore: 0.946,
    baselineImageUrl: null,
    challengerImageUrl: null,
  }
)

const split = ref(50)
const zoom = ref('100')
const uid = useId()

const zoomOptions = [
  { value: '100', label: '100%' },
  { value: '150', label: '150%' },
  { value: '200', label: '200%' },
]

const splitStyle = computed(() => ({
  '--split': `${split.value}%`,
  '--zoom': Number(zoom.value) / 100,
}))

const sliderStyle = computed(() => ({
  '--control-value': String(split.value),
}))

function onRangeInput(event: Event) {
  const target = event.target as HTMLInputElement
  split.value = Number(target.value)
}

function onZoomChange(val: string | string[]) {
  const next = Array.isArray(val) ? val[0] : val
  if (next) zoom.value = next
}
</script>

<template>
  <div class="gbs-diff">
    <div class="gbs-row-between">
      <div class="gbs-stack-sm">
        <div class="gbs-section-title">ComfyUI Visual Output Diff Viewer</div>
        <span class="gbs-diff__caption">{{ presetLabel }}</span>
      </div>
      <div class="gbs-actions">
        <AyuBadge tone="success" variant="soft" mono>SSIM {{ ssimScore.toFixed(3) }}</AyuBadge>
        <AyuToggleGroup
          :model-value="zoom"
          :options="zoomOptions"
          size="sm"
          variant="soft"
          aria-label="Visual diff zoom level"
          @update:model-value="onZoomChange"
        />
      </div>
    </div>

    <div class="gbs-diff__stage" :style="splitStyle">
      <div class="gbs-diff__viewport">
        <!-- Challenger (Card B - right/background layer) -->
        <div class="gbs-diff__layer gbs-diff__layer--b">
          <img
            v-if="challengerImageUrl"
            :src="challengerImageUrl"
            :alt="`${challengerLabel} ComfyUI render`"
            class="gbs-diff__img"
          />
          <div v-else class="gbs-diff__sample gbs-diff__sample--b" role="img" :aria-label="`${challengerLabel} sample FP8 render preview`">
            <div class="gbs-sample-orb gbs-sample-orb--b" />
            <div class="gbs-sample-grid" />
          </div>
        </div>

        <!-- Baseline (Card A - clipped left/foreground layer) -->
        <div class="gbs-diff__layer gbs-diff__layer--a">
          <img
            v-if="baselineImageUrl"
            :src="baselineImageUrl"
            :alt="`${baselineLabel} ComfyUI render`"
            class="gbs-diff__img"
          />
          <div v-else class="gbs-diff__sample gbs-diff__sample--a" role="img" :aria-label="`${baselineLabel} sample BF16 fallback render preview`">
            <div class="gbs-sample-orb gbs-sample-orb--a" />
            <div class="gbs-sample-grid" />
          </div>
        </div>

        <div class="gbs-diff__divider" aria-hidden="true" />
      </div>
    </div>

    <div class="gbs-diff__meta-bar">
      <div class="gbs-sample-tag gbs-sample-tag--static">
        <strong>Left · {{ baselineLabel }}</strong>
        <span>ROCm · BF16 fallback · 26.8s · 2.41 Wh</span>
      </div>
      <div class="gbs-sample-tag gbs-sample-tag--static gbs-sample-tag--right">
        <strong>Right · {{ challengerLabel }}</strong>
        <span>CUDA · Native FP8 · 9.4s · 0.71 Wh</span>
      </div>
    </div>

    <div class="gbs-diff__controls">
      <label :for="`diff-slider-${uid}`" class="gbs-diff__slider-label tabular-nums">
        Wipe position: <strong>{{ split }}%</strong> ({{ baselineLabel }} left · {{ challengerLabel }} right)
      </label>
      <input
        :id="`diff-slider-${uid}`"
        type="range"
        min="0"
        max="100"
        step="1"
        :value="split"
        :aria-valuetext="`${split}% baseline shown`"
        class="gbs-diff-range"
        :style="sliderStyle"
        @input="onRangeInput"
      />
    </div>
  </div>
</template>

<style scoped>
.gbs-diff {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.gbs-diff__caption {
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-muted);
}

.gbs-diff__stage {
  position: relative;
  width: 100%;
  aspect-ratio: 16 / 9;
  max-height: 400px;
  overflow: hidden;
  border-radius: var(--radius-panel);
  border: var(--border-width-thin) solid var(--border-default);
  background-color: var(--bg-panel);
}

.gbs-diff__viewport {
  position: relative;
  width: 100%;
  height: 100%;
  transform: scale(var(--zoom));
  transform-origin: center center;
  transition: transform var(--duration-surface-enter) var(--ease-out-expo);
}

.gbs-diff__layer {
  position: absolute;
  inset: 0;
}

.gbs-diff__layer--a {
  clip-path: inset(0 calc(100% - var(--split)) 0 0);
}

.gbs-diff__img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}

.gbs-diff__sample {
  position: relative;
  width: 100%;
  height: 100%;
  overflow: hidden;
}

.gbs-diff__sample--a {
  background: linear-gradient(135deg, var(--bg-panel), var(--accent-secondary-soft));
}

.gbs-diff__sample--b {
  background: linear-gradient(135deg, var(--bg-panel), var(--accent-primary-soft));
}

.gbs-sample-orb {
  position: absolute;
  top: 50%;
  left: 50%;
  width: 220px;
  height: 220px;
  transform: translate(-50%, -50%);
  border-radius: var(--radius-full);
  filter: blur(2px);
}

.gbs-sample-orb--a {
  background: radial-gradient(circle, var(--accent-secondary), var(--accent-tertiary-soft) 65%, transparent 72%);
  opacity: 0.78;
}

.gbs-sample-orb--b {
  background: radial-gradient(circle, var(--accent-primary), var(--status-warning-soft) 65%, transparent 72%);
  opacity: 0.85;
}

.gbs-sample-grid {
  position: absolute;
  inset: 0;
  background-image:
    linear-gradient(to right, var(--border-default) 1px, transparent 1px),
    linear-gradient(to bottom, var(--border-default) 1px, transparent 1px);
  background-size: 40px 40px;
  opacity: 0.4;
}

.gbs-diff__meta-bar {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: var(--space-3);
}

.gbs-sample-tag {
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-badge);
  background-color: var(--bg-panel);
  border: var(--border-width-thin) solid var(--border-default);
  font-size: var(--text-body-sm);
  color: var(--text-strong);
}

.gbs-sample-tag span {
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-muted);
}

.gbs-sample-tag--right { text-align: right; }

.gbs-diff__divider {
  position: absolute;
  inset-block: 0;
  left: var(--split);
  width: 2px;
  background-color: var(--accent-primary);
  box-shadow: var(--shadow-2);
  pointer-events: none;
}

.gbs-diff__controls {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.gbs-diff__slider-label {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}
</style>
