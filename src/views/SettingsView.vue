<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  AYU_APPEARANCES,
  AYU_SCALINGS,
  AyuBadge,
  AyuButton,
  AyuCallout,
  AyuCard,
  AyuDataList,
  AyuIcon,
  AyuInput,
  AyuKbd,
  AyuSelect,
  AyuTabs,
  AyuToggleGroup,
  useAyuTheme,
  useToast,
  type AyuAppearance,
  type AyuScaling,
} from '@10jmellott/ayu-radix'
import type { DataListItem } from '@10jmellott/ayu-radix/components/DataList.vue'
import type { TabItem } from '@10jmellott/ayu-radix/components/Tabs.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import { bridge } from '@/services/tauriBridge'
import { useElectricityRate } from '@/composables/useElectricityRate'
import type { AppSettings } from '@/types/bench'

const LHM_RELEASES_URL = 'https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases'
const PRESENTMON_RELEASES_URL = 'https://github.com/GameTechDev/PresentMon/releases'

const downloadingLhm = ref(false)
const lhmDownloadedVersion = ref<string | null>(null)
const lhmExePath = ref<string | null>(null)
const launchingLhm = ref(false)
const downloadingPresentmon = ref(false)
const presentmonToolPath = ref<string | null>(null)
const detectingEndpoints = ref(false)

async function handleAutoDetectEndpoints() {
  detectingEndpoints.value = true
  try {
    const probes = await bridge.detectLocalEndpoints()
    const filled: string[] = []
    const reachable: string[] = []
    for (const p of probes) {
      if (!p.reachable) continue
      const label = p.serviceType === 'ollama' ? 'Ollama' : 'ComfyUI'
      reachable.push(`${label} (${p.endpointUrl})`)
      if (p.serviceType === 'ollama' && !draft.value.ollamaEndpoint.trim()) {
        draft.value.ollamaEndpoint = p.endpointUrl
        filled.push(label)
      }
      if (p.serviceType === 'comfyui' && !draft.value.comfyuiEndpoint.trim()) {
        draft.value.comfyuiEndpoint = p.endpointUrl
        filled.push(label)
      }
    }
    if (filled.length > 0) {
      toast.push({
        title: 'Local endpoints detected',
        description: `Auto-filled ${filled.join(' and ')}. Click Save Settings to apply.`,
        variant: 'success',
      })
    } else if (reachable.length > 0) {
      toast.push({
        title: 'Already configured',
        description: `Detected ${reachable.join(', ')}, and fields are already filled.`,
        variant: 'info',
      })
    } else {
      toast.push({
        title: 'No local services detected',
        description: 'Could not reach Ollama (127.0.0.1:11434) or ComfyUI (127.0.0.1:8188).',
        variant: 'warning',
      })
    }
  } catch (err) {
    toast.push({
      title: 'Detection failed',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  } finally {
    detectingEndpoints.value = false
  }
}

async function openExternalLink(url: string) {
  try {
    await bridge.openExternalUrl(url)
  } catch (err) {
    toast.push({
      title: 'Could not open link',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  }
}

async function handleDownloadLhm() {
  downloadingLhm.value = true
  try {
    const res = await bridge.downloadLatestTool('lhm')
    lhmDownloadedVersion.value = res.version
    lhmExePath.value = res.exePath
    store.lhmExePath = res.exePath
    toast.push({
      title: `LibreHardwareMonitor ${res.version} ready`,
      description: res.message,
      variant: 'success',
    })
  } catch (err) {
    toast.push({
      title: 'Download failed',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  } finally {
    downloadingLhm.value = false
  }
}

async function handleLaunchLhm() {
  launchingLhm.value = true
  try {
    const msg = await bridge.launchLhm()
    void store.enableFastRecheck()
    toast.push({
      title: 'Launching LibreHardwareMonitor',
      description: `${msg} Rechecking Endpoints & GPU metrics every 15s.`,
      variant: 'info',
    })
  } catch (err) {
    toast.push({
      title: 'Launch failed',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  } finally {
    launchingLhm.value = false
  }
}

async function handleDownloadPresentmon() {
  downloadingPresentmon.value = true
  try {
    const res = await bridge.downloadLatestTool('presentmon')
    draft.value.presentmonPath = res.exePath
    presentmonToolPath.value = res.exePath
    store.settings = { ...store.settings, presentmonPath: res.exePath }
    toast.push({
      title: `PresentMon ${res.version} ready`,
      description: res.message,
      variant: 'success',
    })
  } catch (err) {
    toast.push({
      title: 'Download failed',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  } finally {
    downloadingPresentmon.value = false
  }
}

const store = useBenchStore()
const { rateStr: electricityRateStr } = useElectricityRate()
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

onMounted(async () => {
  store.registerSettingsSaveHandler(save)
  try {
    const paths = await bridge.getToolPaths()
    if (paths.lhmExePath) lhmExePath.value = paths.lhmExePath
    if (paths.presentmonExePath) presentmonToolPath.value = paths.presentmonExePath
  } catch {
    // Non-fatal in browser mode
  }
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

type TelemetryTabId = 'nvidia' | 'amd' | 'intel'

const detectedGpuVendor = computed<TelemetryTabId | null>(() => {
  const raw = (store.detectedSystem?.gpuVendor || store.activeProfile?.gpuVendor || '').toUpperCase()
  const name = (store.detectedSystem?.gpuName || store.activeProfile?.gpuName || '').toUpperCase()
  const combined = `${raw} ${name}`
  if (combined.includes('NVIDIA') || combined.includes('GEFORCE') || combined.includes('RTX') || combined.includes('GTX')) return 'nvidia'
  if (combined.includes('AMD') || combined.includes('RADEON') || combined.includes('ADVANCED MICRO')) return 'amd'
  if (combined.includes('INTEL') || combined.includes('ARC')) return 'intel'
  return null
})

const detectedGpuName = computed(() =>
  store.detectedSystem?.gpuName
    || (store.activeProfile?.gpuName && store.activeProfile.gpuName !== '-' ? store.activeProfile.gpuName : null)
)

const isWindowsHost = computed(() => store.elevationStatus?.isWindows ?? false)
const isLinuxHost = computed(() => (store.elevationStatus?.platform ?? '').toLowerCase().includes('linux'))

const liveTelemetryProvider = computed(() => {
  const p = store.latestTelemetry?.provider?.trim().toLowerCase()
  return p && p !== 'simulated' ? p : null
})

const telemetryTab = ref<string>(detectedGpuVendor.value ?? 'nvidia')
const userPickedTelemetryTab = ref(false)

watch(detectedGpuVendor, (vendor) => {
  if (vendor && !userPickedTelemetryTab.value) {
    telemetryTab.value = vendor
  }
})

function onTelemetryTabChange(val: string) {
  userPickedTelemetryTab.value = true
  telemetryTab.value = val
}

const telemetryTabs = computed<TabItem[]>(() => {
  const all: Array<TabItem & { id: TelemetryTabId }> = [
    { id: 'nvidia', label: 'NVIDIA', badge: detectedGpuVendor.value === 'nvidia' ? 'Detected' : undefined },
    { id: 'amd', label: 'AMD', badge: detectedGpuVendor.value === 'amd' ? 'Detected' : undefined },
    { id: 'intel', label: 'Intel / Other', badge: detectedGpuVendor.value === 'intel' ? 'Detected' : undefined },
  ]
  const preferred = detectedGpuVendor.value
  if (!preferred) return all
  return [...all].sort((a, b) => (a.id === preferred ? -1 : b.id === preferred ? 1 : 0))
})

const telemetryRecommendation = computed<{
  tone: 'success' | 'info' | 'warning'
  title: string
  body: string
}>(() => {
  const gpuLabel = detectedGpuName.value || 'your GPU'
  if (liveTelemetryProvider.value) {
    const sample = store.latestTelemetry
    const detail = sample
      ? ` Latest reading: ${sample.gpuTempC.toFixed(1)}°C, ${sample.coreClockMhz.toFixed(0)} MHz core, ${sample.memClockMhz.toFixed(0)} MHz mem.`
      : ''
    return {
      tone: 'success',
      title: `Live telemetry active via ${liveTelemetryProvider.value}`,
      body: `Tach is receiving real readings for ${gpuLabel} and will record clocks and temperatures during every benchmark run.${detail}`,
    }
  }
  if (store.settings.sensorProvider === 'simulated') {
    return {
      tone: 'warning',
      title: 'Simulated telemetry is enabled',
      body: 'Switch Sensor Provider back to Auto above to measure real GPU clock speeds and temperatures during benchmarks.',
    }
  }
  if (detectedGpuVendor.value === 'nvidia') {
    return {
      tone: 'info',
      title: `Recommended for ${gpuLabel}: No extra app required`,
      body: isWindowsHost.value
        ? 'Tach reads clocks, temps, power, utilization, and VRAM directly from nvidia-smi (bundled with NVIDIA drivers). Run LibreHardwareMonitor as Administrator only if you also want GPU Hot Spot temperature.'
        : 'Tach reads clocks, temps, power, utilization, and VRAM directly from nvidia-smi (bundled with NVIDIA drivers).',
    }
  }
  if ((detectedGpuVendor.value === 'amd' || detectedGpuVendor.value === 'intel') && isWindowsHost.value) {
    return {
      tone: 'warning',
      title: `Recommended for ${gpuLabel}: Run LibreHardwareMonitor as Administrator`,
      body: 'AMD and Intel Windows drivers do not include a built-in CLI like nvidia-smi. Start LibreHardwareMonitor.exe (or OpenHardwareMonitor) as Administrator while benchmarking so Tach can read clocks, core/hotspot temps, power, and fan speeds via WMI.',
    }
  }
  if (detectedGpuVendor.value === 'amd' && isLinuxHost.value) {
    return {
      tone: 'info',
      title: `Recommended for ${gpuLabel}: rocm-smi or kernel hwmon`,
      body: 'Tach reads rocm-smi when installed and otherwise falls back automatically to kernel /sys/class/drm/card*/device/hwmon sensors.',
    }
  }
  return {
    tone: 'info',
    title: detectedGpuName.value ? `Detected ${detectedGpuName.value}` : 'No live GPU sensor detected yet',
    body: 'Keep Sensor Provider set to Auto above. On Windows, LibreHardwareMonitor (run as Administrator) works across NVIDIA, AMD, and Intel GPUs.',
  }
})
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

      <!-- Energy cost -->
      <AyuCard variant="elevated" padding="lg">
        <h2 class="gbs-section-title">Electricity Cost</h2>
        <div class="gbs-form-grid">
          <AyuInput v-model="electricityRateStr" label="Electricity Rate ($/kWh)" inputmode="numeric" mono />
        </div>
        <p class="gbs-muted-sm">Used to estimate run cost on the Run Detail page. Applied immediately.</p>
      </AyuCard>
    </div>

    <div class="gbs-grid-2">
      <!-- Local Endpoints -->
      <AyuCard variant="elevated" padding="lg">
        <div class="gbs-card-head">
          <h2 class="gbs-section-title">Local Inference Endpoints</h2>
          <div class="gbs-actions">
            <AyuButton
              type="button"
              size="sm"
              variant="secondary"
              :loading="detectingEndpoints"
              @click="handleAutoDetectEndpoints"
            >
              Auto-detect
            </AyuButton>
            <AyuBadge tone="success" variant="soft">Local Only</AyuBadge>
          </div>
        </div>
        <div class="gbs-stack">
          <AyuInput v-model="draft.ollamaEndpoint" label="Ollama Native URL" mono placeholder="Optional — e.g. http://127.0.0.1:11434" />
          <AyuInput v-model="draft.openaiEndpoint" label="OpenAI-Compatible SSE URL" mono placeholder="Optional — e.g. http://127.0.0.1:1234" />
          <AyuInput v-model="draft.comfyuiEndpoint" label="ComfyUI Service URL" mono placeholder="Optional — e.g. http://127.0.0.1:8188" />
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

    <!-- Dedicated GPU Telemetry Setup Section -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <div>
          <h2 class="gbs-section-title">GPU Telemetry Setup</h2>
          <p v-if="detectedGpuName" class="gbs-muted-sm">
            Detected GPU: <strong>{{ detectedGpuName }}</strong>
          </p>
        </div>
        <AyuBadge
          :tone="liveTelemetryProvider ? 'success' : store.settings.sensorProvider === 'simulated' ? 'warning' : 'info'"
          variant="soft"
          mono
        >
          {{ liveTelemetryProvider ? `Active: ${liveTelemetryProvider}` : store.settings.sensorProvider === 'simulated' ? 'Simulated' : 'Clocks & Temps' }}
        </AyuBadge>
      </div>
      <div class="gbs-stack">
        <AyuCallout :tone="telemetryRecommendation.tone" :title="telemetryRecommendation.title">
          {{ telemetryRecommendation.body }}
        </AyuCallout>

        <AyuTabs
          :model-value="telemetryTab"
          :tabs="telemetryTabs"
          aria-label="GPU telemetry setup by vendor"
          @update:model-value="onTelemetryTabChange"
        >
          <template #nvidia>
            <ol class="gbs-setup-steps">
              <li><strong>No extra install required:</strong> Tach uses <code>nvidia-smi</code>, which ships automatically with standard NVIDIA Game Ready / Studio / Linux drivers.</li>
              <li><strong>Measured sensors:</strong> Core temperature, core &amp; memory clock speeds, board power (W), fan %, GPU utilization, and VRAM usage are recorded during every benchmark.</li>
              <li><strong>Optional Hot Spot temp (Windows):</strong> Because <code>nvidia-smi</code> does not expose GPU Hot Spot on most GeForce cards, download <a class="gbs-ext-link" :href="LHM_RELEASES_URL" target="_blank" rel="noopener noreferrer" @click.prevent="openExternalLink(LHM_RELEASES_URL)">LibreHardwareMonitor on GitHub</a> and run <code>LibreHardwareMonitor.exe</code> as <strong>Administrator</strong> if you want Hot Spot readings alongside core temp.</li>
              <li><strong>If readings stay empty:</strong> Confirm <code>nvidia-smi</code> runs in a terminal, keep <strong>Sensor Provider</strong> set to <strong>Auto</strong> (or <strong>NVIDIA NVML Direct</strong>), and click <strong>Save Settings</strong>.</li>
            </ol>
          </template>

          <template #amd>
            <ol class="gbs-setup-steps">
              <li><strong>Windows (recommended):</strong> Download <a class="gbs-ext-link" :href="LHM_RELEASES_URL" target="_blank" rel="noopener noreferrer" @click.prevent="openExternalLink(LHM_RELEASES_URL)">LibreHardwareMonitor from GitHub Releases</a> (or OpenHardwareMonitor) and extract it to a permanent folder.</li>
              <li>Run <code>LibreHardwareMonitor.exe</code> as <strong>Administrator</strong> and leave it open while benchmarking.</li>
              <li><strong>Enable Remote Web Server (recommended for LHM 0.9.5+):</strong> In LibreHardwareMonitor, open <strong>Options → Remote Web Server → Run</strong> (default port <code>8085</code>). Tach reads <code>http://127.0.0.1:8085/data.json</code> directly and avoids Windows WMI <code>Invalid namespace</code> bugs in newer LHM releases.</li>
              <li><strong>Linux:</strong> No Windows exe needed — Tach automatically reads <code>rocm-smi</code> if installed, or falls back to kernel <code>/sys/class/drm/card*/device/hwmon</code> sensors.</li>
              <li>Keep <strong>Sensor Provider</strong> set to <strong>Auto</strong> above and click <strong>Save Settings</strong>. Tach records samples automatically at the start, during, and at the end of every benchmark.</li>
            </ol>
          </template>

          <template #intel>
            <ol class="gbs-setup-steps">
              <li><strong>Windows (recommended):</strong> Download <a class="gbs-ext-link" :href="LHM_RELEASES_URL" target="_blank" rel="noopener noreferrer" @click.prevent="openExternalLink(LHM_RELEASES_URL)">LibreHardwareMonitor from GitHub Releases</a> and extract it to a permanent folder.</li>
              <li>Run <code>LibreHardwareMonitor.exe</code> as <strong>Administrator</strong> and leave it open while benchmarking.</li>
              <li><strong>Enable Remote Web Server (recommended for LHM 0.9.5+):</strong> In LibreHardwareMonitor, open <strong>Options → Remote Web Server → Run</strong> (default port <code>8085</code>) so Tach can read sensors directly even if Windows WMI isn't registered.</li>
              <li><strong>Linux:</strong> Tach automatically reads kernel <code>/sys/class/drm/card*/device/hwmon</code> sensors when exposed by the <code>xe</code> / <code>i915</code> driver.</li>
              <li>Keep <strong>Sensor Provider</strong> set to <strong>Auto</strong> above and click <strong>Save Settings</strong>. Readings appear live on Overview and Run, and are saved per run in Results.</li>
            </ol>
          </template>
        </AyuTabs>
        <div class="gbs-row">
          <AyuButton
            type="button"
            size="sm"
            variant="secondary"
            :loading="downloadingLhm"
            @click="handleDownloadLhm"
          >
            {{ lhmDownloadedVersion ? `Update LibreHardwareMonitor (${lhmDownloadedVersion})` : 'Download Latest LibreHardwareMonitor' }}
          </AyuButton>
          <AyuButton
            type="button"
            size="sm"
            variant="ghost"
            :loading="launchingLhm"
            @click="handleLaunchLhm"
          >
            Launch as Admin
          </AyuButton>
        </div>
        <p v-if="lhmExePath" class="gbs-muted-sm">
          Executable: <code class="gbs-path-code">{{ lhmExePath }}</code>
        </p>
      </div>
    </AyuCard>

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
          <AyuButton
            type="button"
            variant="primary"
            :loading="downloadingPresentmon"
            @click="handleDownloadPresentmon"
          >
            Download Latest
          </AyuButton>
        </div>
        <p v-if="presentmonToolPath || (draft.presentmonPath && draft.presentmonPath !== 'PresentMon.exe')" class="gbs-muted-sm">
          Executable: <code class="gbs-path-code">{{ presentmonToolPath || draft.presentmonPath }}</code>
        </p>
        <ol class="gbs-setup-steps">
          <li>Download the official console release (<code>PresentMon-*.exe</code>) from <a class="gbs-ext-link" :href="PRESENTMON_RELEASES_URL" target="_blank" rel="noopener noreferrer" @click.prevent="openExternalLink(PRESENTMON_RELEASES_URL)">Intel PresentMon on GitHub Releases</a>.</li>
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

.gbs-ext-link {
  color: var(--accent-text);
  text-decoration: underline;
  text-underline-offset: 2px;
}

.gbs-ext-link:hover {
  color: var(--accent-primary);
}

.gbs-path-code {
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-strong);
  background-color: var(--bg-panel);
  padding: 1px var(--space-1);
  border-radius: var(--radius-2);
  word-break: break-all;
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
