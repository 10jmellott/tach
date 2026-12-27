<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  AYU_APPEARANCES,
  AYU_SCALINGS,
  AyuBadge,
  AyuButton,
  AyuCard,
  AyuDataList,
  AyuIcon,
  AyuInput,
  AyuKbd,
  AyuSelect,
  AyuToggleGroup,
  useAyuTheme,
  useToast,
  type AyuAppearance,
  type AyuScaling,
} from '@10jmellott/ayu-radix'
import type { DataListItem } from '@10jmellott/ayu-radix/components/DataList.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import type { AppSettings } from '@/types/bench'

const store = useBenchStore()
const toast = useToast()
const { appearance, scaling, resetTheme } = useAyuTheme()
const presentmonInputRef = ref<HTMLInputElement | null>(null)

function triggerPresentmonBrowse() {
  presentmonInputRef.value?.click()
}

function onPresentmonFileSelected(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  const withPath = file as File & { path?: string }
  draft.value.presentmonPath = withPath.path || file.name
  toast.push({
    title: 'PresentMon executable selected',
    description: `Set path to ${draft.value.presentmonPath}. Click Save Settings to apply.`,
    variant: 'info',
  })
  input.value = ''
}

const draft = ref<AppSettings>({ ...store.settings })
const pollingStr = ref(String(store.settings.pollingIntervalMs))
const coreLimitStr = ref(String(store.settings.thermalCoreLimitC))
const hotspotLimitStr = ref(String(store.settings.thermalHotspotLimitC))
const cooldownStr = ref(String(store.settings.cooldownTargetC))
const iterStr = ref(String(store.settings.measuredIterations))
const saving = ref(false)

const currentDraftSettings = computed<AppSettings>(() => ({
  ...draft.value,
  pollingIntervalMs: Number(pollingStr.value) || 500,
  thermalCoreLimitC: Number(coreLimitStr.value) || 95,
  thermalHotspotLimitC: Number(hotspotLimitStr.value) || 110,
  cooldownTargetC: Number(cooldownStr.value) || 45,
  measuredIterations: Math.max(1, Number(iterStr.value) || 3),
}))

const isDirty = computed(
  () => JSON.stringify(currentDraftSettings.value) !== JSON.stringify(store.settings)
)

watch(
  isDirty,
  (dirty) => {
    store.settingsDirty = dirty
  },
  { immediate: true }
)

onMounted(() => {
  store.registerSettingsSaveHandler(save)
})

onBeforeUnmount(() => {
  store.settingsDirty = false
  store.registerSettingsSaveHandler(null)
})

watch(
  () => store.settings,
  (next) => {
    draft.value = { ...next }
    pollingStr.value = String(next.pollingIntervalMs)
    coreLimitStr.value = String(next.thermalCoreLimitC)
    hotspotLimitStr.value = String(next.thermalHotspotLimitC)
    cooldownStr.value = String(next.cooldownTargetC)
    iterStr.value = String(next.measuredIterations)
  }
)

const diagItems = computed<DataListItem[]>(() => [
  { label: 'Platform', value: store.elevationStatus?.platform ?? 'unknown', mono: true },
  {
    label: 'Windows UAC Elevation',
    value: store.elevationStatus?.isElevated
      ? 'Administrator'
      : store.elevationStatus?.isWindows
        ? 'Standard (Limited)'
        : 'Not Required on Host',
    badgeTone: store.elevationStatus?.isElevated ? 'success' : 'info',
  },
  { label: 'SQLite Journal Mode', value: store.dbDiagnostics?.journalMode ?? 'WAL', mono: true },
  { label: 'Database Path', value: store.dbDiagnostics?.dbPath ?? '—', mono: true, copyable: true },
  { label: 'Profiles / Presets', value: `${store.dbDiagnostics?.profilesCount ?? 0} / ${store.dbDiagnostics?.presetsCount ?? 0}`, mono: true },
  {
    label: 'Seeded Catalog',
    value: store.dbDiagnostics?.catalogCounts
      ? `${store.dbDiagnostics.catalogCounts.gpus} GPUs · ${store.dbDiagnostics.catalogCounts.cpus} CPUs · ${store.dbDiagnostics.catalogCounts.chipsets} Chipsets · ${store.dbDiagnostics.catalogCounts.memoryKits} RAM Kits`
      : 'Loading…',
    mono: true,
  },
  { label: 'Runs / Telemetry Rows', value: `${store.dbDiagnostics?.runsCount ?? 0} / ${store.dbDiagnostics?.telemetryCount ?? 0}`, mono: true },
])

async function save(): Promise<boolean> {
  saving.value = true
  try {
    await store.saveSettings(currentDraftSettings.value)
    toast.push({
      title: 'Settings saved',
      description: 'Updated telemetry polling, guardrails, and local endpoint defaults.',
      variant: 'success',
    })
    return true
  } catch (err) {
    toast.push({
      title: 'Validation error',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
    return false
  } finally {
    saving.value = false
  }
}

function setAppearance(v: string | string[]) {
  const val = Array.isArray(v) ? v[0] : v
  if (val) appearance.value = val as AyuAppearance
}

function setScaling(v: string | string[]) {
  const val = Array.isArray(v) ? v[0] : v
  if (val) scaling.value = val as AyuScaling
}
</script>

<template>
  <section class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <h1 class="gbs-page-title">Settings</h1>
        <p class="gbs-page-subtitle">
          Telemetry sensors, thermal limits, local endpoints, and theme configuration.
        </p>
      </div>
      <AyuButton variant="primary" :loading="saving" @click="save">
        <AyuIcon name="check" size="sm" />
        Save Settings
      </AyuButton>
    </div>

    <div class="gbs-grid-2">
      <!-- Diagnostics & UAC -->
      <AyuCard variant="elevated" padding="lg">
        <div class="gbs-card-head">
          <h2 class="gbs-section-title">Diagnostics &amp; Privileges</h2>
          <AyuButton size="sm" variant="secondary" @click="store.uacModalOpen = true">
            Preview UAC Modal
          </AyuButton>
        </div>
        <AyuDataList :items="diagItems" orientation="horizontal" size="2" />
      </AyuCard>

      <!-- Telemetry & Thermal Guardrails -->
      <AyuCard variant="elevated" padding="lg">
        <h2 class="gbs-section-title">Telemetry &amp; Thermal Safety</h2>
        <div class="gbs-form-grid">
          <AyuSelect
            v-model="draft.sensorProvider"
            label="Sensor Provider"
            :options="[
              { value: 'auto', label: 'Auto (LHM / NVML / ADLX / Sim)' },
              { value: 'lhm', label: 'LibreHardwareMonitorLib' },
              { value: 'nvml', label: 'NVIDIA NVML Direct' },
              { value: 'adlx', label: 'AMD ADLX FFI' },
              { value: 'simulated', label: 'Simulated Fallback' },
            ]"
          />
          <AyuSelect
            v-model="pollingStr"
            label="Polling Cadence"
            :options="[
              { value: '250', label: '250 ms (High Frequency)' },
              { value: '500', label: '500 ms (Default)' },
              { value: '1000', label: '1000 ms (Low Overhead)' },
            ]"
          />
          <AyuInput v-model="cooldownStr" label="Cooldown Target (°C)" inputmode="numeric" mono />
          <AyuInput v-model="iterStr" label="Measured Iterations (N)" inputmode="numeric" mono />
          <AyuInput v-model="coreLimitStr" label="Core Shutoff Limit (°C)" inputmode="numeric" mono />
          <AyuInput v-model="hotspotLimitStr" label="Hotspot Shutoff Limit (°C)" inputmode="numeric" mono />
        </div>
        <div class="gbs-row">
          <span class="gbs-muted-sm">Global Capture Hotkey:</span>
          <AyuKbd>Ctrl</AyuKbd>
          <AyuKbd>Shift</AyuKbd>
          <AyuKbd>F10</AyuKbd>
          <AyuBadge tone="info" variant="soft" mono>3s consecutive hold</AyuBadge>
        </div>
      </AyuCard>
    </div>

    <div class="gbs-grid-2">
      <!-- Local Endpoints -->
      <AyuCard variant="elevated" padding="lg">
        <div class="gbs-card-head">
          <h2 class="gbs-section-title">Local Inference Endpoints</h2>
          <AyuBadge tone="success" variant="soft">Local Only</AyuBadge>
        </div>
        <div class="gbs-stack">
          <AyuInput v-model="draft.ollamaEndpoint" label="Ollama Native URL" mono placeholder="http://127.0.0.1:11434" />
          <AyuInput v-model="draft.openaiEndpoint" label="OpenAI-Compatible SSE URL" mono placeholder="http://127.0.0.1:1234" />
          <AyuInput v-model="draft.comfyuiEndpoint" label="ComfyUI Service URL" mono placeholder="http://127.0.0.1:8188" />
        </div>
      </AyuCard>

      <!-- Theme -->
      <AyuCard variant="elevated" padding="lg">
        <div class="gbs-card-head">
          <h2 class="gbs-section-title">Theme</h2>
          <AyuButton size="sm" variant="ghost" @click="resetTheme">
            <AyuIcon name="rotateCcw" size="sm" />
            Reset
          </AyuButton>
        </div>

        <div class="gbs-stack">
          <div class="gbs-theme-row">
            <span class="gbs-theme-label">Appearance</span>
            <AyuToggleGroup
              :model-value="appearance"
              :options="AYU_APPEARANCES.map((a) => ({ value: a.id, label: a.label, icon: a.icon }))"
              size="sm"
              variant="soft"
              aria-label="Theme appearance"
              @update:model-value="setAppearance"
            />
          </div>

          <div class="gbs-theme-row">
            <span class="gbs-theme-label">Scaling</span>
            <AyuToggleGroup
              :model-value="scaling"
              :options="AYU_SCALINGS.map((s) => ({ value: s, label: s }))"
              size="sm"
              variant="soft"
              aria-label="UI scaling factor"
              @update:model-value="setScaling"
            />
          </div>
        </div>
      </AyuCard>
    </div>

    <!-- Dedicated PresentMon Setup Section -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">PresentMon Setup</h2>
        <AyuBadge tone="info" variant="soft" mono>Windows ETW</AyuBadge>
      </div>
      <div class="gbs-stack">
        <p class="gbs-muted-sm">
          Tach uses Intel PresentMon to capture low-overhead frame times, 1% lows, and stutter metrics during gaming benchmarks.
        </p>
        <div class="gbs-file-row">
          <div class="gbs-file-input">
            <AyuInput
              v-model="draft.presentmonPath"
              label="PresentMon Executable Path"
              mono
              placeholder="C:\Tools\PresentMon\PresentMon.exe"
            />
          </div>
          <input
            ref="presentmonInputRef"
            type="file"
            accept=".exe"
            class="gbs-hidden-file"
            aria-label="Select PresentMon executable"
            @change="onPresentmonFileSelected"
          />
          <AyuButton type="button" variant="secondary" @click="triggerPresentmonBrowse">
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />
            </svg>
            Browse .exe
          </AyuButton>
        </div>
        <ol class="gbs-setup-steps">
          <li>Download the official console release (<code>PresentMon-*.exe</code>) from Intel's PresentMon GitHub releases page.</li>
          <li>Place the executable in a permanent local folder (for example, <code>C:\Tools\PresentMon\PresentMon.exe</code>) and select it with <strong>Browse .exe</strong> above.</li>
          <li>Run Tach as <strong>Administrator</strong> when capturing live games so PresentMon can access Windows ETW frame events.</li>
          <li>Click <strong>Save Settings</strong> to store the path locally for automatic invocation.</li>
        </ol>
      </div>
    </AyuCard>
  </section>
</template>

<style scoped>
.gbs-muted-sm {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}

.gbs-file-row {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: var(--space-3);
}

.gbs-file-input {
  flex: 1 1 320px;
  min-width: 0;
}

.gbs-hidden-file {
  display: none;
}

.gbs-setup-steps {
  margin: 0;
  padding-inline-start: var(--space-5);
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  font-size: var(--text-body-sm);
  color: var(--text-muted);
  line-height: 1.5;
}

.gbs-setup-steps code {
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-strong);
  background-color: var(--bg-panel);
  padding: 1px var(--space-1);
  border-radius: var(--radius-2);
}

.gbs-theme-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
}

.gbs-theme-label {
  font-family: var(--font-label);
  font-size: var(--text-label-md);
  color: var(--text-strong);
}

.gbs-swatch-row {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.gbs-swatch {
  width: 24px;
  height: 24px;
  border-radius: var(--radius-full);
  border: 2px solid transparent;
  cursor: pointer;
}

.gbs-swatch--active {
  border-color: var(--text-strong);
  box-shadow: 0 0 0 2px var(--bg-canvas);
}
</style>
