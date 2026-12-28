import { computed, reactive, ref } from 'vue'
import { bridge, isTauriRuntime } from '@/services/tauriBridge'
import type {
  AppSettings,
  ComparisonReport,
  CreateProfileInput,
  DbDiagnostics,
  DetectedSystemInfo,
  ElevationStatus,
  EndpointHealth,
  ExportFormat,
  HardwareCatalog,
  HardwareProfile,
  ImportPresentMonInput,
  ModuleType,
  NativeGraphicsProbeReport,
  OrchestratorState,
  PreswapStep,
  RunDetail,
  RunListItem,
  SuitePreset,
  TelemetrySample,
  ThermalAlertEvent,
  ViewId,
} from '@/types/bench'

export interface ProfileBuilderDraft {
  mode: 'create' | 'edit'
  editingProfileId: string | null
  initialTab: 'builder' | 'gpus' | 'cpus' | 'chipsets' | 'memory'
  gpuCatalogId?: string
  cpuCatalogId?: string
  chipsetId?: string
  ramCatalogId?: string
}

const VIEW_TITLES: Record<ViewId, string> = {
  dashboard: 'Overview',
  monitor: 'Run',
  suite: 'Benchmarks',
  history: 'Results',
  catalog: 'Hardware',
  compare: 'Compare',
  settings: 'Settings',
}

const activeView = ref<ViewId>('dashboard')
const initialized = ref(false)
const loading = ref(false)
const runtimeMode = ref<'tauri' | 'browser'>(isTauriRuntime() ? 'tauri' : 'browser')

const profiles = ref<HardwareProfile[]>([])
const catalog = ref<HardwareCatalog | null>(null)
const detectedSystem = ref<DetectedSystemInfo | null>(null)
const detectingSystem = ref(false)
const activeProfileId = ref<string>('')
const baselineProfileId = ref<string>('')
const challengerProfileId = ref<string>('')

const catalogTab = ref<ProfileBuilderDraft['initialTab']>('builder')
const profileBuilderDraft = ref<ProfileBuilderDraft | null>(null)

const presets = ref<SuitePreset[]>([])
const runs = ref<RunListItem[]>([])
const comparisonReport = ref<ComparisonReport | null>(null)
const telemetryHistory = ref<TelemetrySample[]>([])
const endpointHealth = ref<EndpointHealth[]>([])
const preswapSteps = ref<PreswapStep[]>([])
const dbDiagnostics = ref<DbDiagnostics | null>(null)
const elevationStatus = ref<ElevationStatus | null>(null)
const uacModalOpen = ref(false)
const lhmExePath = ref<string | null>(null)
const nativeGraphicsProbe = ref<NativeGraphicsProbeReport | null>(null)
const nativeGraphicsProbeError = ref<string | null>(null)
const probingGraphics = ref(false)
const fastRecheckActive = ref(false)
const settingsDirty = ref(false)
const pendingSettingsSave = ref<(() => Promise<boolean>) | null>(null)

const settings = ref<AppSettings>({
  pollingIntervalMs: 500,
  sensorProvider: 'auto',
  cooldownTargetC: 45,
  cooldownSlopeCPer15s: 2,
  thermalCoreLimitC: 95,
  thermalHotspotLimitC: 110,
  thermalHoldSeconds: 3,
  ollamaEndpoint: 'http://127.0.0.1:11434',
  openaiEndpoint: '',
  comfyuiEndpoint: 'http://127.0.0.1:8188',
  presentmonPath: 'PresentMon.exe',
  globalHotkey: 'Ctrl+Shift+F10',
  idleBaselineSeconds: 30,
  measuredIterations: 3,
})

const orchestratorState = ref<OrchestratorState>({
  phase: 'idle',
  runId: null,
  profileId: null,
  presetId: null,
  iteration: 0,
  totalIterations: 3,
  progressPct: 0,
  message: 'Ready to run benchmark suite',
  dryRun: true,
  currentStep: 0,
  totalSteps: 0,
  latestTtftMs: null,
  latestDecodeTps: null,
  latestFps: null,
  latestFrameTimeMs: null,
  updatedAtUtc: new Date().toISOString(),
})

const tokenOutputBuffer = ref<string>('')
const thermalAlert = ref<ThermalAlertEvent | null>(null)
const runFailureAlert = ref<{ title: string; message: string; runId: string | null } | null>(null)
const pendingRunId = ref<string | null>(null)
const selectedPresetId = ref<string>('')
const runQueue = ref<string[]>([])
const runStartedAtMs = ref<number | null>(null)
const iterationStartedAtMs = ref<number | null>(null)
const completedIterationDurationsMs = ref<number[]>([])
const sessionRunIds = ref<string[]>([])
let activeQueueProfileId = ''
let activeQueueDryRun = false

let listenersBound = false

export function setActiveView(view: ViewId) {
  activeView.value = view
  if (typeof document !== 'undefined') {
    document.title = `${VIEW_TITLES[view]} | Tach`
  }
}

const store = reactive({
  activeView,
  setActiveView,
  initialized,
  loading,
  runtimeMode,
  profiles,
  catalog,
  detectedSystem,
  detectingSystem,
  catalogTab,
  profileBuilderDraft,
  activeProfileId,
  activeProfile: computed(() =>
    profiles.value.find((p) => p.id === activeProfileId.value) ?? profiles.value[0] ?? null
  ),
  activeProfileRuns: computed(() =>
    runs.value.filter((r) => r.profileId === activeProfileId.value)
  ),
  baselineProfileId,
  challengerProfileId,
  presets,
  runs,
  comparisonReport,
  telemetryHistory,
  latestTelemetry: computed(() =>
    telemetryHistory.value.length ? telemetryHistory.value[telemetryHistory.value.length - 1]! : null
  ),
  endpointHealth,
  preswapSteps,
  dbDiagnostics,
  elevationStatus,
  uacModalOpen,
  lhmExePath,
  nativeGraphicsProbe,
  nativeGraphicsProbeError,
  probingGraphics,
  probeNativeGraphics: async (forceRefresh = false) => {
    probingGraphics.value = true
    nativeGraphicsProbeError.value = null
    try {
      const report = await bridge.probeNativeGraphicsBackends(forceRefresh)
      nativeGraphicsProbe.value = report
      return report
    } catch (err) {
      nativeGraphicsProbeError.value = err instanceof Error ? err.message : String(err)
      return null
    } finally {
      probingGraphics.value = false
    }
  },
  fastRecheckActive,
  enableFastRecheck: async () => {
    fastRecheckActive.value = true
    await Promise.allSettled([
      store.checkEndpoints(),
      store.pollTelemetryNow(),
    ])
  },
  pollTelemetryNow: async () => {
    const sample = await bridge.pollTelemetryNow()
    if (sample) {
      telemetryHistory.value = [...telemetryHistory.value.slice(-119), sample]
    }
    return sample
  },
  settingsDirty,
  registerSettingsSaveHandler: (fn: (() => Promise<boolean>) | null) => {
    pendingSettingsSave.value = fn
  },
  savePendingSettings: async (): Promise<boolean> => {
    if (!pendingSettingsSave.value) return true
    return pendingSettingsSave.value()
  },
  settings,
  orchestratorState,
  isRunActive: computed(() =>
    ['preflight', 'idle_baseline', 'warmup_run', 'cooldown_gate', 'measured_run', 'finalize'].includes(
      orchestratorState.value.phase
    )
  ),
  tokenOutputBuffer,
  thermalAlert,
  runFailureAlert,
  pendingRunId,
  selectedPresetId,
  runQueue,
  runStartedAtMs,
  iterationStartedAtMs,
  completedIterationDurationsMs,
  sessionRunIds,
  init: async () => {
    if (initialized.value) return
    initialized.value = true
    loading.value = true
    setActiveView(activeView.value)

    try {
      const [
        loadedProfiles,
        loadedCatalog,
        loadedPresets,
        loadedRuns,
        loadedSettings,
        loadedSteps,
        loadedTel,
        loadedOrch,
        loadedElev,
        loadedDiag,
      ] = await Promise.all([
        bridge.listProfiles(),
        bridge.getHardwareCatalog(),
        bridge.listPresets(),
        bridge.listRuns(),
        bridge.getSettings(),
        bridge.listPreswapSteps(),
        bridge.getTelemetrySnapshot(),
        bridge.getOrchestratorState(),
        bridge.getElevationStatus(),
        bridge.getDbDiagnostics(),
      ])

      profiles.value = loadedProfiles
      catalog.value = loadedCatalog

      if (isTauriRuntime()) {
        try {
          const detected = await bridge.detectSystemInfo()
          detectedSystem.value = detected
          if (profiles.value.length === 0) {
            const primaryDisplay = detected.displays[0]?.spec || '-'
            const secondaryDisplay = detected.displays[1]?.spec || undefined
            const hdrEnabled = detected.displays[0]?.hdrEnabled ?? false
            const created = await bridge.createProfile({
              label: detected.gpuName || 'Detected System',
              gpuVendor: detected.gpuVendor || '-',
              gpuName: detected.gpuName || '-',
              vramMb: detected.vramMb ?? 0,
              driverVersion: detected.driverVersion || '-',
              vbios: null,
              cpuName: detected.cpuName || '-',
              ramGb: detected.ramGb ?? 0,
              rebarEnabled: false,
              hagsEnabled: detected.hagsEnabled ?? false,
              monitorConfigJson: JSON.stringify({
                primary: primaryDisplay,
                secondary: secondaryDisplay,
                hdrEnabled,
                vrrMode: '-',
              }),
              ambientTempC: null,
              notes: 'Auto-detected from local system.',
              gpuCatalogId: null,
              gpuArchitecture: null,
              gpuMemoryType: null,
              gpuMemoryBusBit: null,
              gpuMemoryBandwidthGbps: null,
              gpuPcieInterface: null,
              gpuTdpW: null,
              gpuFp8Native: false,
              cpuCatalogId: null,
              cpuVendor: detected.cpuVendor,
              cpuArchitecture: null,
              cpuSocket: null,
              cpuCores: detected.cpuCores,
              cpuThreads: detected.cpuThreads,
              chipsetId: null,
              chipsetName: null,
              motherboardModel: detected.motherboardModel,
              biosVersion: detected.biosVersion,
              ramCatalogId: null,
              ramType: detected.ramType,
              ramSpeedMts: detected.ramSpeedMts,
              ramTimings: null,
              ramChannels: detected.ramChannels,
              ramEcc: detected.ramEcc ?? false,
              storageSpec: detected.storageSpec,
              psuSpec: null,
              osVersion: detected.osVersion,
              powerPlan: detected.powerPlan,
              chassisCooling: null,
            })
            profiles.value = [created]
          } else {
            const p = profiles.value[0]!
            const updated = await bridge.updateProfile(p.id, {
              label: p.label && p.label !== '-' ? p.label : (detected.gpuName || 'Detected System'),
              gpuVendor: detected.gpuVendor || p.gpuVendor || '-',
              gpuName: detected.gpuName || p.gpuName || '-',
              vramMb: detected.vramMb ?? p.vramMb ?? 0,
              driverVersion: detected.driverVersion || p.driverVersion || '-',
              vbios: p.vbios,
              cpuName: detected.cpuName || p.cpuName || '-',
              ramGb: detected.ramGb ?? p.ramGb ?? 0,
              rebarEnabled: p.rebarEnabled,
              hagsEnabled: detected.hagsEnabled ?? p.hagsEnabled,
              monitorConfigJson: detected.displays.length
                ? JSON.stringify({
                    primary: detected.displays[0]?.spec || '-',
                    secondary: detected.displays[1]?.spec || undefined,
                    hdrEnabled: detected.displays[0]?.hdrEnabled ?? false,
                    vrrMode: '-',
                  })
                : p.monitorConfigJson,
              ambientTempC: p.ambientTempC,
              notes: p.notes,
              gpuCatalogId: p.gpuCatalogId,
              gpuArchitecture: p.gpuArchitecture,
              gpuMemoryType: p.gpuMemoryType,
              gpuMemoryBusBit: p.gpuMemoryBusBit,
              gpuMemoryBandwidthGbps: p.gpuMemoryBandwidthGbps,
              gpuPcieInterface: p.gpuPcieInterface,
              gpuTdpW: p.gpuTdpW,
              gpuFp8Native: p.gpuFp8Native,
              cpuCatalogId: p.cpuCatalogId,
              cpuVendor: detected.cpuVendor || p.cpuVendor,
              cpuArchitecture: p.cpuArchitecture,
              cpuSocket: p.cpuSocket,
              cpuCores: detected.cpuCores ?? p.cpuCores,
              cpuThreads: detected.cpuThreads ?? p.cpuThreads,
              chipsetId: p.chipsetId,
              chipsetName: p.chipsetName,
              motherboardModel: detected.motherboardModel || p.motherboardModel,
              biosVersion: detected.biosVersion || p.biosVersion,
              ramCatalogId: p.ramCatalogId,
              ramType: detected.ramType || p.ramType,
              ramSpeedMts: detected.ramSpeedMts ?? p.ramSpeedMts,
              ramTimings: p.ramTimings,
              ramChannels: detected.ramChannels || p.ramChannels,
              ramEcc: detected.ramEcc ?? p.ramEcc,
              storageSpec: detected.storageSpec || p.storageSpec,
              psuSpec: p.psuSpec,
              osVersion: detected.osVersion || p.osVersion,
              powerPlan: detected.powerPlan || p.powerPlan,
              chassisCooling: p.chassisCooling,
            })
            profiles.value = profiles.value.map((x) => (x.id === updated.id ? updated : x))
          }
        } catch {
          // Detection failure leaves profile state untouched without inventing defaults
        }
      }

      if (profiles.value[0]) {
        activeProfileId.value = profiles.value[0].id
        baselineProfileId.value = profiles.value[0].id
      }
      if (profiles.value[1]) {
        challengerProfileId.value = profiles.value[1].id
      }
      presets.value = loadedPresets
      runs.value = loadedRuns
      settings.value = loadedSettings
      if (isTauriRuntime() && (!loadedSettings.ollamaEndpoint?.trim() || !loadedSettings.comfyuiEndpoint?.trim())) {
        try {
          const detected = await bridge.detectLocalEndpoints()
          let nextSettings = { ...loadedSettings }
          let changed = false
          for (const d of detected) {
            if (!d.reachable) continue
            if (d.serviceType === 'ollama' && !nextSettings.ollamaEndpoint?.trim()) {
              nextSettings.ollamaEndpoint = d.endpointUrl
              changed = true
            }
            if (d.serviceType === 'comfyui' && !nextSettings.comfyuiEndpoint?.trim()) {
              nextSettings.comfyuiEndpoint = d.endpointUrl
              changed = true
            }
          }
          if (changed) {
            settings.value = await bridge.saveSettings(nextSettings)
          }
        } catch {
          // Non-fatal; user can fill manually or click Auto-detect in Settings
        }
      }
      preswapSteps.value = loadedSteps
      telemetryHistory.value = loadedTel
      orchestratorState.value = loadedOrch
      elevationStatus.value = loadedElev
      dbDiagnostics.value = loadedDiag

      try {
        const toolPaths = await bridge.getToolPaths()
        lhmExePath.value = toolPaths.lhmExePath
      } catch {
        // Non-fatal in browser mode
      }

      if (loadedElev.requiresElevation) {
        uacModalOpen.value = true
      }

      if (baselineProfileId.value && challengerProfileId.value) {
        comparisonReport.value = await bridge.getComparisonReport(
          baselineProfileId.value,
          challengerProfileId.value
        )
      }

      if (!listenersBound) {
        listenersBound = true
        await bridge.onTelemetrySample((sample) => {
          telemetryHistory.value = [...telemetryHistory.value.slice(-119), sample]
        })
        await bridge.onRunState(async (nextState) => {
          const prev = orchestratorState.value
          const nowMs = Date.now()
          const isPrevActive = ['preflight', 'idle_baseline', 'warmup_run', 'cooldown_gate', 'measured_run', 'finalize'].includes(prev.phase)
          const isNextActive = ['preflight', 'idle_baseline', 'warmup_run', 'cooldown_gate', 'measured_run', 'finalize'].includes(nextState.phase)

          if (!isPrevActive && isNextActive) {
            runStartedAtMs.value = nowMs
            iterationStartedAtMs.value = null
            completedIterationDurationsMs.value = []
            sessionRunIds.value = []
          }
          if (nextState.phase === 'measured_run' && nextState.runId && !sessionRunIds.value.includes(nextState.runId)) {
            sessionRunIds.value = [...sessionRunIds.value, nextState.runId]
          }
          if (nextState.phase === 'measured_run' && (prev.phase !== 'measured_run' || prev.iteration !== nextState.iteration)) {
            iterationStartedAtMs.value = nowMs
          }
          if (prev.phase === 'measured_run' && nextState.phase !== 'measured_run') {
            if (iterationStartedAtMs.value !== null) {
              const dur = nowMs - iterationStartedAtMs.value
              if (dur > 0) {
                completedIterationDurationsMs.value = [...completedIterationDurationsMs.value, dur]
              }
            }
            if (isNextActive) {
              void store.refreshRunsAndCompare()
            }
          }

          orchestratorState.value = nextState
          if (nextState.phase === 'complete' || nextState.phase === 'aborted' || nextState.phase === 'failed' || nextState.phase === 'failed_oom') {
            runStartedAtMs.value = null
            iterationStartedAtMs.value = null
            await store.refreshRunsAndCompare()
            if (nextState.phase === 'complete' && runQueue.value.length > 0) {
              const nextPresetId = runQueue.value.shift()!
              try {
                await store.startRun(activeQueueProfileId || store.activeProfileId, nextPresetId, activeQueueDryRun)
              } catch {
                runQueue.value = []
                setActiveView('history')
              }
            } else {
              runQueue.value = []
              if (nextState.phase === 'complete') {
                setActiveView('history')
              } else if (nextState.phase === 'failed' || nextState.phase === 'failed_oom') {
                runFailureAlert.value = {
                  title: nextState.phase === 'failed_oom' ? 'Benchmark run failed (Out of Memory)' : 'Benchmark run failed',
                  message: nextState.message || 'The benchmark run encountered an error.',
                  runId: nextState.runId,
                }
                if (nextState.runId) {
                  pendingRunId.value = nextState.runId
                }
                setActiveView('history')
              }
            }
          }
        })
        await bridge.onRunToken((chunk) => {
          tokenOutputBuffer.value = (tokenOutputBuffer.value + chunk).slice(-8000)
        })
        await bridge.onThermalAlert((alert) => {
          thermalAlert.value = alert
        })
      }
    } finally {
      loading.value = false
    }
  },
  detectSystemInfo: async (): Promise<DetectedSystemInfo> => {
    detectingSystem.value = true
    try {
      const info = await bridge.detectSystemInfo()
      detectedSystem.value = info
      return info
    } finally {
      detectingSystem.value = false
    }
  },
  openProfileBuilder: (draft: Omit<ProfileBuilderDraft, 'initialTab'> = { mode: 'create', editingProfileId: null }) => {
    profileBuilderDraft.value = { ...draft, initialTab: 'builder' }
    catalogTab.value = 'builder'
    setActiveView('catalog')
  },
  clearProfileBuilderDraft: () => {
    profileBuilderDraft.value = null
  },
  refreshRunsAndCompare: async () => {
    runs.value = await bridge.listRuns()
    presets.value = await bridge.listPresets()
    dbDiagnostics.value = await bridge.getDbDiagnostics()
    if (baselineProfileId.value && challengerProfileId.value) {
      comparisonReport.value = await bridge.getComparisonReport(
        baselineProfileId.value,
        challengerProfileId.value
      )
    }
  },
  refreshComparison: async () => {
    if (baselineProfileId.value && challengerProfileId.value) {
      comparisonReport.value = await bridge.getComparisonReport(
        baselineProfileId.value,
        challengerProfileId.value
      )
    }
  },
  createProfile: async (input: CreateProfileInput) => {
    const created = await bridge.createProfile(input)
    profiles.value = await bridge.listProfiles()
    activeProfileId.value = created.id
    dbDiagnostics.value = await bridge.getDbDiagnostics()
    return created
  },
  updateProfile: async (id: string, input: CreateProfileInput) => {
    const updated = await bridge.updateProfile(id, input)
    profiles.value = await bridge.listProfiles()
    dbDiagnostics.value = await bridge.getDbDiagnostics()
    await store.refreshComparison()
    return updated
  },
  deleteProfile: async (id: string) => {
    await bridge.deleteProfile(id)
    profiles.value = await bridge.listProfiles()
    if (activeProfileId.value === id && profiles.value[0]) {
      activeProfileId.value = profiles.value[0].id
    }
    if (baselineProfileId.value === id && profiles.value[0]) {
      baselineProfileId.value = profiles.value[0].id
    }
    if (challengerProfileId.value === id && profiles.value[1]) {
      challengerProfileId.value = profiles.value[1].id
    }
    dbDiagnostics.value = await bridge.getDbDiagnostics()
    await store.refreshComparison()
  },
  updatePresetConfig: async (presetId: string, configJson: string) => {
    const updated = await bridge.updatePresetConfig(presetId, configJson)
    presets.value = await bridge.listPresets()
    return updated
  },
  createPreset: async (moduleType: ModuleType, presetName: string, configJson: string) => {
    const created = await bridge.createPreset(moduleType, presetName, configJson)
    presets.value = await bridge.listPresets()
    dbDiagnostics.value = await bridge.getDbDiagnostics()
    return created
  },
  renamePreset: async (presetId: string, presetName: string) => {
    const updated = await bridge.renamePreset(presetId, presetName)
    presets.value = await bridge.listPresets()
    runs.value = await bridge.listRuns()
    return updated
  },
  setPresetArchived: async (presetId: string, archived: boolean) => {
    const updated = await bridge.setPresetArchived(presetId, archived)
    presets.value = await bridge.listPresets()
    return updated
  },
  deletePreset: async (presetId: string) => {
    await bridge.deletePreset(presetId)
    presets.value = await bridge.listPresets()
    dbDiagnostics.value = await bridge.getDbDiagnostics()
  },
  startRun: async (profileId: string, presetId: string, dryRun: boolean) => {
    tokenOutputBuffer.value = ''
    thermalAlert.value = null
    runFailureAlert.value = null
    selectedPresetId.value = presetId
    const nowMs = Date.now()
    runStartedAtMs.value = nowMs
    completedIterationDurationsMs.value = []
    sessionRunIds.value = []
    const next = await bridge.startRun(profileId, presetId, dryRun)
    iterationStartedAtMs.value = next.phase === 'measured_run' ? nowMs : null
    if (next.phase === 'measured_run' && next.runId) {
      sessionRunIds.value = [next.runId]
    }
    orchestratorState.value = next
    return next
  },
  startRunQueue: async (profileId: string, presetIds: string[], dryRun: boolean) => {
    if (!presetIds.length) {
      throw new Error('Select at least one benchmark to run.')
    }
    const [first, ...rest] = presetIds
    activeQueueProfileId = profileId
    activeQueueDryRun = dryRun
    runQueue.value = rest
    try {
      return await store.startRun(profileId, first!, dryRun)
    } catch (err) {
      runQueue.value = []
      throw err
    }
  },
  abortRun: async () => {
    runQueue.value = []
    const next = await bridge.abortRun()
    orchestratorState.value = next
    return next
  },
  checkEndpoints: async () => {
    endpointHealth.value = await bridge.checkEndpoints()
    return endpointHealth.value
  },
  testSingleEndpoint: async (url: string, serviceType: string) => {
    return bridge.testSingleEndpoint(url, serviceType)
  },
  importPresentMonCsv: async (input: ImportPresentMonInput) => {
    const capture = await bridge.importPresentMonCsv(input)
    await store.refreshRunsAndCompare()
    return capture
  },
  exportReport: async (format: ExportFormat) => {
    return bridge.exportReport(baselineProfileId.value, challengerProfileId.value, format)
  },
  seedDemoData: async () => {
    const count = await bridge.seedDemoData()
    await store.refreshRunsAndCompare()
    return count
  },
  saveSettings: async (next: AppSettings) => {
    settings.value = await bridge.saveSettings(next)
    return settings.value
  },
  togglePreswapStep: async (id: number, completed: boolean) => {
    preswapSteps.value = await bridge.togglePreswapStep(id, completed)
  },
  getRunDetail: async (runId: string): Promise<RunDetail> => {
    return bridge.getRunDetail(runId)
  },
  deleteRun: async (runId: string) => {
    await bridge.deleteRun(runId)
    await store.refreshRunsAndCompare()
  },
})

export function useBenchStore() {
  return store
}
