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

export type ViewId = 'dashboard' | 'catalog' | 'suite' | 'monitor' | 'compare' | 'history' | 'settings'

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
  gpuCatalogId: string | null
  gpuArchitecture: string | null
  gpuMemoryType: string | null
  gpuMemoryBusBit: number | null
  gpuMemoryBandwidthGbps: number | null
  gpuPcieInterface: string | null
  gpuTdpW: number | null
  gpuFp8Native: boolean
  cpuCatalogId: string | null
  cpuVendor: string | null
  cpuArchitecture: string | null
  cpuSocket: string | null
  cpuCores: number | null
  cpuThreads: number | null
  chipsetId: string | null
  chipsetName: string | null
  motherboardModel: string | null
  biosVersion: string | null
  ramCatalogId: string | null
  ramType: string | null
  ramSpeedMts: number | null
  ramTimings: string | null
  ramChannels: string | null
  ramEcc: boolean
  storageSpec: string | null
  psuSpec: string | null
  osVersion: string | null
  powerPlan: string | null
  chassisCooling: string | null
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
  gpuCatalogId: string | null
  gpuArchitecture: string | null
  gpuMemoryType: string | null
  gpuMemoryBusBit: number | null
  gpuMemoryBandwidthGbps: number | null
  gpuPcieInterface: string | null
  gpuTdpW: number | null
  gpuFp8Native: boolean
  cpuCatalogId: string | null
  cpuVendor: string | null
  cpuArchitecture: string | null
  cpuSocket: string | null
  cpuCores: number | null
  cpuThreads: number | null
  chipsetId: string | null
  chipsetName: string | null
  motherboardModel: string | null
  biosVersion: string | null
  ramCatalogId: string | null
  ramType: string | null
  ramSpeedMts: number | null
  ramTimings: string | null
  ramChannels: string | null
  ramEcc: boolean
  storageSpec: string | null
  psuSpec: string | null
  osVersion: string | null
  powerPlan: string | null
  chassisCooling: string | null
}

export interface SuitePreset {
  id: string
  moduleType: ModuleType
  presetName: string
  configJson: string
  isLocked: boolean
  isArchived: boolean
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
  sceneId?: string | null
  adapterName?: string | null
  renderResolution?: string | null
  msaaSamples?: number | null
  vsyncEnabled?: boolean | null
}

export interface DetectedGpuBackend {
  api: string
  displayName: string
  available: boolean
  adapterName: string | null
  deviceType: string | null
  driver: string | null
  driverInfo: string | null
  supportsTimestamps: boolean
  maxTextureDim: number
}

export interface NativeGraphicsProbeReport {
  platform: string
  recommendedApi: string
  backends: DetectedGpuBackend[]
}

export interface NativeBenchConfig {
  scene: 'fur_torus' | 'geometry_knot' | 'shader_tunnel' | 'pbr_grid'
  api: 'auto' | 'vulkan' | 'dx12' | 'opengl' | 'metal'
  resolution: string
  fullscreen: boolean
  quality: 'low' | 'medium' | 'high' | 'ultra' | 'extreme'
  msaa: number
  upscaler: 'none' | 'bilinear' | 'bicubic' | 'cas' | 'fsr1'
  renderScalePct: number
  sharpness: number
  vsync: boolean
  durationS: number
  warmupS: number
  showOverlay: boolean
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
  latestFps?: number | null
  latestFrameTimeMs?: number | null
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

export interface RelaunchResult {
  exiting: boolean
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

export interface OllamaPullProgress {
  modelName: string
  status: string
  completed: number | null
  total: number | null
  pct: number | null
}

export interface ComfyWorkflowCheckInput {
  id: string
  workflowJson: string
}

export interface ComfyMissingModel {
  nodeId: string
  classType: string
  inputName: string
  modelName: string
}

export type ComfyValidationStatus =
  | 'valid'
  | 'missing_models'
  | 'missing_nodes'
  | 'no_workflow'
  | 'invalid_json'
  | 'unreachable'

export interface ComfyWorkflowValidation {
  id: string
  status: ComfyValidationStatus
  missingModels: ComfyMissingModel[]
  missingNodes: string[]
  details: string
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
  baselineLow1pctFps?: number | null
  challengerLow1pctFps?: number | null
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
  low1pctFps?: number | null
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

export interface ArtifactPreviewPayload {
  kind: 'image' | 'video' | 'text' | 'binary'
  mimeType: string
  filename: string
  dataUrl: string | null
  textContent: string | null
}

export interface PreswapStep {
  id: number
  title: string
  description: string
  completed: boolean
}

export interface CatalogGpu {
  id: string
  vendor: string
  family: string
  modelName: string
  architecture: string
  vramMb: number
  memoryType: string
  memoryBusBit: number
  memoryBandwidthGbps: number
  pcieInterface: string
  tdpW: number
  fp8Native: boolean
  preferredBackend: string
  releaseYear: number
}

export interface CatalogCpu {
  id: string
  vendor: string
  family: string
  modelName: string
  architecture: string
  socket: string
  cores: number
  threads: number
  baseClockGhz: number
  boostClockGhz: number
  l3CacheMb: number
  tdpW: number
  supportedMemory: string
  pcieVersion: string
}

export interface CatalogChipset {
  id: string
  vendor: string
  name: string
  socket: string
  pcieGpuGen: string
  pcieNvmeGen: string
  memoryTypes: string[]
  maxMemoryChannels: number
  supportsRebar: boolean
  notes: string
}

export interface CatalogMemoryKit {
  id: string
  label: string
  memType: string
  speedMts: number
  casLatency: number
  timings: string
  bandwidthGbpsDual: number
  formFactor: string
  ecc: boolean
  profileStandard: string
  capacitiesGb: number[]
}

export interface CatalogPlatformOption {
  id: string
  label: string
  spec: string
}

export interface CatalogPlatformOptions {
  storage: CatalogPlatformOption[]
  psus: CatalogPlatformOption[]
  displays: CatalogPlatformOption[]
  osConfigs: CatalogPlatformOption[]
  coolingOptions: CatalogPlatformOption[]
  ramCapacitiesGb: number[]
  ramChannelConfigs: string[]
}

export interface HardwareCatalog {
  version: string
  gpus: CatalogGpu[]
  cpus: CatalogCpu[]
  chipsets: CatalogChipset[]
  memoryKits: CatalogMemoryKit[]
  platformOptions: CatalogPlatformOptions
}

export interface CatalogCounts {
  gpus: number
  cpus: number
  chipsets: number
  memoryKits: number
  platformOptions: number
}

export interface DbDiagnostics {
  dbPath: string
  journalMode: string
  profilesCount: number
  presetsCount: number
  runsCount: number
  telemetryCount: number
  artifactsDir: string
  catalogCounts: CatalogCounts
}

export interface ToolDownloadResult {
  tool: string
  version: string
  exePath: string
  message: string
}

export interface ToolPaths {
  lhmExePath: string | null
  presentmonExePath: string | null
}

export interface DetectedDisplay {
  deviceName: string
  width: number
  height: number
  refreshHz: number
  isPrimary: boolean
  hdrEnabled: boolean | null
  spec: string
}

export interface DetectedSystemInfo {
  gpuVendor: string | null
  gpuName: string | null
  vramMb: number | null
  driverVersion: string | null
  cpuVendor: string | null
  cpuName: string | null
  cpuCores: number | null
  cpuThreads: number | null
  motherboardModel: string | null
  biosVersion: string | null
  ramGb: number | null
  ramType: string | null
  ramSpeedMts: number | null
  ramChannels: string | null
  ramEcc: boolean | null
  storageSpec: string | null
  osVersion: string | null
  powerPlan: string | null
  hagsEnabled: boolean | null
  vbios: string | null
  rebarEnabled: boolean | null
  gpuTdpW: number | null
  gpuPcieInterface: string | null
  displays: DetectedDisplay[]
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
