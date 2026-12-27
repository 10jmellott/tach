export type ModuleType = 'llm' | 'comfyui' | 'gaming'
export type RunStatus = 'pending' | 'running' | 'completed' | 'failed' | 'aborted'
export type RunPhase =
  | 'idle'
  | 'preflight'
  | 'idle_baseline'
  | 'warmup_run'
  | 'cooldown_gate'
  | 'measured_run'
  | 'finalize'
  | 'complete'
  | 'aborted'
  | 'failed_oom'
  | 'failed'

export type ExportFormat = 'html' | 'csv' | 'json' | 'markdown'

export type ViewId = 'dashboard' | 'suite' | 'monitor' | 'compare' | 'history' | 'settings'

export interface HardwareProfile {
  id: string
  label: string
  gpuVendor: string
  gpuName: string
  vramMb: number
  driverVersion: string
  vbios: string | null
  cpuName: string
  ramGb: number
  rebarEnabled: boolean
  hagsEnabled: boolean
  monitorConfigJson: string
  ambientTempC: number | null
  notes: string | null
  createdAt: string
}

export interface CreateProfileInput {
  label: string
  gpuVendor: string
  gpuName: string
  vramMb: number
  driverVersion: string
  vbios: string | null
  cpuName: string
  ramGb: number
  rebarEnabled: boolean
  hagsEnabled: boolean
  monitorConfigJson: string
  ambientTempC: number | null
  notes: string | null
}

export interface SuitePreset {
  id: string
  moduleType: ModuleType
  presetName: string
  configJson: string
  isLocked: boolean
  schemaVersion: number
}

export interface BenchmarkRun {
  id: string
  profileId: string
  presetId: string
  status: RunStatus
  isWarmup: boolean
  iterationIndex: number
  startedAtUtc: string
  endedAtUtc: string | null
  idlePowerW: number | null
  idleTempC: number | null
  errorMessage: string | null
}

export interface LlmSample {
  id: number
  runId: string
  endpointType: string
  modelName: string
  quantLabel: string
  backendTag: string
  promptTokens: number
  outputTokens: number
  ttftMs: number
  tpotMeanMs: number
  tpotP95Ms: number
  prefillTps: number
  decodeTps: number
  coldLoadMs: number | null
  totalMs: number
  peakVramMb: number
  ramSpilloverFlag: boolean
  outputSha256: string
}

export interface ComfyUiSample {
  id: number
  runId: string
  endpointUrl: string
  promptId: string
  workflowHash: string
  resolution: string
  batchSize: number
  steps: number
  cfg: number
  sampler: string
  seed: number
  wallTimeS: number
  samplingTimeS: number
  avgSPerIt: number
  coldLoadS: number | null
  peakVramMb: number
  energyWh: number
  ssimScore: number | null
  artifactPath: string | null
}

export interface GamingCapture {
  id: number
  runId: string
  gameTitle: string
  api: string
  resolution: string
  presetLabel: string
  upscalerMode: string
  rtEnabled: boolean
  captureMode: string
  durationS: number
  frameCount: number
  avgFps: number
  low1pctFps: number
  low01pctFps: number
  p50Ms: number
  p95Ms: number
  p99Ms: number
  p999Ms: number
  gpuBusyPct: number
  stutterCount: number
  avgPowerW: number
  fpsPerWatt: number
  rawCsvPath: string
}

export interface TelemetrySample {
  id: number
  runId: string | null
  elapsedMs: number
  timestampUtc: string
  provider: string
  gpuTempC: number
  hotspotTempC: number
  memTempC: number | null
  powerW: number
  coreClockMhz: number
  memClockMhz: number
  fanRpm: number | null
  fanPct: number | null
  gpuUtilPct: number
  vramUsedMb: number
  cpuTempC: number | null
  cpuPowerW: number | null
  cpuUtilPct: number | null
  ramUsedGb: number | null
  throttleFlags: number
}

export interface AppSettings {
  pollingIntervalMs: number
  sensorProvider: string
  cooldownTargetC: number
  cooldownSlopeCPer15s: number
  thermalCoreLimitC: number
  thermalHotspotLimitC: number
  thermalHoldSeconds: number
  ollamaEndpoint: string
  openaiEndpoint: string
  comfyuiEndpoint: string
  presentmonPath: string
  globalHotkey: string
  idleBaselineSeconds: number
  measuredIterations: number
}

export interface OrchestratorState {
  phase: RunPhase
  runId: string | null
  profileId: string | null
  presetId: string | null
  iteration: number
  totalIterations: number
  progressPct: number
  message: string
  dryRun: boolean
  currentStep: number
  totalSteps: number
  latestTtftMs: number | null
  latestDecodeTps: number | null
  updatedAtUtc: string
}

export interface ThermalAlertEvent {
  gpuTempC: number
  hotspotTempC: number
  limitCoreC: number
  limitHotspotC: number
  durationS: number
  timestampUtc: string
  message: string
}

export interface ElevationStatus {
  platform: string
  isWindows: boolean
  isElevated: boolean
  requiresElevation: boolean
  message: string
}

export interface EndpointHealth {
  endpointUrl: string
  serviceType: string
  reachable: boolean
  latencyMs: number | null
  details: string
  modelsOrStats: string[]
}

export interface PresetComparisonRow {
  presetId: string
  presetName: string
  moduleType: ModuleType
  metricLabel: string
  unit: string
  higherIsBetter: boolean
  baselineMedian: number
  challengerMedian: number
  absDelta: number
  pctDelta: number
  speedup: number
  baselineEfficiency: number
  challengerEfficiency: number
  efficiencyLabel: string
  efficiencyDeltaPct: number
  baselineCvPct: number
  challengerCvPct: number
  unstableFlag: boolean
  baselineBackend: string
  challengerBackend: string
}

export interface ComparisonReport {
  generatedAtUtc: string
  baselineProfile: HardwareProfile
  challengerProfile: HardwareProfile
  rows: PresetComparisonRow[]
  avgLlmSpeedup: number | null
  avgComfySpeedup: number | null
  avgGamingSpeedup: number | null
  avgEfficiencyDeltaPct: number | null
  fairnessWarnings: string[]
}

export interface RunListItem {
  id: string
  profileId: string
  profileLabel: string
  presetId: string
  presetName: string
  moduleType: ModuleType
  status: RunStatus
  isWarmup: boolean
  iterationIndex: number
  startedAtUtc: string
  endedAtUtc: string | null
  primaryMetricLabel: string
  primaryMetricValue: number | null
  efficiencyLabel: string
  efficiencyValue: number | null
  cvPct: number | null
  errorMessage: string | null
}

export interface RunDetail {
  run: BenchmarkRun
  profile: HardwareProfile
  preset: SuitePreset
  llmSamples: LlmSample[]
  comfyuiSamples: ComfyUiSample[]
  gamingCaptures: GamingCapture[]
  telemetrySamples: TelemetrySample[]
}

export interface PreswapStep {
  id: number
  title: string
  description: string
  completed: boolean
}

export interface DbDiagnostics {
  dbPath: string
  journalMode: string
  profilesCount: number
  presetsCount: number
  runsCount: number
  telemetryCount: number
  artifactsDir: string
}

export interface ImportPresentMonInput {
  profileId: string
  presetId: string
  gameTitle: string
  api: string
  resolution: string
  presetLabel: string
  upscalerMode: string
  rtEnabled: boolean
  avgPowerW: number
  csvContent: string
}
