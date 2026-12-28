import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import hardwareCatalogJson from '../../shared/hardware-catalog.json'
import { presetHasRandomSeeds } from '@/utils/comfyWorkflow'
import { isNativeRasterPreset } from '@/utils/gamingBench'
import type {
  AppSettings,
  ArtifactPreviewPayload,
  ComfyWorkflowCheckInput,
  ComfyWorkflowValidation,
  ComparisonReport,
  CreateProfileInput,
  DbDiagnostics,
  DetectedDisplay,
  DetectedSystemInfo,
  ElevationStatus,
  EndpointHealth,
  ExportFormat,
  GamingCapture,
  HardwareCatalog,
  HardwareProfile,
  ImportPresentMonInput,
  ModuleType,
  NativeGraphicsProbeReport,
  OllamaPullProgress,
  OrchestratorState,
  PresetComparisonRow,
  PreswapStep,
  RelaunchResult,
  RunDetail,
  RunListItem,
  SuitePreset,
  TelemetrySample,
  ThermalAlertEvent,
  ToolDownloadResult,
  ToolPaths,
} from '@/types/bench'

const SIM_CATALOG: HardwareCatalog = hardwareCatalogJson as HardwareCatalog

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

// ============================================================================
// In-browser simulation fallback (used when running `pnpm dev` outside Tauri)
// ============================================================================

const simProfiles: HardwareProfile[] = []

const simPresets: SuitePreset[] = [
  {
    id: 'RASTER-FUR-1440P-VK',
    moduleType: 'gaming',
    presetName: 'Fur Torus — 1440p Native (Vulkan)',
    isLocked: false,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      scene: 'fur_torus',
      api: 'vulkan',
      resolution: '2560x1440',
      fullscreen: false,
      quality: 'high',
      msaa: 4,
      upscaler: 'none',
      renderScalePct: 100,
      sharpness: 0.5,
      vsync: false,
      durationS: 20,
      warmupS: 3,
      showOverlay: true,
    }, null, 2),
  },
  {
    id: 'RASTER-FUR-4K-DX12',
    moduleType: 'gaming',
    presetName: 'Fur Torus — 4K Native (DirectX 12)',
    isLocked: false,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      scene: 'fur_torus',
      api: 'dx12',
      resolution: '3840x2160',
      fullscreen: false,
      quality: 'ultra',
      msaa: 1,
      upscaler: 'none',
      renderScalePct: 100,
      sharpness: 0.5,
      vsync: false,
      durationS: 20,
      warmupS: 3,
      showOverlay: true,
    }, null, 2),
  },
  {
    id: 'RASTER-FUR-4K-FSR-VK',
    moduleType: 'gaming',
    presetName: 'Fur Torus — 4K FSR1 Quality (Vulkan)',
    isLocked: false,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      scene: 'fur_torus',
      api: 'vulkan',
      resolution: '3840x2160',
      fullscreen: false,
      quality: 'ultra',
      msaa: 1,
      upscaler: 'fsr1',
      renderScalePct: 67,
      sharpness: 0.5,
      vsync: false,
      durationS: 20,
      warmupS: 3,
      showOverlay: true,
    }, null, 2),
  },
  {
    id: 'RASTER-KNOT-1440P-GL',
    moduleType: 'gaming',
    presetName: 'Tessellated Knot — 1440p Native (OpenGL)',
    isLocked: false,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      scene: 'geometry_knot',
      api: 'opengl',
      resolution: '2560x1440',
      fullscreen: false,
      quality: 'high',
      msaa: 4,
      upscaler: 'none',
      renderScalePct: 100,
      sharpness: 0.5,
      vsync: false,
      durationS: 20,
      warmupS: 3,
      showOverlay: true,
    }, null, 2),
  },
  {
    id: 'RASTER-VOLUMETRIC-4K-FSR',
    moduleType: 'gaming',
    presetName: 'Volumetric Core — 4K FSR1 Perf (Auto)',
    isLocked: false,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      scene: 'shader_tunnel',
      api: 'auto',
      resolution: '3840x2160',
      fullscreen: false,
      quality: 'high',
      msaa: 1,
      upscaler: 'fsr1',
      renderScalePct: 50,
      sharpness: 0.5,
      vsync: false,
      durationS: 20,
      warmupS: 3,
      showOverlay: true,
    }, null, 2),
  },
  {
    id: 'RASTER-PBR-1080P-AUTO',
    moduleType: 'gaming',
    presetName: 'PBR Monolith Array — 1080p Native (Auto)',
    isLocked: false,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      scene: 'pbr_grid',
      api: 'auto',
      resolution: '1920x1080',
      fullscreen: false,
      quality: 'high',
      msaa: 4,
      upscaler: 'none',
      renderScalePct: 100,
      sharpness: 0.5,
      vsync: false,
      durationS: 20,
      warmupS: 3,
      showOverlay: true,
    }, null, 2),
  },
  {
    id: 'IMPORT-GAME-CSV',
    moduleType: 'gaming',
    presetName: 'External Game Capture (PresentMon CSV)',
    isLocked: false,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      importOnly: true,
      captureMode: 'imported',
    }, null, 2),
  },
]

let simSettings: AppSettings = {
  pollingIntervalMs: 500,
  sensorProvider: 'simulated',
  cooldownTargetC: 45.0,
  cooldownSlopeCPer15s: 2.0,
  thermalCoreLimitC: 95.0,
  thermalHotspotLimitC: 110.0,
  thermalHoldSeconds: 3,
  ollamaEndpoint: 'http://127.0.0.1:11434',
  openaiEndpoint: '',
  comfyuiEndpoint: 'http://127.0.0.1:8188',
  presentmonPath: 'PresentMon.exe',
  globalHotkey: 'Ctrl+Shift+F10',
  idleBaselineSeconds: 30,
  measuredIterations: 3,
}

let simChecklist: PreswapStep[] = [
  { id: 1, title: 'Execute Baseline Runs', description: 'Run the suite on the current GPU ensuring CV <= 3.0% across measured iterations.', completed: true },
  { id: 2, title: 'Export and Back Up Data', description: 'Export results (CSV, Markdown, JSON) and back up benchmark_studio.db to secondary storage.', completed: false },
  { id: 3, title: 'Power Delivery Inspection', description: 'Confirm dedicated 8-pin PCIe leads or ATX 3.0/3.1 native 12V-2x6 / 12VHPWR cabling.', completed: false },
  { id: 4, title: 'Clean Driver Uninstallation', description: 'Boot safe mode and run DDU (or uninstall existing driver stack cleanly) before powering down.', completed: false },
  { id: 5, title: 'Physical Hardware Swap', description: 'Seat the replacement GPU firmly in the primary PCIe x16 slot and verify power connector seating.', completed: false },
  { id: 6, title: 'Platform Verification', description: 'Confirm Resizable BAR / SAM in BIOS, install clean drivers, and match display refresh/HDR topology.', completed: false },
  { id: 7, title: 'Record & Run Comparison', description: 'Record ambient temp, activate the new profile, run matching presets, and optionally open Compare.', completed: false },
]

interface SimComparisonSeed {
  presetId: string
  presetName: string
  moduleType: 'llm' | 'comfyui' | 'gaming'
  metricLabel: string
  unit: string
  higherIsBetter: boolean
  aVal: number
  bVal: number
  aEff: number
  bEff: number
  effLabel: string
  aCv: number
  bCv: number
  aBackend: string
  bBackend: string
}

const SIM_PAIRS: SimComparisonSeed[] = [
  { presetId: 'LLM-Short-QA', presetName: 'Short QA — Baseline Latency', moduleType: 'llm', metricLabel: 'Decode TPS', unit: 'tok/s', higherIsBetter: true, aVal: 58.2, bVal: 102.4, aEff: 0.19, bEff: 0.42, effLabel: 'tok/s/W', aCv: 1.4, bCv: 1.1, aBackend: 'ROCm', bBackend: 'CUDA' },
  { presetId: 'LLM-Code-Gen', presetName: 'Code Gen — Synthetic Throughput', moduleType: 'llm', metricLabel: 'Decode TPS', unit: 'tok/s', higherIsBetter: true, aVal: 44.8, bVal: 82.1, aEff: 0.14, bEff: 0.32, effLabel: 'tok/s/W', aCv: 1.8, bCv: 1.2, aBackend: 'ROCm', bBackend: 'CUDA' },
  { presetId: 'LLM-RAG-Med', presetName: 'RAG Medium — Prefill Stress (4K)', moduleType: 'llm', metricLabel: 'Decode TPS', unit: 'tok/s', higherIsBetter: true, aVal: 42.3, bVal: 76.9, aEff: 0.13, bEff: 0.29, effLabel: 'tok/s/W', aCv: 2.1, bCv: 1.5, aBackend: 'ROCm', bBackend: 'CUDA' },
  { presetId: 'LLM-RAG-Long', presetName: 'RAG Long — Context Scaling (8K)', moduleType: 'llm', metricLabel: 'Decode TPS', unit: 'tok/s', higherIsBetter: true, aVal: 31.4, bVal: 62.5, aEff: 0.09, bEff: 0.23, effLabel: 'tok/s/W', aCv: 5.6, bCv: 1.9, aBackend: 'ROCm', bBackend: 'CUDA' },
  { presetId: 'LLM-Reasoning', presetName: 'Reasoning — Power/Thermal Soak', moduleType: 'llm', metricLabel: 'Decode TPS', unit: 'tok/s', higherIsBetter: true, aVal: 24.1, bVal: 49.8, aEff: 0.07, bEff: 0.18, effLabel: 'tok/s/W', aCv: 2.4, bCv: 1.6, aBackend: 'ROCm', bBackend: 'CUDA' },
  { presetId: 'IMG-ZImage-Turbo-Speed', presetName: 'Z-Image Turbo (6B INT8)', moduleType: 'comfyui', metricLabel: 'Wall Time', unit: 's', higherIsBetter: false, aVal: 9.8, bVal: 4.9, aEff: 1.19, bEff: 2.78, effLabel: 'img/Wh', aCv: 1.9, bCv: 1.3, aBackend: 'ROCm (BF16)', bBackend: 'CUDA (INT8)' },
  { presetId: 'IMG-FLUX3-Klein-Gen', presetName: 'FLUX 3 Image Klein (5.6B INT8)', moduleType: 'comfyui', metricLabel: 'Wall Time', unit: 's', higherIsBetter: false, aVal: 19.4, bVal: 8.2, aEff: 0.58, bEff: 1.61, effLabel: 'img/Wh', aCv: 2.2, bCv: 1.1, aBackend: 'ROCm (BF16)', bBackend: 'CUDA (INT8)' },
  { presetId: 'IMG-Krea2-Turbo-Photo', presetName: 'Krea 2 Turbo (12B DiT FP8)', moduleType: 'comfyui', metricLabel: 'Wall Time', unit: 's', higherIsBetter: false, aVal: 26.8, bVal: 9.4, aEff: 0.41, bEff: 1.41, effLabel: 'img/Wh', aCv: 2.7, bCv: 1.4, aBackend: 'ROCm (BF16 fallback)', bBackend: 'CUDA (Native FP8)' },
  { presetId: 'IMG-QwenImage21-Text', presetName: 'Qwen-Image-2.1 (7B+8B INT8)', moduleType: 'comfyui', metricLabel: 'Wall Time', unit: 's', higherIsBetter: false, aVal: 38.5, bVal: 16.7, aEff: 0.29, bEff: 0.81, effLabel: 'img/Wh', aCv: 2.0, bCv: 1.2, aBackend: 'ROCm (BF16)', bBackend: 'CUDA (INT8)' },
  { presetId: 'RASTER-FUR-1440P-VK', presetName: 'Fur Torus — 1440p Native (Vulkan)', moduleType: 'gaming', metricLabel: 'Average FPS', unit: 'FPS', higherIsBetter: true, aVal: 118.4, bVal: 174.2, aEff: 0.36, bEff: 0.64, effLabel: 'FPS/W', aCv: 1.5, bCv: 1.2, aBackend: 'Vulkan', bBackend: 'Vulkan' },
  { presetId: 'RASTER-FUR-4K-DX12', presetName: 'Fur Torus — 4K Native (DirectX 12)', moduleType: 'gaming', metricLabel: 'Average FPS', unit: 'FPS', higherIsBetter: true, aVal: 54.2, bVal: 92.5, aEff: 0.16, bEff: 0.32, effLabel: 'FPS/W', aCv: 1.4, bCv: 1.1, aBackend: 'DirectX 12', bBackend: 'DirectX 12' },
  { presetId: 'RASTER-FUR-4K-FSR-VK', presetName: 'Fur Torus — 4K FSR1 Quality (Vulkan)', moduleType: 'gaming', metricLabel: 'Average FPS', unit: 'FPS', higherIsBetter: true, aVal: 88.1, bVal: 142.7, aEff: 0.27, bEff: 0.53, effLabel: 'FPS/W', aCv: 1.7, bCv: 1.3, aBackend: 'Vulkan', bBackend: 'Vulkan' },
  { presetId: 'RASTER-KNOT-1440P-GL', presetName: 'Tessellated Knot — 1440p Native (OpenGL)', moduleType: 'gaming', metricLabel: 'Average FPS', unit: 'FPS', higherIsBetter: true, aVal: 162.0, bVal: 238.0, aEff: 0.57, bEff: 1.03, effLabel: 'FPS/W', aCv: 1.9, bCv: 1.4, aBackend: 'OpenGL', bBackend: 'OpenGL' },
]

const simRuns: RunListItem[] = []

let simSeq = 0
let simHeat = 0
let simWorkloadActive = false
let simAbortFlag = false
let simTimer: ReturnType<typeof setInterval> | null = null
const simTelemetryHistory: TelemetrySample[] = []
const simTelemetryListeners = new Set<(s: TelemetrySample) => void>()
const simStateListeners = new Set<(s: OrchestratorState) => void>()
const simTokenListeners = new Set<(t: string) => void>()

let simOrchState: OrchestratorState = {
  phase: 'idle',
  runId: null,
  profileId: null,
  presetId: null,
  iteration: 0,
  totalIterations: 3,
  progressPct: 0,
  message: 'Ready to execute benchmark suite',
  dryRun: true,
  currentStep: 0,
  totalSteps: 0,
  latestTtftMs: null,
  latestDecodeTps: null,
  latestFps: null,
  latestFrameTimeMs: null,
  updatedAtUtc: new Date().toISOString(),
}

function makeSimSample(): TelemetrySample {
  simSeq += 1
  if (simWorkloadActive) simHeat = Math.min(1, simHeat + 0.08)
  else simHeat = Math.max(0, simHeat - 0.04)
  const wave = Math.sin(simSeq * 0.35)
  const gpuTempC = Number((41.5 + simHeat * 30.5 + wave * 0.8).toFixed(1))
  return {
    id: simSeq,
    runId: simOrchState.runId,
    elapsedMs: simSeq * 500,
    timestampUtc: new Date().toISOString(),
    provider: 'simulated',
    gpuTempC,
    hotspotTempC: Number((gpuTempC + 8.5 + simHeat * 9.5 + wave * 0.5).toFixed(1)),
    memTempC: Number((gpuTempC + 10.5).toFixed(1)),
    powerW: Number((34 + simHeat * 260 + wave * 4.2).toFixed(1)),
    coreClockMhz: Math.round(420 + simHeat * 2120 + wave * 16),
    memClockMhz: simWorkloadActive ? 2250 : 909,
    fanRpm: simHeat < 0.12 ? 0 : Math.round(920 + simHeat * 1150),
    fanPct: Number(Math.max(0, simHeat * 68).toFixed(1)),
    gpuUtilPct: Number((simWorkloadActive ? 95 + wave * 2.5 : 3 + Math.abs(wave) * 2).toFixed(1)),
    vramUsedMb: Math.round(1480 + simHeat * 8340),
    cpuTempC: Math.round(45 + simHeat * 18),
    cpuPowerW: Math.round(28 + simHeat * 34),
    cpuUtilPct: Number((12 + simHeat * 24 + Math.abs(wave) * 3).toFixed(1)),
    ramUsedGb: Number((13.4 + simHeat * 2.1).toFixed(1)),
    throttleFlags: 0,
  }
}

// Seed initial 36 samples so sparklines render smoothly immediately on load
for (let i = 0; i < 36; i++) {
  simTelemetryHistory.push(makeSimSample())
}

function ensureSimTelemetryLoop() {
  if (simTimer || typeof window === 'undefined') return
  simTimer = setInterval(() => {
    const sample = makeSimSample()
    simTelemetryHistory.push(sample)
    if (simTelemetryHistory.length > 120) simTelemetryHistory.shift()
    for (const cb of simTelemetryListeners) cb(sample)
  }, simSettings.pollingIntervalMs)
}

function emitSimState(next: Partial<OrchestratorState>) {
  simOrchState = {
    ...simOrchState,
    ...next,
    updatedAtUtc: new Date().toISOString(),
  }
  for (const cb of simStateListeners) cb({ ...simOrchState })
}

function backendLabelFor(vendor: string, fp8: boolean, isComfy: boolean): string {
  switch (vendor.toUpperCase()) {
    case 'NVIDIA':
      return isComfy ? (fp8 ? 'CUDA (Native FP8)' : 'CUDA (FP16/BF16)') : 'CUDA'
    case 'AMD':
      return isComfy ? (fp8 ? 'ROCm (Native FP8)' : 'ROCm (BF16 fallback)') : 'ROCm / Vulkan'
    case 'INTEL':
      return isComfy ? 'oneAPI / XPU / Vulkan' : 'oneAPI / Vulkan'
    case 'APPLE':
      return 'Metal / MLX'
    default:
      return 'Vulkan / DirectML'
  }
}

function buildSimComparison(baselineId: string, challengerId: string): ComparisonReport {
  const baselineProfile = simProfiles.find((p) => p.id === baselineId) ?? simProfiles[0]!
  const challengerProfile = simProfiles.find((p) => p.id === challengerId) ?? simProfiles[1]!

  const rows: PresetComparisonRow[] = []
  for (const preset of simPresets) {
    const aRuns = simRuns.filter(
      (r) => r.profileId === baselineId && r.presetId === preset.id && !r.isWarmup && r.status === 'completed' && r.primaryMetricValue != null
    )
    const bRuns = simRuns.filter(
      (r) => r.profileId === challengerId && r.presetId === preset.id && !r.isWarmup && r.status === 'completed' && r.primaryMetricValue != null
    )
    if (!aRuns.length || !bRuns.length) continue

    const aLatest = aRuns[0]!
    const bLatest = bRuns[0]!
    const aVal = aRuns.reduce((sum, r) => sum + (r.primaryMetricValue ?? 0), 0) / aRuns.length
    const bVal = bRuns.reduce((sum, r) => sum + (r.primaryMetricValue ?? 0), 0) / bRuns.length
    const aLows = aRuns.map((r) => r.low1pctFps).filter((v): v is number => v != null)
    const bLows = bRuns.map((r) => r.low1pctFps).filter((v): v is number => v != null)
    const baselineLow1pctFps =
      preset.moduleType === 'gaming' && aLows.length
        ? aLows.reduce((sum, v) => sum + v, 0) / aLows.length
        : null
    const challengerLow1pctFps =
      preset.moduleType === 'gaming' && bLows.length
        ? bLows.reduce((sum, v) => sum + v, 0) / bLows.length
        : null
    const aEff = aLatest.efficiencyValue ?? 0
    const bEff = bLatest.efficiencyValue ?? 0
    const aCv = aLatest.cvPct ?? 1.5
    const bCv = bLatest.cvPct ?? 1.5

    const meta = SIM_PAIRS.find((p) => p.presetId === preset.id)
    const higherIsBetter = meta ? meta.higherIsBetter : preset.moduleType !== 'comfyui'
    const metricLabel = meta?.metricLabel ?? (preset.moduleType === 'llm' ? 'Decode TPS' : preset.moduleType === 'comfyui' ? 'Wall Time' : 'Average FPS')
    const unit = meta?.unit ?? (preset.moduleType === 'llm' ? 'tok/s' : preset.moduleType === 'comfyui' ? 's' : 'FPS')
    const effLabel = meta?.effLabel ?? (preset.moduleType === 'llm' ? 'tok/s/W' : preset.moduleType === 'comfyui' ? 'img/Wh' : 'FPS/W')

    const absDelta = bVal - aVal
    const pctDelta = aVal ? ((bVal - aVal) / aVal) * 100 : 0
    const speedup = higherIsBetter ? (aVal > 0 ? bVal / aVal : 0) : (bVal > 0 ? aVal / bVal : 0)
    const effDeltaPct = aEff > 0 ? ((bEff - aEff) / aEff) * 100 : 0

    const aBackend =
      preset.moduleType === 'gaming'
        ? baselineProfile.gpuVendor.toUpperCase() === 'APPLE' ? 'Metal' : 'DX12 / Vulkan'
        : backendLabelFor(baselineProfile.gpuVendor, baselineProfile.gpuFp8Native, preset.moduleType === 'comfyui')
    const bBackend =
      preset.moduleType === 'gaming'
        ? challengerProfile.gpuVendor.toUpperCase() === 'APPLE' ? 'Metal' : 'DX12 / Vulkan'
        : backendLabelFor(challengerProfile.gpuVendor, challengerProfile.gpuFp8Native, preset.moduleType === 'comfyui')

    rows.push({
      presetId: preset.id,
      presetName: preset.presetName,
      moduleType: preset.moduleType,
      metricLabel,
      unit,
      higherIsBetter,
      baselineMedian: aVal,
      challengerMedian: bVal,
      baselineLow1pctFps,
      challengerLow1pctFps,
      absDelta,
      pctDelta,
      speedup,
      baselineEfficiency: aEff,
      challengerEfficiency: bEff,
      efficiencyLabel: effLabel,
      efficiencyDeltaPct: effDeltaPct,
      baselineCvPct: aCv,
      challengerCvPct: bCv,
      unstableFlag: aCv > 5 || bCv > 5,
      baselineBackend: aBackend,
      challengerBackend: bBackend,
    })
  }

  const fairnessWarnings = [
    'Backend asymmetry: Comparing different GPU ecosystems (CUDA / ROCm / oneAPI / Metal / Vulkan) reflects real runtime stacks — always cite exact backend tags.',
    'Upscaling separation: Keep native rendering strictly isolated from FSR/DLSS/XeSS/Frame Generation rows.',
    'Display topology normalization: Verify identical monitor resolution, refresh rate, and HDR state across both profiles.',
  ]
  if (baselineProfile.cpuName !== challengerProfile.cpuName) {
    fairnessWarnings.push(
      `Platform CPU mismatch: Baseline uses '${baselineProfile.cpuName}' while Comparison uses '${challengerProfile.cpuName}'. CPU-bound gaming and prompt preprocessing may skew.`
    )
  }
  if (baselineProfile.chipsetName !== challengerProfile.chipsetName) {
    fairnessWarnings.push(
      `Platform chipset mismatch: '${baselineProfile.chipsetName ?? 'Unspecified'}' vs '${challengerProfile.chipsetName ?? 'Unspecified'}'. PCIe generation and memory topology may differ.`
    )
  }
  if (
    baselineProfile.ramGb !== challengerProfile.ramGb ||
    baselineProfile.ramType !== challengerProfile.ramType ||
    baselineProfile.ramSpeedMts !== challengerProfile.ramSpeedMts
  ) {
    fairnessWarnings.push(
      `System RAM mismatch: ${baselineProfile.ramGb} GB ${baselineProfile.ramType ?? 'RAM'} @ ${baselineProfile.ramSpeedMts ?? '?'} MT/s vs ${challengerProfile.ramGb} GB ${challengerProfile.ramType ?? 'RAM'} @ ${challengerProfile.ramSpeedMts ?? '?'} MT/s.`
    )
  }
  if (baselineProfile.rebarEnabled !== challengerProfile.rebarEnabled) {
    fairnessWarnings.push(
      `Resizable BAR mismatch: Baseline=${baselineProfile.rebarEnabled ? 'Enabled' : 'Disabled'} vs Comparison=${challengerProfile.rebarEnabled ? 'Enabled' : 'Disabled'}.`
    )
  }
  if (baselineProfile.hagsEnabled !== challengerProfile.hagsEnabled) {
    fairnessWarnings.push(
      `HAGS mismatch: Baseline=${baselineProfile.hagsEnabled ? 'Enabled' : 'Disabled'} vs Comparison=${challengerProfile.hagsEnabled ? 'Enabled' : 'Disabled'}.`
    )
  }
  if (baselineProfile.osVersion !== challengerProfile.osVersion) {
    fairnessWarnings.push(
      `OS mismatch: '${baselineProfile.osVersion ?? 'Unspecified'}' vs '${challengerProfile.osVersion ?? 'Unspecified'}'.`
    )
  }
  if (baselineProfile.gpuFp8Native !== challengerProfile.gpuFp8Native) {
    fairnessWarnings.push(
      `Native FP8 asymmetry: Baseline native FP8=${baselineProfile.gpuFp8Native ? 'Yes' : 'No'} vs Comparison native FP8=${challengerProfile.gpuFp8Native ? 'Yes' : 'No'}.`
    )
  }

  const avg = (vals: number[]) => (vals.length ? vals.reduce((a, b) => a + b, 0) / vals.length : null)
  return {
    generatedAtUtc: new Date().toISOString(),
    baselineProfile,
    challengerProfile,
    rows,
    avgLlmSpeedup: avg(rows.filter((r) => r.moduleType === 'llm').map((r) => r.speedup)),
    avgComfySpeedup: avg(rows.filter((r) => r.moduleType === 'comfyui').map((r) => r.speedup)),
    avgGamingSpeedup: avg(rows.filter((r) => r.moduleType === 'gaming').map((r) => r.speedup)),
    avgEfficiencyDeltaPct: avg(rows.map((r) => r.efficiencyDeltaPct)),
    fairnessWarnings,
  }
}

function formatLocalEndpointCheck(url: string, serviceType: string): EndpointHealth {
  const isLocal = /^https?:\/\/(127\.0\.0\.1|localhost|\[::1\]|10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)/i.test(url.trim())
  if (!isLocal) {
    return {
      endpointUrl: url,
      serviceType,
      reachable: false,
      latencyMs: null,
      details: 'Blocked non-local host (loopback and private LAN endpoints only).',
      modelsOrStats: [],
    }
  }
  return {
    endpointUrl: url,
    serviceType,
    reachable: false,
    latencyMs: null,
    details: 'Browser preview mode — run inside Tauri desktop shell to probe local sockets.',
    modelsOrStats: [],
  }
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

function formatSimExport(report: ComparisonReport, format: ExportFormat): string {
  if (format === 'json') return JSON.stringify(report, null, 2)
  if (format === 'csv') {
    const header = 'preset_id,module,metric,baseline,comparison,pct_delta,speedup,eff_delta_pct,cv_baseline,cv_comparison'
    const lines = report.rows.map(
      (r) => `${r.presetId},${r.moduleType},${r.metricLabel},${r.baselineMedian},${r.challengerMedian},${r.pctDelta.toFixed(1)},${r.speedup.toFixed(2)},${r.efficiencyDeltaPct.toFixed(1)},${r.baselineCvPct},${r.challengerCvPct}`
    )
    return [header, ...lines].join('\n')
  }
  if (format === 'markdown') {
    const head = `# Tach — Profile Comparison Report\n\n- **Baseline:** ${report.baselineProfile.label}\n- **Comparison:** ${report.challengerProfile.label}\n\n| Preset | Module | Baseline | Comparison | Speedup | Eff Δ% | Stability |\n| --- | --- | ---: | ---: | ---: | ---: | --- |`
    const body = report.rows.map(
      (r) => `| \`${r.presetId}\` | ${r.moduleType} | ${r.baselineMedian.toFixed(2)} ${r.unit} | ${r.challengerMedian.toFixed(2)} ${r.unit} | **${r.speedup.toFixed(2)}x** | ${r.efficiencyDeltaPct >= 0 ? '+' : ''}${r.efficiencyDeltaPct.toFixed(1)}% | ${r.unstableFlag ? 'CV > 5%' : 'Stable'} |`
    )
    return [head, ...body].join('\n')
  }
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Tach — Profile Comparison Report</title></head><body><h1>Tach — Profile Comparison Report</h1><p>${report.baselineProfile.label} vs ${report.challengerProfile.label}</p><pre>${JSON.stringify(report.rows, null, 2)}</pre></body></html>`
}

// ============================================================================
// Public Bridge API
// ============================================================================

export const bridge = {
  async getElevationStatus(): Promise<ElevationStatus> {
    if (isTauriRuntime()) return invoke('get_elevation_status')
    return {
      platform: 'browser-preview',
      isWindows: false,
      isElevated: false,
      requiresElevation: false,
      message: 'Browser preview mode. On Windows 11, LibreHardwareMonitorLib and PresentMon ETW require Administrator elevation.',
    }
  },

  async requestAdminRelaunch(): Promise<RelaunchResult> {
    if (isTauriRuntime()) return invoke('request_admin_relaunch')
    throw new Error('UAC elevation relaunch is only available in the Windows 11 desktop build.')
  },

  async listProfiles(): Promise<HardwareProfile[]> {
    if (isTauriRuntime()) return invoke('list_profiles')
    return [...simProfiles]
  },

  async getHardwareCatalog(): Promise<HardwareCatalog> {
    if (isTauriRuntime()) return invoke('get_hardware_catalog')
    return SIM_CATALOG
  },

  async createProfile(input: CreateProfileInput): Promise<HardwareProfile> {
    if (isTauriRuntime()) return invoke('create_profile', { input })
    const created: HardwareProfile = {
      ...input,
      id: `profile-${Math.random().toString(36).slice(2, 10)}`,
      createdAt: new Date().toISOString(),
    }
    simProfiles.push(created)
    return created
  },

  async updateProfile(id: string, input: CreateProfileInput): Promise<HardwareProfile> {
    if (isTauriRuntime()) return invoke('update_profile', { id, input })
    const idx = simProfiles.findIndex((p) => p.id === id)
    if (idx === -1) throw new Error(`Hardware profile '${id}' not found.`)
    const updated: HardwareProfile = {
      ...input,
      id,
      createdAt: simProfiles[idx]!.createdAt,
    }
    simProfiles[idx] = updated
    return updated
  },

  async deleteProfile(id: string): Promise<void> {
    if (isTauriRuntime()) return invoke('delete_profile', { id })
    const refCount = simRuns.filter((r) => r.profileId === id).length
    if (refCount > 0) {
      throw new Error(`Cannot delete profile '${id}' because ${refCount} benchmark run(s) reference it.`)
    }
    const idx = simProfiles.findIndex((p) => p.id === id)
    if (idx === -1) throw new Error(`Hardware profile '${id}' not found.`)
    simProfiles.splice(idx, 1)
  },

  async listPresets(): Promise<SuitePreset[]> {
    if (isTauriRuntime()) return invoke('list_presets')
    return [...simPresets]
  },

  async updatePresetConfig(presetId: string, configJson: string): Promise<SuitePreset> {
    if (isTauriRuntime()) return invoke('update_preset_config', { presetId, configJson })
    const target = simPresets.find((p) => p.id === presetId)
    if (!target) throw new Error(`Preset '${presetId}' not found.`)
    if (target.isLocked) throw new Error(`Preset '${presetId}' is locked because baseline runs reference it.`)
    JSON.parse(configJson)
    target.configJson = configJson
    target.schemaVersion += 1
    return { ...target }
  },

  async createPreset(moduleType: ModuleType, presetName: string, configJson: string): Promise<SuitePreset> {
    if (isTauriRuntime()) return invoke('create_preset', { moduleType, presetName, configJson })
    const trimmed = presetName.trim()
    if (!trimmed) throw new Error('Benchmark name cannot be empty.')
    JSON.parse(configJson)
    const prefix = moduleType === 'llm' ? 'LLM' : moduleType === 'comfyui' ? 'IMG' : 'GAME'
    const slug = trimmed.replace(/[^a-zA-Z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 24)
    const shortId = Math.random().toString(36).slice(2, 8)
    const created: SuitePreset = {
      id: slug ? `${prefix}-${slug}-${shortId}` : `${prefix}-${shortId}`,
      moduleType,
      presetName: trimmed,
      configJson,
      isLocked: false,
      isArchived: false,
      schemaVersion: 1,
    }
    simPresets.push(created)
    return { ...created }
  },

  async renamePreset(presetId: string, presetName: string): Promise<SuitePreset> {
    if (isTauriRuntime()) return invoke('rename_preset', { presetId, presetName })
    const trimmed = presetName.trim()
    if (!trimmed) throw new Error('Benchmark name cannot be empty.')
    const target = simPresets.find((p) => p.id === presetId)
    if (!target) throw new Error(`Preset '${presetId}' not found.`)
    target.presetName = trimmed
    return { ...target }
  },

  async setPresetArchived(presetId: string, archived: boolean): Promise<SuitePreset> {
    if (isTauriRuntime()) return invoke('set_preset_archived', { presetId, archived })
    const target = simPresets.find((p) => p.id === presetId)
    if (!target) throw new Error(`Preset '${presetId}' not found.`)
    target.isArchived = archived
    return { ...target }
  },

  async deletePreset(presetId: string): Promise<void> {
    if (isTauriRuntime()) return invoke('delete_preset', { presetId })
    const refCount = simRuns.filter((r) => r.presetId === presetId).length
    if (refCount > 0) {
      throw new Error(`Cannot remove '${presetId}' because ${refCount} recorded run(s) reference it. Archive it instead.`)
    }
    const idx = simPresets.findIndex((p) => p.id === presetId)
    if (idx === -1) throw new Error(`Preset '${presetId}' not found.`)
    simPresets.splice(idx, 1)
  },

  async listRuns(): Promise<RunListItem[]> {
    if (isTauriRuntime()) return invoke('list_runs')
    return [...simRuns]
  },

  async deleteRun(runId: string): Promise<void> {
    if (isTauriRuntime()) return invoke('delete_run', { runId })
    const idx = simRuns.findIndex((r) => r.id === runId)
    if (idx === -1) throw new Error(`Run '${runId}' not found.`)
    const presetId = simRuns[idx]!.presetId
    simRuns.splice(idx, 1)
    const hasRemaining = simRuns.some((r) => r.presetId === presetId && !r.isWarmup && r.status === 'completed')
    if (!hasRemaining) {
      const preset = simPresets.find((p) => p.id === presetId)
      if (preset) preset.isLocked = false
    }
  },

  async getRunDetail(runId: string): Promise<RunDetail> {
    if (isTauriRuntime()) return invoke('get_run_detail', { runId })
    const item = simRuns.find((r) => r.id === runId) ?? simRuns[0]!
    const profile = simProfiles.find((p) => p.id === item.profileId) ?? simProfiles[0]!
    const preset = simPresets.find((p) => p.id === item.presetId) ?? simPresets[0]!
    return {
      run: {
        id: item.id,
        profileId: item.profileId,
        presetId: item.presetId,
        status: item.status,
        isWarmup: item.isWarmup,
        iterationIndex: item.iterationIndex,
        startedAtUtc: item.startedAtUtc,
        endedAtUtc: item.endedAtUtc,
        idlePowerW: item.profileId.includes('4080') ? 24 : 38,
        idleTempC: 41.5,
        errorMessage: item.errorMessage,
      },
      profile,
      preset,
      llmSamples: item.moduleType === 'llm' ? [{
        id: 1,
        runId: item.id,
        endpointType: 'ollama',
        modelName: 'gemma-4-12b-unified',
        quantLabel: 'UD-Q4_K_XL',
        backendTag: item.profileId.includes('4080') ? 'CUDA' : 'ROCm',
        promptTokens: 400,
        outputTokens: 256,
        ttftMs: item.profileId.includes('4080') ? 84.2 : 196.4,
        tpotMeanMs: 1000 / (item.primaryMetricValue ?? 50),
        tpotP95Ms: (1000 / (item.primaryMetricValue ?? 50)) * 1.18,
        prefillTps: (item.primaryMetricValue ?? 50) * 8.4,
        decodeTps: item.primaryMetricValue ?? 50,
        coldLoadMs: 1840,
        totalMs: 4200,
        peakVramMb: 9840,
        ramSpilloverFlag: false,
        outputSha256: 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855',
      }] : [],
      comfyuiSamples: item.moduleType === 'comfyui' ? [{
        id: 1,
        runId: item.id,
        endpointUrl: 'http://127.0.0.1:8188',
        promptId: `demo-${item.presetId}`,
        workflowHash: 'sha256:9f86d081884c7d65',
        resolution: '1024x1024',
        batchSize: 1,
        steps: 8,
        cfg: 2.0,
        sampler: 'Euler',
        seed: 104729,
        wallTimeS: item.primaryMetricValue ?? 9.8,
        samplingTimeS: (item.primaryMetricValue ?? 9.8) * 0.88,
        avgSPerIt: ((item.primaryMetricValue ?? 9.8) * 0.88) / 8,
        coldLoadS: 3.1,
        peakVramMb: 11850,
        energyWh: item.efficiencyValue ? 1 / item.efficiencyValue : 0.72,
        ssimScore: item.profileId.includes('4080') ? 0.946 : 1.0,
        artifactPath: null,
      }] : [],
      gamingCaptures: item.moduleType === 'gaming' ? [{
        id: 1,
        runId: item.id,
        gameTitle: item.presetName,
        api: item.presetId.includes('VK') ? 'Vulkan' : item.presetId.includes('GL') ? 'OpenGL' : 'DirectX 12',
        resolution: item.presetId.includes('4K') ? '3840x2160' : item.presetId.includes('1080P') ? '1920x1080' : '2560x1440',
        presetLabel: item.presetId.includes('4K') ? 'Ultra' : 'High',
        upscalerMode: item.presetId.includes('FSR') ? 'FSR1 (EASU+RCAS) · 67%' : 'Native (100%)',
        rtEnabled: false,
        captureMode: 'automated',
        durationS: 20,
        frameCount: Math.round((item.primaryMetricValue ?? 60) * 20),
        avgFps: item.primaryMetricValue ?? 60,
        low1pctFps: item.low1pctFps ?? (item.primaryMetricValue ?? 60) * 0.78,
        low01pctFps: (item.primaryMetricValue ?? 60) * 0.64,
        p50Ms: 1000 / (item.primaryMetricValue ?? 60),
        p95Ms: 1000 / ((item.primaryMetricValue ?? 60) * 0.88),
        p99Ms: 1000 / ((item.primaryMetricValue ?? 60) * 0.78),
        p999Ms: 1000 / ((item.primaryMetricValue ?? 60) * 0.64),
        gpuBusyPct: 96.2,
        stutterCount: item.profileId.includes('4080') ? 0 : 1,
        avgPowerW: item.profileId.includes('4080') ? 270 : 325,
        fpsPerWatt: item.efficiencyValue ?? 0.38,
        rawCsvPath: `artifacts/${item.id}/presentmon_capture.csv`,
        sceneId: item.presetId.includes('KNOT') ? 'geometry_knot' : item.presetId.includes('PBR') ? 'pbr_grid' : item.presetId.includes('VOLUMETRIC') ? 'shader_tunnel' : 'fur_torus',
        adapterName: 'Simulated Native GPU',
        renderResolution: item.presetId.includes('FSR') ? '2572x1448' : item.presetId.includes('4K') ? '3840x2160' : item.presetId.includes('1080P') ? '1920x1080' : '2560x1440',
        msaaSamples: item.presetId.includes('FSR') || item.presetId.includes('DX12') ? 1 : 4,
        vsyncEnabled: false,
      }] : [],
      telemetrySamples: simTelemetryHistory.slice(-24),
    }
  },

  async getTelemetrySnapshot(): Promise<TelemetrySample[]> {
    if (isTauriRuntime()) return invoke('get_telemetry_snapshot')
    return [...simTelemetryHistory]
  },

  async getOrchestratorState(): Promise<OrchestratorState> {
    if (isTauriRuntime()) return invoke('get_orchestrator_state')
    return { ...simOrchState }
  },

  async startRun(profileId: string, presetId: string, dryRun: boolean): Promise<OrchestratorState> {
    if (isTauriRuntime()) return invoke('start_run', { profileId, presetId, dryRun })
    simAbortFlag = false
    const preset = simPresets.find((p) => p.id === presetId) ?? simPresets[0]!
    // ComfyUI caches node outputs internally unless a seed parameter is randomized.
    const totalIterations =
      preset.moduleType === 'comfyui' && !presetHasRandomSeeds(preset.configJson)
        ? 1
        : simSettings.measuredIterations
    emitSimState({
      phase: 'preflight',
      runId: `sim-${Date.now()}`,
      profileId,
      presetId,
      iteration: 0,
      totalIterations,
      progressPct: 6,
      message: `Preflight checks for ${preset.id}…`,
      dryRun,
      currentStep: 0,
      totalSteps: 12,
      latestTtftMs: null,
      latestDecodeTps: null,
      latestFps: null,
      latestFrameTimeMs: null,
    })

    void (async () => {
      await sleep(380)
      if (simAbortFlag) return emitSimState({ phase: 'aborted', message: 'Run aborted by user.' })
      emitSimState({ phase: 'idle_baseline', progressPct: 16, message: 'Capturing simulated idle thermal/power baseline…' })
      await sleep(420)
      if (simAbortFlag) return emitSimState({ phase: 'aborted', message: 'Run aborted by user.' })
      simWorkloadActive = true
      emitSimState({ phase: 'warmup_run', progressPct: 28, message: 'Executing warmup pass (discarded from statistics)…' })
      await sleep(500)
      simWorkloadActive = false
      if (simAbortFlag) return emitSimState({ phase: 'aborted', message: 'Run aborted by user.' })

      const is4080 = profileId.includes('4080')
      const tokens = [
        `[${preset.id}] `, 'Locking ', 'seed=42, ', 'temp=0.0. ', 'Streaming ', 'prefill ',
        'complete. ', 'Evaluating ', 'steady-state ', 'decode ', 'bandwidth ', 'and ',
        'electro-thermal ', 'efficiency.\n',
      ]
      for (let iter = 1; iter <= totalIterations; iter++) {
        emitSimState({
          phase: 'cooldown_gate',
          iteration: iter,
          progressPct: 30 + ((iter - 1) / totalIterations) * 58,
          message: `Cooldown gate before iteration ${iter}/${totalIterations} (target <= ${simSettings.cooldownTargetC}°C)…`,
        })
        await sleep(320)
        if (simAbortFlag) return emitSimState({ phase: 'aborted', message: 'Run aborted by user.' })

        simWorkloadActive = true
        emitSimState({
          phase: 'measured_run',
          iteration: iter,
          message: `Measured iteration ${iter}/${totalIterations} — ${preset.presetName}…`,
        })
        if (preset.moduleType === 'gaming') {
          const baseFps = is4080 ? 168.4 : 118.2
          for (let i = 0; i < 6; i++) {
            if (simAbortFlag) {
              simWorkloadActive = false
              return emitSimState({ phase: 'aborted', message: 'Run aborted by user.' })
            }
            await sleep(80)
            const fps = baseFps * (0.97 + i * 0.01) * (1 + (iter - 2) * 0.01)
            const ft = 1000 / fps
            for (const cb of simTokenListeners) {
              cb(`[measuring] ${fps.toFixed(1)} FPS | ${ft.toFixed(2)} ms\n`)
            }
            emitSimState({
              currentStep: i + 1,
              totalSteps: 6,
              latestFps: fps,
              latestFrameTimeMs: ft,
            })
          }
        } else {
          for (let i = 0; i < tokens.length; i++) {
            if (simAbortFlag) {
              simWorkloadActive = false
              return emitSimState({ phase: 'aborted', message: 'Run aborted by user.' })
            }
            await sleep(55)
            for (const cb of simTokenListeners) cb(tokens[i]!)
            emitSimState({
              currentStep: i + 1,
              totalSteps: tokens.length,
              latestTtftMs: is4080 ? 82.4 : 194.2,
              latestDecodeTps: (is4080 ? 82.1 : 44.8) * (1 + (iter - 2) * 0.01),
            })
          }
        }
        simWorkloadActive = false
      }

      emitSimState({ phase: 'finalize', progressPct: 95, message: 'Computing medians, CV%, and flushing SQLite WAL transactions…' })
      await sleep(300)

      const profile = simProfiles.find((p) => p.id === profileId)
      const scale = profile?.gpuMemoryBandwidthGbps ? Math.max(0.55, Math.min(2.4, profile.gpuMemoryBandwidthGbps / 576)) : 1
      const refMeta = SIM_PAIRS.find((p) => p.presetId === preset.id)
      const baseVal = refMeta ? refMeta.aVal : preset.moduleType === 'llm' ? 48 : preset.moduleType === 'comfyui' ? 14 : 75
      const primaryMetricValue =
        preset.moduleType === 'comfyui'
          ? Number(Math.max(2.1, baseVal / scale).toFixed(2))
          : Number((baseVal * scale).toFixed(1))
      const tdp = profile?.gpuTdpW && profile.gpuTdpW > 0 ? profile.gpuTdpW : 250
      const efficiencyValue =
        preset.moduleType === 'comfyui'
          ? Number((1 / Math.max(0.18, (primaryMetricValue * tdp) / 3600)).toFixed(2))
          : Number((primaryMetricValue / tdp).toFixed(3))
      const completedAt = new Date().toISOString()

      simRuns.unshift({
        id: `sim-live-${Date.now()}`,
        profileId,
        profileLabel: profile?.label ?? profileId,
        presetId: preset.id,
        presetName: preset.presetName,
        moduleType: preset.moduleType,
        status: 'completed',
        isWarmup: false,
        iterationIndex: totalIterations,
        startedAtUtc: completedAt,
        endedAtUtc: completedAt,
        primaryMetricLabel: refMeta?.metricLabel ?? (preset.moduleType === 'llm' ? 'Decode TPS' : preset.moduleType === 'comfyui' ? 'Wall Time' : 'Average FPS'),
        primaryMetricValue,
        low1pctFps: preset.moduleType === 'gaming' ? Number((primaryMetricValue * 0.78).toFixed(1)) : null,
        efficiencyLabel: refMeta?.effLabel ?? (preset.moduleType === 'llm' ? 'tok/s/W' : preset.moduleType === 'comfyui' ? 'img/Wh' : 'FPS/W'),
        efficiencyValue,
        cvPct: 1.4,
        errorMessage: null,
      })

      emitSimState({
        phase: 'complete',
        progressPct: 100,
        message: `Completed ${totalIterations} measured iteration(s) for ${preset.id} (simulated dry-run).`,
      })
    })()

    return { ...simOrchState }
  },

  async abortRun(): Promise<OrchestratorState> {
    if (isTauriRuntime()) return invoke('abort_run')
    simAbortFlag = true
    simWorkloadActive = false
    emitSimState({ phase: 'aborted', message: 'Run abort requested by user.' })
    return { ...simOrchState }
  },

  async checkEndpoints(): Promise<EndpointHealth[]> {
    if (isTauriRuntime()) return invoke('check_endpoints')
    return [
      formatLocalEndpointCheck(simSettings.ollamaEndpoint, 'ollama'),
      formatLocalEndpointCheck(simSettings.openaiEndpoint, 'openai'),
      formatLocalEndpointCheck(simSettings.comfyuiEndpoint, 'comfyui'),
    ]
  },

  async testSingleEndpoint(url: string, serviceType: string): Promise<EndpointHealth> {
    if (isTauriRuntime()) return invoke('test_single_endpoint', { url, serviceType })
    return formatLocalEndpointCheck(url, serviceType)
  },

  async pullOllamaModel(endpointUrl: string, modelName: string): Promise<string> {
    if (isTauriRuntime()) return invoke('pull_ollama_model', { endpointUrl, modelName })
    throw new Error('Pulling Ollama models requires the Tauri desktop app.')
  },

  async onOllamaPullProgress(handler: (progress: OllamaPullProgress) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<OllamaPullProgress>('ollama:pull_progress', (event) => handler(event.payload))
    }
    return () => {}
  },

  async validateComfyUiWorkflows(
    endpointUrl: string,
    workflows: ComfyWorkflowCheckInput[]
  ): Promise<ComfyWorkflowValidation[]> {
    if (isTauriRuntime()) return invoke('validate_comfyui_workflows_cmd', { endpointUrl, workflows })
    return workflows.map((w) => {
      const trimmed = w.workflowJson.trim()
      if (!trimmed || trimmed === '{}') {
        return {
          id: w.id,
          status: 'no_workflow',
          missingModels: [],
          missingNodes: [],
          details: 'No ComfyUI workflow JSON attached yet.',
        }
      }
      return {
        id: w.id,
        status: 'unreachable',
        missingModels: [],
        missingNodes: [],
        details: 'Browser preview mode — run inside Tauri desktop shell to validate against ComfyUI /object_info.',
      }
    })
  },
  async uploadComfyUiImage(
    endpointUrl: string,
    filename: string,
    bytes: number[]
  ): Promise<string> {
    if (isTauriRuntime()) {
      return invoke('upload_comfyui_image_cmd', { endpointUrl, filename, bytes })
    }
    return filename
  },

  async importPresentMonCsv(input: ImportPresentMonInput): Promise<GamingCapture> {
    if (isTauriRuntime()) return invoke('import_presentmon_csv', { ...input })
    const target = simPresets.find((p) => p.id === input.presetId)
    if (target && isNativeRasterPreset(target.configJson)) {
      throw new Error(
        `Preset '${input.presetId}' is a native rasterization benchmark and cannot receive external PresentMon CSV imports. Select or create an import-only preset instead.`
      )
    }
    const lines = input.csvContent.trim().split(/\r?\n/).slice(1).filter(Boolean)
    const fts: number[] = []
    for (const line of lines) {
      const cols = line.split(',').map((s) => Number(s.trim()))
      const ft = cols.find((v) => Number.isFinite(v) && v > 0 && v < 1000)
      if (ft) fts.push(ft)
    }
    const valid = fts.length ? fts : [12.5, 12.8, 12.1, 14.0]
    const totalMs = valid.reduce((a, b) => a + b, 0)
    const avgFps = valid.length / (totalMs / 1000)
    const sorted = [...valid].sort((a, b) => a - b)
    const p = (q: number) => sorted[Math.min(sorted.length - 1, Math.floor((q / 100) * sorted.length))] ?? 16
    const p50 = p(50)
    const p99 = p(99)
    const p999 = p(99.9)
    const capture: GamingCapture = {
      id: simRuns.length + 1,
      runId: `sim-import-${Date.now()}`,
      gameTitle: input.gameTitle,
      api: input.api,
      resolution: input.resolution,
      presetLabel: input.presetLabel,
      upscalerMode: input.upscalerMode,
      rtEnabled: input.rtEnabled,
      captureMode: 'imported',
      durationS: totalMs / 1000,
      frameCount: valid.length,
      avgFps,
      low1pctFps: 1000 / p99,
      low01pctFps: 1000 / p999,
      p50Ms: p50,
      p95Ms: p(95),
      p99Ms: p99,
      p999Ms: p999,
      gpuBusyPct: 95.4,
      stutterCount: valid.filter((ft) => ft > p50 * 2 || ft > 33.3).length,
      avgPowerW: input.avgPowerW,
      fpsPerWatt: input.avgPowerW > 0 ? avgFps / input.avgPowerW : 0,
      rawCsvPath: `browser-import/${input.presetId}.csv`,
      sceneId: null,
      adapterName: null,
      renderResolution: input.resolution,
      msaaSamples: null,
      vsyncEnabled: null,
    }
    simRuns.unshift({
      id: capture.runId,
      profileId: input.profileId,
      profileLabel: simProfiles.find((p) => p.id === input.profileId)?.label ?? input.profileId,
      presetId: input.presetId,
      presetName: input.gameTitle,
      moduleType: 'gaming',
      status: 'completed',
      isWarmup: false,
      iterationIndex: 1,
      startedAtUtc: new Date().toISOString(),
      endedAtUtc: new Date().toISOString(),
      primaryMetricLabel: 'Average FPS',
      primaryMetricValue: avgFps,
      low1pctFps: capture.low1pctFps,
      efficiencyLabel: 'FPS/W',
      efficiencyValue: capture.fpsPerWatt,
      cvPct: 1.5,
      errorMessage: null,
    })
    return capture
  },

  async probeNativeGraphicsBackends(forceRefresh = false): Promise<NativeGraphicsProbeReport> {
    if (isTauriRuntime()) return invoke('probe_native_graphics_backends', { forceRefresh })
    return {
      platform: 'browser-preview',
      recommendedApi: 'vulkan',
      backends: [
        {
          api: 'vulkan',
          displayName: 'Vulkan',
          available: true,
          adapterName: 'Simulated Vulkan GPU (browser preview)',
          deviceType: 'Discrete GPU',
          driver: 'sim',
          driverInfo: 'Run in Tach desktop shell to probe native drivers',
          supportsTimestamps: true,
          maxTextureDim: 16384,
        },
        {
          api: 'dx12',
          displayName: 'DirectX 12',
          available: false,
          adapterName: null,
          deviceType: null,
          driver: null,
          driverInfo: 'Windows 10/11 desktop only',
          supportsTimestamps: false,
          maxTextureDim: 0,
        },
        {
          api: 'opengl',
          displayName: 'OpenGL',
          available: true,
          adapterName: 'Simulated OpenGL GPU (browser preview)',
          deviceType: 'Discrete GPU',
          driver: 'sim',
          driverInfo: 'Run in Tach desktop shell to probe native drivers',
          supportsTimestamps: false,
          maxTextureDim: 8192,
        },
        {
          api: 'metal',
          displayName: 'Metal',
          available: false,
          adapterName: null,
          deviceType: null,
          driver: null,
          driverInfo: 'macOS desktop only',
          supportsTimestamps: false,
          maxTextureDim: 0,
        },
      ],
    }
  },

  async getComparisonReport(baselineId: string, challengerId: string): Promise<ComparisonReport> {
    if (isTauriRuntime()) return invoke('get_comparison_report', { baselineId, challengerId })
    return buildSimComparison(baselineId, challengerId)
  },

  async exportReport(baselineId: string, challengerId: string, format: ExportFormat): Promise<string> {
    if (isTauriRuntime()) return invoke('export_report', { baselineId, challengerId, format })
    return formatSimExport(buildSimComparison(baselineId, challengerId), format)
  },

  async detectSystemInfo(): Promise<DetectedSystemInfo> {
    if (isTauriRuntime()) return invoke('detect_system_info')
    return {
      gpuVendor: null,
      gpuName: null,
      vramMb: null,
      driverVersion: null,
      cpuVendor: null,
      cpuName: null,
      cpuCores: null,
      cpuThreads: null,
      motherboardModel: null,
      biosVersion: null,
      ramGb: null,
      ramType: null,
      ramSpeedMts: null,
      ramChannels: null,
      ramEcc: null,
      storageSpec: null,
      osVersion: null,
      powerPlan: null,
      hagsEnabled: null,
      vbios: null,
      rebarEnabled: null,
      gpuTdpW: null,
      gpuPcieInterface: null,
      displays: [],
    }
  },

  async detectDisplays(): Promise<DetectedDisplay[]> {
    if (isTauriRuntime()) return invoke('detect_displays')
    return []
  },

  async seedDemoData(): Promise<number> {
    if (isTauriRuntime()) return invoke('seed_demo_data')
    return simRuns.length
  },

  async getSettings(): Promise<AppSettings> {
    if (isTauriRuntime()) return invoke('get_settings')
    return { ...simSettings }
  },

  async saveSettings(settings: AppSettings): Promise<AppSettings> {
    if (isTauriRuntime()) return invoke('save_settings', { settings })
    simSettings = { ...settings }
    return { ...simSettings }
  },

  async listPreswapSteps(): Promise<PreswapStep[]> {
    if (isTauriRuntime()) return invoke('list_preswap_steps')
    return simChecklist.map((s) => ({ ...s }))
  },

  async togglePreswapStep(id: number, completed: boolean): Promise<PreswapStep[]> {
    if (isTauriRuntime()) return invoke('toggle_preswap_step', { id, completed })
    simChecklist = simChecklist.map((s) => (s.id === id ? { ...s, completed } : s))
    return simChecklist.map((s) => ({ ...s }))
  },

  async getDbDiagnostics(): Promise<DbDiagnostics> {
    if (isTauriRuntime()) return invoke('get_db_diagnostics')
    return {
      dbPath: 'browser-memory://benchmark_studio.db',
      journalMode: 'WAL (simulated)',
      profilesCount: simProfiles.length,
      presetsCount: simPresets.length,
      runsCount: simRuns.length,
      telemetryCount: simTelemetryHistory.length,
      artifactsDir: 'browser-memory://artifacts/',
      catalogCounts: {
        gpus: SIM_CATALOG.gpus.length,
        cpus: SIM_CATALOG.cpus.length,
        chipsets: SIM_CATALOG.chipsets.length,
        memoryKits: SIM_CATALOG.memoryKits.length,
        platformOptions:
          SIM_CATALOG.platformOptions.storage.length +
          SIM_CATALOG.platformOptions.psus.length +
          SIM_CATALOG.platformOptions.displays.length +
          SIM_CATALOG.platformOptions.osConfigs.length +
          SIM_CATALOG.platformOptions.coolingOptions.length,
      },
    }
  },

  async openExternalUrl(url: string): Promise<void> {
    if (isTauriRuntime()) return invoke('open_external_url', { url })
    if (typeof window !== 'undefined') {
      window.open(url, '_blank', 'noopener,noreferrer')
    }
  },

  async downloadLatestTool(tool: 'presentmon' | 'lhm'): Promise<ToolDownloadResult> {
    if (isTauriRuntime()) return invoke('download_latest_tool', { tool })
    return {
      tool,
      version: 'sim-latest',
      exePath:
        tool === 'presentmon'
          ? 'C:\\Tools\\PresentMon\\PresentMon.exe'
          : 'C:\\Tools\\LibreHardwareMonitor\\LibreHardwareMonitor.exe',
      message:
        tool === 'presentmon'
          ? 'Simulated PresentMon download (run inside Tach desktop app to download).'
          : 'Simulated LibreHardwareMonitor download (run inside Tach desktop app to download).',
    }
  },

  async detectLocalEndpoints(): Promise<EndpointHealth[]> {
    if (isTauriRuntime()) return invoke('detect_local_endpoints')
    return [
      {
        endpointUrl: 'http://127.0.0.1:11434',
        serviceType: 'ollama',
        reachable: false,
        latencyMs: null,
        details: 'Browser simulation mode',
        modelsOrStats: [],
      },
      {
        endpointUrl: 'http://127.0.0.1:8188',
        serviceType: 'comfyui',
        reachable: false,
        latencyMs: null,
        details: 'Browser simulation mode',
        modelsOrStats: [],
      },
    ]
  },

  async getToolPaths(): Promise<ToolPaths> {
    if (isTauriRuntime()) return invoke('get_tool_paths')
    return { lhmExePath: null, presentmonExePath: null }
  },

  async launchLhm(): Promise<string> {
    if (isTauriRuntime()) return invoke('launch_lhm')
    return 'Simulated LibreHardwareMonitor launch (run inside Tach desktop app).'
  },

  async pollTelemetryNow(): Promise<TelemetrySample | null> {
    if (isTauriRuntime()) return invoke('poll_telemetry_now')
    return simTelemetryHistory.length ? simTelemetryHistory[simTelemetryHistory.length - 1]! : null
  },

  async readArtifactPreview(path: string): Promise<ArtifactPreviewPayload> {
    if (isTauriRuntime()) return invoke('read_artifact_preview', { path })
    const filename = path.split(/[/\\]/).pop() || 'artifact'
    const lower = filename.toLowerCase()
    if (lower.endsWith('.csv') || lower.endsWith('.txt') || lower.endsWith('.json')) {
      return {
        kind: 'text',
        mimeType: lower.endsWith('.csv') ? 'text/csv' : 'text/plain',
        filename,
        dataUrl: null,
        textContent: `Preview unavailable in browser mode.\nArtifact path: ${path}`,
      }
    }
    if (/\.(png|jpe?g|webp|gif|bmp)$/.test(lower)) {
      return {
        kind: 'image',
        mimeType: 'image/png',
        filename,
        dataUrl: null,
        textContent: null,
      }
    }
    if (/\.(mp4|webm)$/.test(lower)) {
      return {
        kind: 'video',
        mimeType: lower.endsWith('.webm') ? 'video/webm' : 'video/mp4',
        filename,
        dataUrl: null,
        textContent: null,
      }
    }
    return {
      kind: 'binary',
      mimeType: 'application/octet-stream',
      filename,
      dataUrl: null,
      textContent: null,
    }
  },

  async onTelemetrySample(handler: (s: TelemetrySample) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<TelemetrySample>('telemetry:sample', (event) => handler(event.payload))
    }
    ensureSimTelemetryLoop()
    simTelemetryListeners.add(handler)
    return () => {
      simTelemetryListeners.delete(handler)
    }
  },

  async onRunState(handler: (s: OrchestratorState) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<OrchestratorState>('run:state', (event) => handler(event.payload))
    }
    simStateListeners.add(handler)
    return () => {
      simStateListeners.delete(handler)
    }
  },

  async onRunToken(handler: (tok: string) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<string>('run:token', (event) => handler(event.payload))
    }
    simTokenListeners.add(handler)
    return () => {
      simTokenListeners.delete(handler)
    }
  },

  async onThermalAlert(handler: (alert: ThermalAlertEvent) => void): Promise<UnlistenFn> {
    if (isTauriRuntime()) {
      return listen<ThermalAlertEvent>('run:thermal_alert', (event) => handler(event.payload))
    }
    return () => {}
  },
}
