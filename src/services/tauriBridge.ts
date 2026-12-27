import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import hardwareCatalogJson from '../../shared/hardware-catalog.json'
import type {
  AppSettings,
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
    id: 'LLM-Short-QA',
    moduleType: 'llm',
    presetName: 'Short QA — Baseline Latency',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      category: 'Baseline Latency',
      targetInputTokens: 100,
      maxTokens: 256,
      temperature: 0.0,
      seed: 42,
      numCtx: 2048,
      modelMatrixId: 'LLM-Fast-Dense',
      modelName: 'gemma-4-12b-unified',
      quantLabel: 'UD-Q4_K_XL',
      endpointType: 'ollama',
      prompt: 'Explain in concise technical bullet points how PCIe 4.0 x16 bandwidth interacts with VRAM capacity.',
    }, null, 2),
  },
  {
    id: 'LLM-Code-Gen',
    moduleType: 'llm',
    presetName: 'Code Gen — Synthetic Throughput',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      category: 'Synthetic Throughput',
      targetInputTokens: 400,
      maxTokens: 768,
      temperature: 0.0,
      seed: 42,
      numCtx: 4096,
      modelMatrixId: 'LLM-MoE-Primary',
      modelName: 'gemma-4-26b-a4b-moe',
      quantLabel: 'UD-Q4_K_XL',
      endpointType: 'ollama',
      prompt: 'Write a complete Rust module implementing a lock-free ring buffer with unit tests.',
    }, null, 2),
  },
  {
    id: 'LLM-RAG-Med',
    moduleType: 'llm',
    presetName: 'RAG Medium — Prefill Stress (4K)',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      category: 'Prefill Stress (4K)',
      targetInputTokens: 2048,
      maxTokens: 256,
      temperature: 0.0,
      seed: 42,
      numCtx: 4096,
      modelMatrixId: 'LLM-MoE-Primary',
      modelName: 'gemma-4-26b-a4b-moe',
      quantLabel: 'UD-Q4_K_XL',
      endpointType: 'openai',
      prompt: 'Summarize architectural trade-offs across the hardware telemetry specification excerpts.',
    }, null, 2),
  },
  {
    id: 'LLM-RAG-Long',
    moduleType: 'llm',
    presetName: 'RAG Long — Context Scaling (8K)',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      category: 'Context Scaling (8K)',
      targetInputTokens: 8192,
      maxTokens: 256,
      temperature: 0.0,
      seed: 42,
      numCtx: 8192,
      modelMatrixId: 'LLM-MoE-Large',
      modelName: 'qwen4-35b-a3b',
      quantLabel: 'UD-Q4_K_XL',
      endpointType: 'openai',
      prompt: 'Analyze the 8K-token benchmark trace excerpt and identify KV-cache eviction events.',
    }, null, 2),
  },
  {
    id: 'LLM-Reasoning',
    moduleType: 'llm',
    presetName: 'Reasoning — Power/Thermal Soak',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      category: 'Power/Thermal Soak',
      targetInputTokens: 300,
      maxTokens: 1024,
      temperature: 0.0,
      seed: 42,
      numCtx: 4096,
      modelMatrixId: 'LLM-Dense-Ceiling',
      modelName: 'qwen-3.8-27b-dense',
      quantLabel: 'UD-Q4_K_M',
      endpointType: 'ollama',
      prompt: 'Derive the electro-thermal energy budget of sustained decode loops comparing GDDR6 vs GDDR6X.',
    }, null, 2),
  },
  {
    id: 'IMG-ZImage-Turbo-Speed',
    moduleType: 'comfyui',
    presetName: 'Z-Image Turbo (6B INT8)',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      baseModel: 'Z-Image Turbo (6B, Apache 2.0)',
      precision: 'INT8',
      vramEstimateGb: 6.2,
      resolution: '1024x1024',
      steps: 8,
      cfg: 1.0,
      sampler: 'Euler',
      scheduler: 'Normal',
      seed: 104729,
      batchSize: 1,
      intent: 'High-speed low-step latency and images/minute baseline.',
    }, null, 2),
  },
  {
    id: 'IMG-FLUX3-Klein-Gen',
    moduleType: 'comfyui',
    presetName: 'FLUX 3 Image Klein (5.6B INT8)',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      baseModel: 'FLUX 3 Image Klein (5.6B, Oct 2026)',
      precision: 'INT8',
      vramEstimateGb: 8.0,
      resolution: '1024x1024',
      steps: 16,
      cfg: 3.5,
      sampler: 'FlowMatchEuler',
      scheduler: 'Simple',
      seed: 208391,
      batchSize: 1,
      intent: 'Modern unified text-to-image + editing architecture parity.',
    }, null, 2),
  },
  {
    id: 'IMG-Krea2-Turbo-Photo',
    moduleType: 'comfyui',
    presetName: 'Krea 2 Turbo (12B DiT FP8)',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      baseModel: 'Krea 2 Turbo (12B DiT)',
      precision: 'FP8',
      vramEstimateGb: 12.6,
      resolution: '1024x1024',
      steps: 8,
      cfg: 2.0,
      sampler: 'DPM++ 2M',
      scheduler: 'Normal',
      seed: 309142,
      batchSize: 1,
      intent: 'Near-ceiling 16 GB VRAM capacity stress; RDNA 2 lacks native FP8.',
    }, null, 2),
  },
  {
    id: 'IMG-QwenImage21-Text',
    moduleType: 'comfyui',
    presetName: 'Qwen-Image-2.1 (7B+8B INT8)',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      baseModel: 'Qwen-Image-2.1 / Turbo',
      precision: 'INT8',
      vramEstimateGb: 11.5,
      resolution: '1024x1024',
      steps: 25,
      cfg: 4.0,
      sampler: 'DPM++ 2M Karras',
      scheduler: 'Karras',
      seed: 412887,
      batchSize: 1,
      intent: 'Multimodal text-encoder overhead and signage/typography clarity.',
    }, null, 2),
  },
  {
    id: 'IMG-HiRes-Batch-Stress',
    moduleType: 'comfyui',
    presetName: 'HiRes Batch Stress (B4)',
    isLocked: false,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      baseModel: 'Z-Image Turbo (6B INT8) / HiDream-O1-Image',
      precision: 'INT8',
      vramEstimateGb: 14.2,
      resolution: '1024x1024',
      steps: 8,
      cfg: 1.0,
      sampler: 'Euler',
      scheduler: 'Normal',
      seed: 104729,
      batchSize: 4,
      intent: 'Parallel tensor throughput, batch memory pressure, and thermal saturation.',
    }, null, 2),
  },
  {
    id: 'IMG-Custom-JSON',
    moduleType: 'comfyui',
    presetName: 'Custom ComfyUI API Workflow',
    isLocked: false,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      baseModel: 'User-Defined (legacy SDXL ref or custom DiT)',
      precision: 'Configurable',
      vramEstimateGb: 0,
      resolution: '1024x1024',
      steps: 20,
      cfg: 5.0,
      sampler: 'Euler',
      scheduler: 'Normal',
      seed: 42,
      batchSize: 1,
      intent: 'Import custom ComfyUI API JSON workflow with pinned model hash.',
      workflow: {},
    }, null, 2),
  },
  {
    id: 'GAME-POE2-4K',
    moduleType: 'gaming',
    presetName: 'Path of Exile 2 — 4K Native',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      gameTitle: 'Path of Exile 2',
      api: 'DX12 / Vulkan',
      resolution: '3840x2160',
      presetLabel: 'High',
      upscalerMode: 'Native (100%)',
      rtEnabled: false,
      captureMode: 'hotkey',
      focus: 'High particle load, compute & geometry stress loop.',
    }, null, 2),
  },
  {
    id: 'GAME-CP2077-4K',
    moduleType: 'gaming',
    presetName: 'Cyberpunk 2077 — 4K RT Ultra',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      gameTitle: 'Cyberpunk 2077',
      api: 'DirectX 12',
      resolution: '3840x2160',
      presetLabel: 'Ultra',
      upscalerMode: 'Native (isolated from FSR/DLSS)',
      rtEnabled: true,
      captureMode: 'automated',
      focus: 'AAA raster baseline vs heavy hardware BVH ray tracing.',
    }, null, 2),
  },
  {
    id: 'GAME-BMW-1440P',
    moduleType: 'gaming',
    presetName: 'Black Myth: Wukong — 1440p UE5',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      gameTitle: 'Black Myth: Wukong',
      api: 'DirectX 12',
      resolution: '2560x1440',
      presetLabel: 'Cinematic',
      upscalerMode: 'Fixed 75%',
      rtEnabled: true,
      captureMode: 'automated',
      focus: 'UE5 Nanite geometry and Lumen hardware traversal.',
    }, null, 2),
  },
  {
    id: 'GAME-CS2-1440P',
    moduleType: 'gaming',
    presetName: 'Counter-Strike 2 — 1440p Native',
    isLocked: true,
    isArchived: false,
    schemaVersion: 1,
    configJson: JSON.stringify({
      gameTitle: 'Counter-Strike 2',
      api: 'Vulkan / DX11',
      resolution: '2560x1440',
      presetLabel: 'High',
      upscalerMode: 'Native (100%)',
      rtEnabled: false,
      captureMode: 'hotkey',
      focus: 'High frame rate, CPU-GPU balance, frame-time latency.',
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
  openaiEndpoint: 'http://127.0.0.1:1234',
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
  { presetId: 'GAME-POE2-4K', presetName: 'Path of Exile 2 — 4K Native', moduleType: 'gaming', metricLabel: 'Average FPS', unit: 'FPS', higherIsBetter: true, aVal: 78.4, bVal: 114.2, aEff: 0.24, bEff: 0.42, effLabel: 'FPS/W', aCv: 2.1, bCv: 1.6, aBackend: 'DX12', bBackend: 'DX12' },
  { presetId: 'GAME-CP2077-4K', presetName: 'Cyberpunk 2077 — 4K RT Ultra', moduleType: 'gaming', metricLabel: 'Average FPS', unit: 'FPS', higherIsBetter: true, aVal: 34.2, bVal: 68.5, aEff: 0.10, bEff: 0.24, effLabel: 'FPS/W', aCv: 1.5, bCv: 1.2, aBackend: 'DX12', bBackend: 'DX12' },
  { presetId: 'GAME-BMW-1440P', presetName: 'Black Myth: Wukong — 1440p UE5', moduleType: 'gaming', metricLabel: 'Average FPS', unit: 'FPS', higherIsBetter: true, aVal: 62.1, bVal: 98.7, aEff: 0.19, bEff: 0.37, effLabel: 'FPS/W', aCv: 1.9, bCv: 1.3, aBackend: 'DX12', bBackend: 'DX12' },
  { presetId: 'GAME-CS2-1440P', presetName: 'Counter-Strike 2 — 1440p Native', moduleType: 'gaming', metricLabel: 'Average FPS', unit: 'FPS', higherIsBetter: true, aVal: 242.0, bVal: 318.0, aEff: 0.85, bEff: 1.37, effLabel: 'FPS/W', aCv: 2.8, bCv: 1.7, aBackend: 'Vulkan', bBackend: 'Vulkan' },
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
        api: 'DirectX 12',
        resolution: item.presetId.includes('4K') ? '3840x2160' : '2560x1440',
        presetLabel: 'Ultra',
        upscalerMode: 'Native (100%)',
        rtEnabled: item.presetId.includes('CP2077'),
        captureMode: 'imported',
        durationS: 60,
        frameCount: Math.round((item.primaryMetricValue ?? 60) * 60),
        avgFps: item.primaryMetricValue ?? 60,
        low1pctFps: (item.primaryMetricValue ?? 60) * 0.72,
        low01pctFps: (item.primaryMetricValue ?? 60) * 0.56,
        p50Ms: 1000 / (item.primaryMetricValue ?? 60),
        p95Ms: 1000 / ((item.primaryMetricValue ?? 60) * 0.84),
        p99Ms: 1000 / ((item.primaryMetricValue ?? 60) * 0.72),
        p999Ms: 1000 / ((item.primaryMetricValue ?? 60) * 0.56),
        gpuBusyPct: 96.2,
        stutterCount: item.profileId.includes('4080') ? 1 : 3,
        avgPowerW: item.profileId.includes('4080') ? 270 : 325,
        fpsPerWatt: item.efficiencyValue ?? 0.28,
        rawCsvPath: `artifacts/${item.id}/presentmon_capture.csv`,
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
    emitSimState({
      phase: 'preflight',
      runId: `sim-${Date.now()}`,
      profileId,
      presetId,
      iteration: 0,
      totalIterations: simSettings.measuredIterations,
      progressPct: 6,
      message: `Preflight checks for ${preset.id}…`,
      dryRun,
      currentStep: 0,
      totalSteps: 12,
      latestTtftMs: null,
      latestDecodeTps: null,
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
      for (let iter = 1; iter <= simSettings.measuredIterations; iter++) {
        emitSimState({
          phase: 'cooldown_gate',
          iteration: iter,
          progressPct: 30 + ((iter - 1) / simSettings.measuredIterations) * 58,
          message: `Cooldown gate before iteration ${iter}/${simSettings.measuredIterations} (target <= ${simSettings.cooldownTargetC}°C)…`,
        })
        await sleep(320)
        if (simAbortFlag) return emitSimState({ phase: 'aborted', message: 'Run aborted by user.' })

        simWorkloadActive = true
        emitSimState({
          phase: 'measured_run',
          iteration: iter,
          message: `Measured iteration ${iter}/${simSettings.measuredIterations} — ${preset.presetName}…`,
        })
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
        iterationIndex: simSettings.measuredIterations,
        startedAtUtc: completedAt,
        endedAtUtc: completedAt,
        primaryMetricLabel: refMeta?.metricLabel ?? (preset.moduleType === 'llm' ? 'Decode TPS' : preset.moduleType === 'comfyui' ? 'Wall Time' : 'Average FPS'),
        primaryMetricValue,
        efficiencyLabel: refMeta?.effLabel ?? (preset.moduleType === 'llm' ? 'tok/s/W' : preset.moduleType === 'comfyui' ? 'img/Wh' : 'FPS/W'),
        efficiencyValue,
        cvPct: 1.4,
        errorMessage: null,
      })

      emitSimState({
        phase: 'complete',
        progressPct: 100,
        message: `Completed ${simSettings.measuredIterations} measured iterations for ${preset.id} (simulated dry-run).`,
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

  async importPresentMonCsv(input: ImportPresentMonInput): Promise<GamingCapture> {
    if (isTauriRuntime()) return invoke('import_presentmon_csv', { ...input })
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
      efficiencyLabel: 'FPS/W',
      efficiencyValue: capture.fpsPerWatt,
      cvPct: 1.5,
      errorMessage: null,
    })
    return capture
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
