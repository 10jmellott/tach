<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCallout,
  AyuCard,
  AyuDialog,
  AyuIcon,
  AyuInput,
  AyuProgress,
  AyuSelect,
  AyuSwitch,
  AyuTable,
  AyuTabs,
  useToast,
} from '@10jmellott/ayu-radix'
import type { TableColumn, TableRow } from '@10jmellott/ayu-radix/components/Table.vue'
import type { TabItem } from '@10jmellott/ayu-radix/components/Tabs.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import { bridge } from '@/services/tauriBridge'
import {
  applyComfyFieldEdits,
  parseComfyWorkflowNodes,
  summarizeComfyWorkflow,
  type ComfyInputField,
  type ComfyNodeGroup,
} from '@/utils/comfyWorkflow'
import {
  apiLabel,
  computeInternalResolution,
  formatAutoBenchmarkName,
  formatUpscalerBadge,
  getApiAvailability,
  GRAPHICS_APIS,
  isNativeRasterPreset,
  MSAA_OPTIONS,
  parseNativeBenchConfig,
  RASTER_QUALITIES,
  RASTER_RESOLUTIONS,
  RASTER_SCENES,
  RENDER_SCALE_OPTIONS,
  sceneLabel,
  UPSCALER_MODES,
} from '@/utils/gamingBench'
import type { ComfyWorkflowValidation, NativeBenchConfig, OllamaPullProgress, SuitePreset } from '@/types/bench'

const store = useBenchStore()
const toast = useToast()

const activeTab = ref('llm')
const testUrl = ref(store.settings.ollamaEndpoint)
const testType = ref('ollama')
const testResult = ref('')
const testing = ref(false)

const ollamaReachable = ref(false)
const ollamaModels = ref<string[]>([])
const loadingModels = ref(false)

const pullingModel = ref<string | null>(null)
const pullProgress = ref<OllamaPullProgress | null>(null)
let unlistenPull: (() => void) | null = null

const comfyValidations = ref<Record<string, ComfyWorkflowValidation>>({})
const validatingComfy = ref(false)
const dialogComfyValidation = ref<ComfyWorkflowValidation | null>(null)

const editorOpen = ref(false)
const editingBenchmark = ref<SuitePreset | null>(null)
const creatingModuleType = ref<'llm' | 'comfyui' | 'gaming' | null>(null)
const newPresetName = ref('')
const selectedPromptLabel = ref('')
const showArchived = ref(false)
const workflowInputRef = ref<HTMLInputElement | null>(null)
const imageInputRef = ref<HTMLInputElement | null>(null)
const activeImageUploadField = ref<ComfyInputField | null>(null)
const uploadingImageKey = ref<string | null>(null)
const comfyNodeGroups = ref<ComfyNodeGroup[]>([])
const comfyFieldFilter = ref('')
const comfyWorkflowError = ref('')

const confirmAction = ref<'archive' | 'delete' | null>(null)

function resetConfirmAction() {
  confirmAction.value = null
}

const nameChanged = computed(() => {
  const b = editingBenchmark.value
  if (!b || creatingModuleType.value) return false
  const trimmed = newPresetName.value.trim()
  return Boolean(trimmed) && trimmed !== b.presetName
})

const filteredComfyNodeGroups = computed(() => {
  const q = comfyFieldFilter.value.trim().toLowerCase()
  if (!q) return comfyNodeGroups.value
  return comfyNodeGroups.value
    .map((group) => {
      const groupMatches =
        group.title.toLowerCase().includes(q) ||
        group.classType.toLowerCase().includes(q) ||
        group.nodeId.toLowerCase().includes(q)
      if (groupMatches) return group
      const fields = group.fields.filter(
        (f) =>
          f.inputName.toLowerCase().includes(q) ||
          f.stringValue.toLowerCase().includes(q)
      )
      return fields.length ? { ...group, fields } : null
    })
    .filter((g): g is ComfyNodeGroup => Boolean(g))
})

const totalComfyFields = computed(() =>
  comfyNodeGroups.value.reduce((acc, g) => acc + g.fields.length, 0)
)

const activeDialogModule = computed<'llm' | 'comfyui' | 'gaming' | null>(() => {
  if (creatingModuleType.value) return creatingModuleType.value
  const mt = editingBenchmark.value?.moduleType
  return mt === 'llm' || mt === 'comfyui' || mt === 'gaming' ? mt : null
})

const editingHasRuns = computed(() => {
  const b = editingBenchmark.value
  if (!b) return false
  return b.isLocked || store.runs.some((r) => r.presetId === b.id)
})

function isComfyRunAvailable(validation: ComfyWorkflowValidation | null): boolean {
  if (!validation) return true
  return (
    validation.status !== 'missing_models' &&
    validation.status !== 'missing_nodes' &&
    validation.status !== 'invalid_json'
  )
}

import { BUILT_IN_PROMPTS } from '../data/builtInPrompts'

const llmForm = reactive({
  modelName: '',
  endpointType: 'ollama',
  numCtx: '4096',
  targetInputTokens: '4096',
  maxTokens: '4096',
  temperature: '0.3',
  seed: '42',
  prompt: '',
})

const imgForm = reactive({
  workflowJson: '',
})

const gamingForm = reactive({
  scene: 'fur_torus',
  api: 'auto',
  resolution: '2560x1440',
  fullscreen: false,
  quality: 'high',
  msaa: '1',
  upscaler: 'none',
  renderScalePct: '100',
  sharpness: '0.5',
  vsync: false,
  durationS: '20',
  warmupS: '3',
  showOverlay: true,
})

const gamingPreviewRes = computed(() =>
  computeInternalResolution(
    gamingForm.resolution,
    Number(gamingForm.renderScalePct) || 100,
    gamingForm.upscaler
  )
)

const gamingFormApiCheck = computed(() =>
  getApiAvailability(gamingForm.api, store.nativeGraphicsProbe)
)

const llmBenchmarks = computed(() =>
  store.presets.filter((p) => p.moduleType === 'llm' && (showArchived.value || !p.isArchived))
)
const imgBenchmarks = computed(() =>
  store.presets.filter((p) => p.moduleType === 'comfyui' && (showArchived.value || !p.isArchived))
)
const gamingBenchmarks = computed(() =>
  store.presets.filter(
    (p) => p.moduleType === 'gaming' && isNativeRasterPreset(p.configJson) && (showArchived.value || !p.isArchived)
  )
)
const archivedLlmCount = computed(() =>
  store.presets.filter((p) => p.moduleType === 'llm' && p.isArchived).length
)
const archivedImgCount = computed(() =>
  store.presets.filter((p) => p.moduleType === 'comfyui' && p.isArchived).length
)
const archivedGamingCount = computed(() =>
  store.presets.filter((p) => p.moduleType === 'gaming' && isNativeRasterPreset(p.configJson) && p.isArchived).length
)

const tabs = computed<TabItem[]>(() => [
  { id: 'llm', label: 'LLM Benchmarks', icon: 'code', badge: llmBenchmarks.value.length },
  { id: 'comfyui', label: 'Image (ComfyUI)', icon: 'palette', badge: imgBenchmarks.value.length },
  { id: 'gaming', label: 'Gaming / Raster', icon: 'desktop', badge: gamingBenchmarks.value.length },
])

function parseCfg(json: string): Record<string, unknown> {
  try {
    return JSON.parse(json) as Record<string, unknown>
  } catch {
    return {}
  }
}

function normalizeOllamaModel(name: string): string {
  const trimmed = name.trim().toLowerCase()
  if (!trimmed) return ''
  return trimmed.includes(':') ? trimmed : `${trimmed}:latest`
}

function isOllamaModelInstalled(modelName: string): boolean {
  const target = normalizeOllamaModel(modelName)
  if (!target) return false
  return ollamaModels.value.some((m) => normalizeOllamaModel(m) === target)
}

const ollamaModelOptions = computed(() => {
  const opts = ollamaModels.value.map((m) => ({ value: m, label: m }))
  const current = llmForm.modelName.trim()
  if (current && !isOllamaModelInstalled(current)) {
    opts.unshift({
      value: current,
      label: ollamaReachable.value ? `${current} (not installed)` : current,
    })
  }
  if (opts.length === 0) {
    return [{ value: '', label: ollamaReachable.value ? 'No models installed in Ollama' : 'Ollama offline — click Refresh' }]
  }
  return opts
})

const llmFormModelMissing = computed(() => {
  if (llmForm.endpointType !== 'ollama' || !ollamaReachable.value) return false
  const current = llmForm.modelName.trim()
  if (!current) return false
  return !isOllamaModelInstalled(current)
})

const llmCols: TableColumn[] = [
  { key: 'name', label: 'Benchmark' },
  { key: 'model', label: 'Model', mono: true },
  { key: 'status', label: 'Status' },
  { key: 'context', label: 'Context', mono: true },
  { key: 'inputTokens', label: 'Input Tokens', mono: true },
  { key: 'maxTokens', label: 'Max Output', mono: true },
  { key: 'endpoint', label: 'Endpoint', mono: true },
  { key: 'actions', label: '' },
]

const llmRows = computed<TableRow[]>(() =>
  llmBenchmarks.value.map((p) => {
    const c = parseCfg(p.configJson)
    const endpoint = c.endpointType ? String(c.endpointType) : '-'
    const model = c.modelName ? String(c.modelName) : ''
    let validationStatus: 'ready' | 'missing' | 'offline' | 'na' = 'na'
    if (endpoint === 'ollama') {
      if (!ollamaReachable.value) validationStatus = 'offline'
      else if (!model || !isOllamaModelInstalled(model)) validationStatus = 'missing'
      else validationStatus = 'ready'
    }
    return {
      id: p.id,
      name: p.presetName,
      model: model || '-',
      validationStatus,
      context: c.numCtx ? String(c.numCtx) : '-',
      inputTokens: c.targetInputTokens ? String(c.targetInputTokens) : '-',
      maxTokens: c.maxTokens ? String(c.maxTokens) : '-',
      endpoint,
      isLocked: p.isLocked,
      isArchived: p.isArchived,
      raw: p,
    }
  })
)

const imgCols: TableColumn[] = [
  { key: 'name', label: 'Benchmark' },
  { key: 'status', label: 'Status' },
  { key: 'size', label: 'Size', mono: true },
  { key: 'steps', label: 'Steps', mono: true },
  { key: 'batch', label: 'Batch', mono: true },
  { key: 'sampler', label: 'Sampler', mono: true },
  { key: 'actions', label: '' },
]

const imgRows = computed<TableRow[]>(() =>
  imgBenchmarks.value.map((p) => {
    const c = parseCfg(p.configJson)
    const validation = comfyValidations.value[p.id] ?? null
    return {
      id: p.id,
      name: p.presetName,
      validation,
      size: c.resolution ? String(c.resolution) : '-',
      steps: c.steps ? String(c.steps) : '-',
      batch: c.batchSize ? String(c.batchSize) : '1',
      sampler: c.sampler ? String(c.sampler) : '-',
      isLocked: p.isLocked,
      isArchived: p.isArchived,
      raw: p,
    }
  })
)

const gamingCols: TableColumn[] = [
  { key: 'name', label: 'Benchmark' },
  { key: 'scene', label: 'Scene' },
  { key: 'api', label: 'API', mono: true },
  { key: 'status', label: 'Status' },
  { key: 'resolution', label: 'Resolution', mono: true },
  { key: 'upscaler', label: 'Upscaler', mono: true },
  { key: 'quality', label: 'Quality / MSAA', mono: true },
  { key: 'duration', label: 'Duration', mono: true },
  { key: 'actions', label: '' },
]

const gamingRows = computed<TableRow[]>(() =>
  gamingBenchmarks.value.map((p) => {
    const cfg = parseNativeBenchConfig(p.configJson)
    const res = computeInternalResolution(cfg.resolution, cfg.renderScalePct, cfg.upscaler)
    const qualityTitle = `${cfg.quality.charAt(0).toUpperCase()}${cfg.quality.slice(1)}`
    return {
      id: p.id,
      name: p.presetName,
      scene: sceneLabel(cfg.scene),
      api: apiLabel(cfg.api),
      apiCheck: getApiAvailability(cfg.api, store.nativeGraphicsProbe),
      resolution: res.label,
      upscaler: formatUpscalerBadge(cfg),
      quality: `${qualityTitle}${cfg.msaa > 1 ? ` · ${cfg.msaa}× MSAA` : ''}`,
      duration: `${cfg.durationS}s`,
      isLocked: p.isLocked,
      isArchived: p.isArchived,
      raw: p,
    }
  })
)

async function refreshOllamaModels() {
  loadingModels.value = true
  try {
    const res = await store.testSingleEndpoint(store.settings.ollamaEndpoint, 'ollama')
    ollamaReachable.value = res.reachable
    ollamaModels.value = res.modelsOrStats
  } finally {
    loadingModels.value = false
  }
}

async function pullModel(modelName: string) {
  const target = modelName.trim()
  if (!target || pullingModel.value) return
  pullingModel.value = target
  pullProgress.value = { modelName: target, status: 'Starting pull…', completed: null, total: null, pct: null }
  try {
    const msg = await bridge.pullOllamaModel(store.settings.ollamaEndpoint, target)
    toast.push({
      title: 'Ollama model pulled',
      description: msg,
      variant: 'success',
    })
    await refreshOllamaModels()
  } catch (err) {
    toast.push({
      title: 'Failed to pull model',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  } finally {
    pullingModel.value = null
    pullProgress.value = null
  }
}

function getComfyWorkflowJsonFromConfig(cfg: Record<string, unknown>): string {
  if (typeof cfg.workflowJson === 'string') return cfg.workflowJson
  if (cfg.workflow && typeof cfg.workflow === 'object') {
    const str = JSON.stringify(cfg.workflow)
    return str === '{}' ? '' : str
  }
  return ''
}

async function validateAllComfyBenchmarks() {
  validatingComfy.value = true
  try {
    const payload = imgBenchmarks.value.map((p) => ({
      id: p.id,
      workflowJson: getComfyWorkflowJsonFromConfig(parseCfg(p.configJson)),
    }))
    const results = await bridge.validateComfyUiWorkflows(store.settings.comfyuiEndpoint, payload)
    const map: Record<string, ComfyWorkflowValidation> = {}
    for (const r of results) map[r.id] = r
    comfyValidations.value = map
  } finally {
    validatingComfy.value = false
  }
}

async function validateDialogComfyWorkflow() {
  const targetId = editingBenchmark.value?.id ?? 'draft'
  validatingComfy.value = true
  try {
    const wfJson = comfyNodeGroups.value.length
      ? applyComfyFieldEdits(imgForm.workflowJson, comfyNodeGroups.value)
      : imgForm.workflowJson
    const results = await bridge.validateComfyUiWorkflows(store.settings.comfyuiEndpoint, [
      { id: targetId, workflowJson: wfJson },
    ])
    const res = results[0] ?? null
    dialogComfyValidation.value = res
    if (res && editingBenchmark.value) {
      comfyValidations.value = { ...comfyValidations.value, [editingBenchmark.value.id]: res }
    }
  } finally {
    validatingComfy.value = false
  }
}

onMounted(async () => {
  unlistenPull = await bridge.onOllamaPullProgress((progress) => {
    if (pullingModel.value && progress.modelName === pullingModel.value) {
      pullProgress.value = progress
    }
  })
  void refreshOllamaModels()
  void validateAllComfyBenchmarks()
  void store.probeNativeGraphics()
})

onUnmounted(() => {
  unlistenPull?.()
  unlistenPull = null
})

function openCreator(moduleType: 'llm' | 'comfyui' | 'gaming') {
  editingBenchmark.value = null
  creatingModuleType.value = moduleType
  newPresetName.value = ''
  confirmAction.value = null
  selectedPromptLabel.value = moduleType === 'llm' ? (BUILT_IN_PROMPTS[0]?.label ?? '') : ''
  comfyNodeGroups.value = []
  comfyFieldFilter.value = ''
  comfyWorkflowError.value = ''
  dialogComfyValidation.value = null
  if (moduleType === 'llm') {
    Object.assign(llmForm, {
      modelName: ollamaModels.value[0] ?? '',
      endpointType: 'ollama',
      numCtx: '4096',
      targetInputTokens: '4096',
      maxTokens: '4096',
      temperature: '0.3',
      seed: '42',
      prompt: BUILT_IN_PROMPTS[0]?.prompt ?? '',
    })
    if (!ollamaReachable.value) void refreshOllamaModels()
  } else if (moduleType === 'gaming') {
    Object.assign(gamingForm, {
      scene: 'fur_torus',
      api: store.nativeGraphicsProbe?.recommendedApi ?? 'auto',
      resolution: '2560x1440',
      fullscreen: false,
      quality: 'high',
      msaa: '1',
      upscaler: 'none',
      renderScalePct: '100',
      sharpness: '0.5',
      vsync: false,
      durationS: '20',
      warmupS: '3',
      showOverlay: true,
    })
    if (!store.nativeGraphicsProbe) void store.probeNativeGraphics()
  } else {
    imgForm.workflowJson = ''
  }
  editorOpen.value = true
}

function openEditor(preset: SuitePreset) {
  creatingModuleType.value = null
  newPresetName.value = preset.presetName
  editingBenchmark.value = preset
  confirmAction.value = null
  comfyNodeGroups.value = []
  comfyFieldFilter.value = ''
  comfyWorkflowError.value = ''
  dialogComfyValidation.value = null
  const c = parseCfg(preset.configJson)
  if (preset.moduleType === 'llm') {
    Object.assign(llmForm, {
      modelName: c.modelName ? String(c.modelName) : '',
      endpointType: c.endpointType ? String(c.endpointType) : 'ollama',
      numCtx: c.numCtx != null ? String(c.numCtx) : '4096',
      targetInputTokens: c.targetInputTokens != null ? String(c.targetInputTokens) : '4096',
      maxTokens: c.maxTokens != null ? String(c.maxTokens) : '4096',
      temperature: c.temperature != null ? String(c.temperature) : '0.3',
      seed: c.seed != null ? String(c.seed) : '42',
      prompt: c.prompt ? String(c.prompt) : '',
    })
    if (!ollamaReachable.value && llmForm.endpointType === 'ollama') {
      void refreshOllamaModels()
    }
  } else if (preset.moduleType === 'gaming') {
    const cfg = parseNativeBenchConfig(preset.configJson)
    Object.assign(gamingForm, {
      scene: cfg.scene,
      api: cfg.api,
      resolution: cfg.resolution,
      fullscreen: cfg.fullscreen,
      quality: cfg.quality,
      msaa: String(cfg.msaa),
      upscaler: cfg.upscaler,
      renderScalePct: String(cfg.renderScalePct),
      sharpness: String(cfg.sharpness),
      vsync: cfg.vsync,
      durationS: String(cfg.durationS),
      warmupS: String(cfg.warmupS),
      showOverlay: cfg.showOverlay,
    })
    if (!store.nativeGraphicsProbe) void store.probeNativeGraphics()
  } else {
    const wfJson = getComfyWorkflowJsonFromConfig(c)
    imgForm.workflowJson = wfJson
    const savedRandomSeeds = Array.isArray(c.randomSeeds)
      ? c.randomSeeds.filter((x): x is string => typeof x === 'string')
      : []
    comfyNodeGroups.value = parseComfyWorkflowNodes(wfJson, { randomSeeds: savedRandomSeeds })
    dialogComfyValidation.value = comfyValidations.value[preset.id] ?? null
  }
  editorOpen.value = true
}

const MAX_INPUT_TOKENS = 4096

function clampInputTokens(value: string | number): number {
  const n = Number(value) || 0
  return Math.min(Math.max(n, 0), MAX_INPUT_TOKENS)
}

function autofillBenchmarkName() {
  if (activeDialogModule.value === 'gaming') {
    newPresetName.value = formatAutoBenchmarkName(buildGamingConfigPayload())
    return
  }
  const model = llmForm.modelName.trim()
  const label = selectedPromptLabel.value || 'Custom Prompt'
  newPresetName.value = model ? `${model} - ${label}` : label
}

function applyPromptTemplate(tpl: (typeof BUILT_IN_PROMPTS)[number]) {
  selectedPromptLabel.value = tpl.label
  llmForm.prompt = tpl.prompt
}

function triggerWorkflowImport() {
  workflowInputRef.value?.click()
}

function triggerImageUpload(field: ComfyInputField) {
  activeImageUploadField.value = field
  imageInputRef.value?.click()
}

async function onInputImageSelected(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  const field = activeImageUploadField.value
  if (!file || !field) {
    input.value = ''
    return
  }

  uploadingImageKey.value = field.key
  try {
    const buffer = await file.arrayBuffer()
    const bytes = Array.from(new Uint8Array(buffer))
    const uploadedName = await bridge.uploadComfyUiImage(
      store.settings.comfyuiEndpoint,
      file.name,
      bytes
    )
    field.stringValue = uploadedName
    toast.push({
      title: 'Input image uploaded',
      description: `Uploaded "${uploadedName}" to ComfyUI and cached locally for future runs.`,
      variant: 'success',
    })
  } catch (err) {
    toast.push({
      title: 'Image upload failed',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  } finally {
    uploadingImageKey.value = null
    activeImageUploadField.value = null
    input.value = ''
  }
}

async function onWorkflowFileSelected(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  try {
    const raw = await file.text()
    const parsed: unknown = JSON.parse(raw)
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      throw new Error('Workflow JSON must be an object keyed by node ID.')
    }
    const pretty = JSON.stringify(parsed, null, 2)
    imgForm.workflowJson = pretty
    if (creatingModuleType.value === 'comfyui' && !newPresetName.value.trim()) {
      newPresetName.value = file.name.replace(/\.[^/.]+$/, '').trim()
    }
    comfyNodeGroups.value = parseComfyWorkflowNodes(pretty, { defaultRandomSeeds: true })
    comfyFieldFilter.value = ''
    comfyWorkflowError.value = ''
    const fieldCount = comfyNodeGroups.value.reduce((acc, g) => acc + g.fields.length, 0)
    toast.push({
      title: 'ComfyUI workflow imported',
      description: fieldCount
        ? `Exposed ${fieldCount} input field(s) across ${comfyNodeGroups.value.length} node(s).`
        : 'Workflow JSON loaded (no editable scalar input fields detected).',
      variant: 'success',
    })
    await validateDialogComfyWorkflow()
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err)
    comfyWorkflowError.value = msg
    toast.push({
      title: 'Invalid workflow JSON',
      description: msg,
      variant: 'error',
    })
  } finally {
    input.value = ''
  }
}

function buildComfyConfigPayload(): Record<string, unknown> {
  const updatedWorkflowJson = comfyNodeGroups.value.length
    ? applyComfyFieldEdits(imgForm.workflowJson, comfyNodeGroups.value)
    : imgForm.workflowJson
  const summary = summarizeComfyWorkflow(updatedWorkflowJson)
  const randomSeeds = comfyNodeGroups.value
    .flatMap((g) => g.fields)
    .filter((f) => f.isSeed && f.randomSeed)
    .map((f) => f.key)
  return {
    resolution: summary.resolution || undefined,
    steps: summary.steps ?? undefined,
    batchSize: summary.batchSize ?? undefined,
    sampler: summary.sampler || undefined,
    cfg: summary.cfg ?? undefined,
    seed: summary.seed ?? undefined,
    randomSeeds,
    modelName: summary.modelName || undefined,
    prompt: summary.prompt || undefined,
    workflowJson: updatedWorkflowJson,
  }
}

function clampRange(raw: string | number, fallback: number, min: number, max: number): number {
  const n = Number(raw)
  if (!Number.isFinite(n)) return fallback
  return Math.min(max, Math.max(min, n))
}

function buildGamingConfigPayload(): NativeBenchConfig {
  return parseNativeBenchConfig(
    JSON.stringify({
      scene: gamingForm.scene,
      api: gamingForm.api,
      resolution: gamingForm.resolution,
      fullscreen: gamingForm.fullscreen,
      quality: gamingForm.quality,
      msaa: Number(gamingForm.msaa) >= 4 ? 4 : 1,
      upscaler: gamingForm.upscaler,
      renderScalePct: Math.round(clampRange(gamingForm.renderScalePct, 100, 33, 200)),
      sharpness: Number(clampRange(gamingForm.sharpness, 0.5, 0, 1).toFixed(2)),
      vsync: gamingForm.vsync,
      durationS: Math.round(clampRange(gamingForm.durationS, 20, 5, 300)),
      warmupS: Math.round(clampRange(gamingForm.warmupS, 3, 0, 30)),
      showOverlay: gamingForm.showOverlay,
    })
  )
}

async function toggleArchivePreset(preset: SuitePreset) {
  if (!preset.isArchived && confirmAction.value !== 'archive') {
    confirmAction.value = 'archive'
    return
  }
  confirmAction.value = null
  const next = !preset.isArchived
  try {
    const updated = await store.setPresetArchived(preset.id, next)
    if (editingBenchmark.value?.id === updated.id) {
      editingBenchmark.value = updated
    }
    editorOpen.value = false
    toast.push({
      title: next ? 'Benchmark archived' : 'Benchmark restored',
      description: `${preset.presetName} ${next ? 'moved to archive (hidden from Run).' : 'restored to active list.'}`,
      variant: 'info',
    })
  } catch (err) {
    toast.push({
      title: next ? 'Archive failed' : 'Restore failed',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  }
}

async function duplicatePreset(preset: SuitePreset) {
  const moduleType = preset.moduleType
  if (moduleType !== 'llm' && moduleType !== 'comfyui' && moduleType !== 'gaming') return

  const cfgObj =
    moduleType === 'llm'
      ? {
          modelName: llmForm.modelName.trim(),
          endpointType: llmForm.endpointType,
          numCtx: Number(llmForm.numCtx) || 4096,
          targetInputTokens: clampInputTokens(llmForm.targetInputTokens),
          maxTokens: Number(llmForm.maxTokens) || 4096,
          temperature: Number.isFinite(Number(llmForm.temperature)) ? Number(llmForm.temperature) : 0.3,
          seed: Number(llmForm.seed) || 42,
          prompt: llmForm.prompt,
        }
      : moduleType === 'gaming'
        ? buildGamingConfigPayload()
        : buildComfyConfigPayload()

  const existing = parseCfg(preset.configJson)
  const nextCfg = { ...existing, ...cfgObj }
  const copyName = `${preset.presetName} (Copy)`

  try {
    const created = await store.createPreset(moduleType, copyName, JSON.stringify(nextCfg, null, 2))
    toast.push({
      title: 'Benchmark duplicated',
      description: `Created "${created.presetName}".`,
      variant: 'success',
    })
    if (moduleType === 'comfyui') void validateAllComfyBenchmarks()
    openEditor(created)
  } catch (err) {
    toast.push({
      title: 'Duplicate failed',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  }
}

async function removePreset(preset: SuitePreset) {
  if (confirmAction.value !== 'delete') {
    confirmAction.value = 'delete'
    return
  }
  confirmAction.value = null
  try {
    await store.deletePreset(preset.id)
    editorOpen.value = false
    editingBenchmark.value = null
    toast.push({
      title: 'Benchmark removed',
      description: `Removed '${preset.presetName}'.`,
      variant: 'info',
    })
  } catch (err) {
    toast.push({
      title: 'Remove blocked',
      description: err instanceof Error ? err.message : String(err),
      variant: 'warning',
    })
  }
}

async function saveBenchmark() {
  const moduleType = activeDialogModule.value
  if (!moduleType) return

  const cfgObj =
    moduleType === 'llm'
      ? {
          modelName: llmForm.modelName.trim(),
          endpointType: llmForm.endpointType,
          numCtx: Number(llmForm.numCtx) || 4096,
          targetInputTokens: clampInputTokens(llmForm.targetInputTokens),
          maxTokens: Number(llmForm.maxTokens) || 4096,
          temperature: Number.isFinite(Number(llmForm.temperature)) ? Number(llmForm.temperature) : 0.3,
          seed: Number(llmForm.seed) || 42,
          prompt: llmForm.prompt,
        }
      : moduleType === 'gaming'
        ? buildGamingConfigPayload()
        : buildComfyConfigPayload()

  if (creatingModuleType.value) {
    const trimmedName = newPresetName.value.trim()
    if (!trimmedName) {
      toast.push({
        title: 'Missing name',
        description: 'Enter a benchmark name before creating.',
        variant: 'warning',
      })
      return
    }
    try {
      await store.createPreset(moduleType, trimmedName, JSON.stringify(cfgObj, null, 2))
      editorOpen.value = false
      creatingModuleType.value = null
      toast.push({
        title: 'Benchmark created',
        description: `${trimmedName} added.`,
        variant: 'success',
      })
      if (moduleType === 'comfyui') void validateAllComfyBenchmarks()
    } catch (err) {
      toast.push({
        title: 'Create failed',
        description: err instanceof Error ? err.message : String(err),
        variant: 'error',
      })
    }
    return
  }

  const b = editingBenchmark.value
  if (!b) return
  const trimmedName = newPresetName.value.trim()
  if (!trimmedName) {
    toast.push({
      title: 'Missing name',
      description: 'Benchmark name cannot be empty.',
      variant: 'warning',
    })
    return
  }

  try {
    if (trimmedName !== b.presetName) {
      await store.renamePreset(b.id, trimmedName)
    }
    if (!b.isLocked) {
      const existing = parseCfg(b.configJson)
      const nextCfg = { ...existing, ...cfgObj }
      await store.updatePresetConfig(b.id, JSON.stringify(nextCfg, null, 2))
    }
    editorOpen.value = false
    toast.push({
      title: b.isLocked ? 'Benchmark renamed' : 'Benchmark saved',
      description: `${trimmedName} updated.`,
      variant: 'success',
    })
  } catch (err) {
    toast.push({
      title: 'Update blocked',
      description: err instanceof Error ? err.message : String(err),
      variant: 'warning',
    })
  }
}

async function pingEndpoint() {
  testing.value = true
  testResult.value = ''
  try {
    const res = await store.testSingleEndpoint(testUrl.value, testType.value)
    testResult.value = res.reachable
      ? `Online (${res.latencyMs ?? 0} ms) — ${res.details}`
      : res.details
    if (testType.value === 'ollama') {
      ollamaReachable.value = res.reachable
      ollamaModels.value = res.modelsOrStats
    }
  } finally {
    testing.value = false
  }
}

const startingQuickTestId = ref<string | null>(null)

async function quickTestBenchmark(preset: SuitePreset) {
  if (startingQuickTestId.value || store.isRunActive) return
  if (!store.activeProfileId) {
    toast.push({
      title: 'No active profile',
      description: 'Create or select a hardware profile before running a quick test.',
      variant: 'warning',
    })
    return
  }
  startingQuickTestId.value = preset.id
  store.selectedPresetId = preset.id
  try {
    await store.startRun(store.activeProfileId, preset.id, false, 1)
    store.setActiveView('monitor')
    toast.push({
      title: 'Quick test started',
      description: `Running "${preset.presetName}" (1 iteration).`,
      variant: 'info',
    })
  } catch (err) {
    toast.push({
      title: 'Could not start quick test',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  } finally {
    startingQuickTestId.value = null
  }
}
</script>

<template>
  <section class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <h1 class="gbs-page-title">Benchmarks</h1>
        <p class="gbs-page-subtitle">
          Configure LLM prompts and parameters, import ComfyUI API workflows, and tune native raster benchmarks before running.
        </p>
      </div>
      <AyuButton variant="primary" @click="store.setActiveView('monitor')">
        <AyuIcon name="terminal" size="sm" />
        Go to Run
      </AyuButton>
    </div>

    <AyuTabs v-model="activeTab" :tabs="tabs" aria-label="Benchmark configuration">
      <template #llm>
        <div class="gbs-stack">
          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-card-head">
              <h2 class="gbs-section-title">Local Endpoint Probe</h2>
              <AyuBadge tone="success" variant="soft">Local Only</AyuBadge>
            </div>
            <div class="gbs-probe-bar">
              <AyuSelect
                v-model="testType"
                :options="[
                  { value: 'ollama', label: 'Ollama Native' },
                  { value: 'openai', label: 'OpenAI SSE' },
                ]"
              />
              <AyuInput
                v-model="testUrl"
                placeholder="http://127.0.0.1:11434"
                mono
                style="flex: 1; min-width: 240px"
              />
              <AyuButton variant="secondary" :loading="testing" @click="pingEndpoint">
                <AyuIcon name="search" size="sm" />
                Test Connection
              </AyuButton>
            </div>
            <p v-if="testResult" class="gbs-probe-result">{{ testResult }}</p>
          </AyuCard>

          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-card-head">
              <div>
                <h2 class="gbs-section-title">LLM Benchmarks</h2>
                <p class="gbs-muted-sm">Measures prompt processing, time to first token, and token generation rate.</p>
              </div>
              <div class="gbs-actions">
                <AyuSwitch
                  v-if="archivedLlmCount > 0 || showArchived"
                  v-model="showArchived"
                  :label="`Show archived (${archivedLlmCount})`"
                />
                <AyuButton
                  size="sm"
                  variant="secondary"
                  :loading="loadingModels"
                  @click="refreshOllamaModels"
                >
                  <AyuIcon name="refresh" size="sm" />
                  Refresh Ollama Models
                </AyuButton>
                <AyuButton
                  size="sm"
                  variant="primary"
                  @click="openCreator('llm')"
                >
                  <AyuIcon name="sparkles" size="sm" />
                  Add LLM Benchmark
                </AyuButton>
              </div>
            </div>
            <AyuTable
              :columns="llmCols"
              :rows="llmRows"
              compact
              striped
              interactive
              @row-click="openEditor($event.raw as SuitePreset)"
            >
              <template #cell-name="{ row }">
                <div class="gbs-name-cell">
                  <button
                    type="button"
                    class="gbs-row-link"
                    @click.stop="openEditor(row.raw as SuitePreset)"
                  >
                    {{ row.name }}
                  </button>
                  <AyuBadge v-if="row.isArchived" tone="neutral" variant="soft">Archived</AyuBadge>
                </div>
              </template>
              <template #cell-status="{ row }">
                <AyuBadge
                  v-if="row.validationStatus === 'ready'"
                  tone="success"
                  variant="soft"
                >
                  Ready
                </AyuBadge>
                <AyuBadge
                  v-else-if="row.validationStatus === 'missing'"
                  tone="warning"
                  variant="soft"
                >
                  Missing model
                </AyuBadge>
                <AyuBadge
                  v-else-if="row.validationStatus === 'offline'"
                  tone="neutral"
                  variant="soft"
                >
                  Offline
                </AyuBadge>
                <span v-else class="gbs-muted-sm">-</span>
              </template>
              <template #cell-actions="{ row }">
                <div class="gbs-actions">
                  <AyuButton
                    v-if="row.validationStatus === 'missing' && row.model !== '-'"
                    size="sm"
                    variant="destructive"
                    :loading="pullingModel === String(row.model)"
                    :disabled="Boolean(pullingModel)"
                    @click.stop="pullModel(String(row.model))"
                  >
                    <AyuIcon name="inbox" size="sm" />
                    Pull
                  </AyuButton>
                  <AyuButton
                    v-if="!row.isArchived && row.validationStatus !== 'missing'"
                    size="sm"
                    variant="secondary"
                    title="Run a single-iteration live test immediately"
                    :loading="startingQuickTestId === row.id"
                    :disabled="store.isRunActive || Boolean(startingQuickTestId)"
                    @click.stop="quickTestBenchmark(row.raw as SuitePreset)"
                  >
                    <AyuIcon name="zap" size="sm" />
                    Quick Test
                  </AyuButton>
                  <AyuButton
                    v-if="!row.isArchived && row.validationStatus !== 'missing'"
                    size="sm"
                    variant="soft"
                    @click.stop="() => { store.selectedPresetId = row.id; store.setActiveView('monitor') }"
                  >
                    <AyuIcon name="terminal" size="sm" />
                    Run
                  </AyuButton>
                </div>
              </template>
            </AyuTable>
          </AyuCard>
        </div>
      </template>

      <template #comfyui>
        <div class="gbs-stack">
          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-card-head">
              <div>
                <h2 class="gbs-section-title">Image Generation Benchmarks (ComfyUI)</h2>
                <p class="gbs-muted-sm">Measures generation time, iterations per second, and peak VRAM. Import a ComfyUI API JSON to auto-capture its parameters and verify required models.</p>
              </div>
              <div class="gbs-actions">
                <AyuSwitch
                  v-if="archivedImgCount > 0 || showArchived"
                  v-model="showArchived"
                  :label="`Show archived (${archivedImgCount})`"
                />
                <AyuButton
                  size="sm"
                  variant="secondary"
                  :loading="validatingComfy"
                  @click="validateAllComfyBenchmarks"
                >
                  <AyuIcon name="refresh" size="sm" />
                  Validate Models
                </AyuButton>
                <AyuButton
                  size="sm"
                  variant="primary"
                  @click="openCreator('comfyui')"
                >
                  <AyuIcon name="layers" size="sm" />
                  Add Image Benchmark
                </AyuButton>
              </div>
            </div>
            <AyuTable
              :columns="imgCols"
              :rows="imgRows"
              compact
              striped
              interactive
              @row-click="openEditor($event.raw as SuitePreset)"
            >
              <template #cell-name="{ row }">
                <div class="gbs-name-cell">
                  <button
                    type="button"
                    class="gbs-row-link"
                    @click.stop="openEditor(row.raw as SuitePreset)"
                  >
                    {{ row.name }}
                  </button>
                  <AyuBadge v-if="row.isArchived" tone="neutral" variant="soft">Archived</AyuBadge>
                </div>
              </template>
              <template #cell-status="{ row }">
                <template v-if="row.validation">
                  <AyuBadge
                    v-if="(row.validation as ComfyWorkflowValidation).status === 'valid'"
                    tone="success"
                    variant="soft"
                  >
                    Ready
                  </AyuBadge>
                  <AyuBadge
                    v-else-if="(row.validation as ComfyWorkflowValidation).status === 'missing_models'"
                    tone="error"
                    variant="soft"
                    :title="(row.validation as ComfyWorkflowValidation).details"
                  >
                    Missing {{ (row.validation as ComfyWorkflowValidation).missingModels.length }} model(s)
                  </AyuBadge>
                  <AyuBadge
                    v-else-if="(row.validation as ComfyWorkflowValidation).status === 'missing_nodes'"
                    tone="warning"
                    variant="soft"
                    :title="(row.validation as ComfyWorkflowValidation).details"
                  >
                    Missing {{ (row.validation as ComfyWorkflowValidation).missingNodes.length }} node(s)
                  </AyuBadge>
                  <AyuBadge
                    v-else-if="(row.validation as ComfyWorkflowValidation).status === 'invalid_json'"
                    tone="error"
                    variant="soft"
                  >
                    Invalid JSON
                  </AyuBadge>
                  <AyuBadge
                    v-else-if="(row.validation as ComfyWorkflowValidation).status === 'no_workflow'"
                    tone="neutral"
                    variant="soft"
                  >
                    No workflow
                  </AyuBadge>
                  <AyuBadge
                    v-else
                    tone="neutral"
                    variant="soft"
                  >
                    Offline
                  </AyuBadge>
                </template>
                <span v-else class="gbs-muted-sm">-</span>
              </template>
              <template #cell-actions="{ row }">
                <div class="gbs-actions">
                  <AyuButton
                    v-if="!row.isArchived && isComfyRunAvailable(row.validation as ComfyWorkflowValidation | null)"
                    size="sm"
                    variant="secondary"
                    title="Run a single-iteration live test immediately"
                    :loading="startingQuickTestId === row.id"
                    :disabled="store.isRunActive || Boolean(startingQuickTestId)"
                    @click.stop="quickTestBenchmark(row.raw as SuitePreset)"
                  >
                    <AyuIcon name="zap" size="sm" />
                    Quick Test
                  </AyuButton>
                  <AyuButton
                    v-if="!row.isArchived && isComfyRunAvailable(row.validation as ComfyWorkflowValidation | null)"
                    size="sm"
                    variant="soft"
                    @click.stop="() => { store.selectedPresetId = row.id; store.setActiveView('monitor') }"
                  >
                    <AyuIcon name="terminal" size="sm" />
                    Run
                  </AyuButton>
                </div>
              </template>
            </AyuTable>
          </AyuCard>
        </div>
      </template>

      <template #gaming>
        <div class="gbs-stack">
          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-card-head">
              <div>
                <h2 class="gbs-section-title">Native Graphics Backends (Rust / wgpu)</h2>
                <p class="gbs-muted-sm">
                  Renders deterministic synthetic 3D workloads in a native OS window via Vulkan, DirectX 12, OpenGL, or Metal — never inside the browser WebView.
                </p>
              </div>
              <AyuButton
                size="sm"
                variant="secondary"
                :loading="store.probingGraphics"
                @click="store.probeNativeGraphics(true)"
              >
                <AyuIcon name="refresh" size="sm" />
                Re-scan Backends
              </AyuButton>
            </div>
            <AyuCallout
              v-if="store.nativeGraphicsProbeError"
              tone="error"
              title="Graphics Backend Probe Failed"
            >
              <div class="gbs-callout-row">
                <span>{{ store.nativeGraphicsProbeError }}</span>
                <AyuButton
                  type="button"
                  size="sm"
                  variant="secondary"
                  :loading="store.probingGraphics"
                  @click="store.probeNativeGraphics(true)"
                >
                  <AyuIcon name="refresh" size="sm" />
                  Retry Probe
                </AyuButton>
              </div>
            </AyuCallout>
            <div v-if="store.nativeGraphicsProbe?.backends.length" class="gbs-backend-grid">
              <div
                v-for="b in store.nativeGraphicsProbe.backends"
                :key="b.api"
                class="gbs-backend-pill"
              >
                <div class="gbs-backend-pill__head">
                  <AyuBadge :tone="b.available ? 'success' : 'neutral'" variant="soft">
                    {{ b.displayName }}
                  </AyuBadge>
                  <AyuBadge v-if="b.supportsTimestamps" tone="info" variant="soft" mono>
                    GPU Timestamps
                  </AyuBadge>
                </div>
                <div class="gbs-backend-pill__meta">
                  <span class="gbs-backend-pill__adapter">{{ b.adapterName || 'Unavailable' }}</span>
                  <span v-if="b.deviceType" class="gbs-muted-sm">{{ b.deviceType }}</span>
                </div>
              </div>
            </div>
            <p v-else-if="!store.nativeGraphicsProbeError" class="gbs-muted-sm">
              {{ store.probingGraphics ? 'Scanning native graphics APIs…' : 'Probe pending — click Re-scan Backends to detect Vulkan, DirectX 12, OpenGL, and Metal adapters.' }}
            </p>
          </AyuCard>

          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-card-head">
              <div>
                <h2 class="gbs-section-title">Native Raster Benchmarks</h2>
                <p class="gbs-muted-sm">
                  FurMark-style procedural stress scenes with spatial upscaling (FSR1, CAS, Bicubic, Bilinear), render scaling, MSAA, and per-frame CSV telemetry.
                </p>
              </div>
              <div class="gbs-actions">
                <AyuSwitch
                  v-if="archivedGamingCount > 0 || showArchived"
                  v-model="showArchived"
                  :label="`Show archived (${archivedGamingCount})`"
                />
                <AyuButton
                  size="sm"
                  variant="primary"
                  @click="openCreator('gaming')"
                >
                  <AyuIcon name="desktop" size="sm" />
                  Add Raster Benchmark
                </AyuButton>
              </div>
            </div>
            <AyuTable
              :columns="gamingCols"
              :rows="gamingRows"
              compact
              striped
              interactive
              @row-click="openEditor($event.raw as SuitePreset)"
            >
              <template #cell-name="{ row }">
                <div class="gbs-name-cell">
                  <button
                    type="button"
                    class="gbs-row-link"
                    @click.stop="openEditor(row.raw as SuitePreset)"
                  >
                    {{ row.name }}
                  </button>
                  <AyuBadge v-if="row.isArchived" tone="neutral" variant="soft">Archived</AyuBadge>
                </div>
              </template>
              <template #cell-status="{ row }">
                <AyuBadge
                  v-if="(row.apiCheck as { status: string }).status === 'ready'"
                  tone="success"
                  variant="soft"
                  :title="(row.apiCheck as { adapterLabel: string }).adapterLabel"
                >
                  Ready
                </AyuBadge>
                <AyuBadge
                  v-else-if="(row.apiCheck as { status: string }).status === 'unavailable'"
                  tone="warning"
                  variant="soft"
                  :title="(row.apiCheck as { adapterLabel: string }).adapterLabel"
                >
                  Unavailable
                </AyuBadge>
                <AyuBadge
                  v-else
                  tone="neutral"
                  variant="soft"
                  :title="(row.apiCheck as { adapterLabel: string }).adapterLabel"
                >
                  Pending
                </AyuBadge>
              </template>
              <template #cell-actions="{ row }">
                <div class="gbs-actions">
                  <AyuButton
                    v-if="!row.isArchived"
                    size="sm"
                    variant="secondary"
                    title="Run a single-iteration live test immediately"
                    :loading="startingQuickTestId === row.id"
                    :disabled="store.isRunActive || Boolean(startingQuickTestId)"
                    @click.stop="quickTestBenchmark(row.raw as SuitePreset)"
                  >
                    <AyuIcon name="zap" size="sm" />
                    Quick Test
                  </AyuButton>
                  <AyuButton
                    v-if="!row.isArchived"
                    size="sm"
                    variant="soft"
                    @click.stop="() => { store.selectedPresetId = row.id; store.setActiveView('monitor') }"
                  >
                    <AyuIcon name="terminal" size="sm" />
                    Run
                  </AyuButton>
                </div>
              </template>
            </AyuTable>
          </AyuCard>
        </div>
      </template>
    </AyuTabs>

    <!-- Structured Benchmark Editor Dialog -->
    <AyuDialog
      v-model="editorOpen"
      :title="creatingModuleType ? (creatingModuleType === 'llm' ? 'Add LLM Benchmark' : creatingModuleType === 'gaming' ? 'Add Raster Benchmark' : 'Add Image Benchmark') : (editingBenchmark?.presetName ?? 'Configure Benchmark')"
      :description="creatingModuleType ? 'Create a new reusable benchmark configuration.' : (editingBenchmark?.isLocked ? 'This benchmark has recorded runs so parameters are locked. You can still rename or archive it.' : 'Adjust name, parameters, and prompt template for this benchmark.')"
    >
      <div class="gbs-stack-sm" style="margin-bottom: var(--space-3)">
        <div class="gbs-model-select-row">
          <div style="flex: 1; min-width: 0">
            <AyuInput
              v-model="newPresetName"
              label="Benchmark Name"
              :placeholder="activeDialogModule === 'llm' ? 'e.g. Llama 3.2 — Short QA' : activeDialogModule === 'gaming' ? 'e.g. Fur Torus — 4K FSR1 67% (Vulkan)' : 'e.g. SDXL Base — 1024x1024'"
              required
            />
          </div>
          <AyuButton
            v-if="creatingModuleType === 'llm' || creatingModuleType === 'gaming'"
            type="button"
            size="md"
            variant="secondary"
            class="gbs-model-refresh-btn"
            :title="creatingModuleType === 'gaming' ? 'Automatic: name from Scene, Resolution, Upscaler, and API' : 'Automatic: name as Model - Prompt'"
            aria-label="Automatic benchmark name"
            @click="autofillBenchmarkName"
          >
            <AyuIcon name="sparkles" size="sm" />
          </AyuButton>
        </div>
      </div>

      <div v-if="activeDialogModule === 'llm'" class="gbs-stack gbs-editor-body">
        <div class="gbs-form-grid">
          <div v-if="llmForm.endpointType === 'ollama'" class="gbs-model-select-row">
            <div style="flex: 1; min-width: 0">
              <AyuSelect
                v-model="llmForm.modelName"
                label="Model Name"
                :options="ollamaModelOptions"
                placeholder="Select Ollama model…"
              />
            </div>
            <AyuButton
              type="button"
              size="md"
              variant="secondary"
              class="gbs-model-refresh-btn"
              :loading="loadingModels"
              aria-label="Refresh Ollama models"
              @click="refreshOllamaModels"
            >
              <AyuIcon name="refresh" size="sm" />
            </AyuButton>
          </div>
          <AyuInput v-else v-model="llmForm.modelName" label="Model Name" mono placeholder="e.g. gemma-4-12b-unified" />
          <AyuSelect
            v-model="llmForm.endpointType"
            label="Endpoint"
            :options="[
              { value: 'ollama', label: 'Ollama Native' },
              { value: 'openai', label: 'OpenAI-Compatible SSE' },
            ]"
          />
          <AyuInput v-model="llmForm.numCtx" label="Context Window" inputmode="numeric" mono />
          <AyuInput v-model="llmForm.targetInputTokens" :label="`Input Tokens (max ${MAX_INPUT_TOKENS})`" inputmode="numeric" mono @blur="llmForm.targetInputTokens = String(clampInputTokens(llmForm.targetInputTokens))" />
          <AyuInput v-model="llmForm.maxTokens" label="Max Output Tokens" inputmode="numeric" mono />
          <AyuInput v-model="llmForm.temperature" label="Temperature" inputmode="numeric" mono />
          <AyuInput v-model="llmForm.seed" label="Seed" inputmode="numeric" mono />
        </div>

        <AyuCallout
          v-if="pullingModel && pullingModel === llmForm.modelName.trim()"
          tone="info"
          :title="`Pulling ${pullingModel}…`"
        >
          <div class="gbs-stack-sm">
            <span class="gbs-muted-sm">{{ pullProgress?.status ?? 'Downloading…' }}</span>
            <AyuProgress
              v-if="pullProgress?.pct != null"
              :value="pullProgress.pct"
              :max="100"
            />
          </div>
        </AyuCallout>

        <AyuCallout
          v-else-if="llmFormModelMissing"
          tone="warning"
          title="Model not installed in Ollama"
        >
          <div class="gbs-callout-row">
            <span>'{{ llmForm.modelName }}' was not found on your local Ollama instance.</span>
            <AyuButton
              type="button"
              size="sm"
              variant="destructive"
              :disabled="Boolean(pullingModel)"
              @click="pullModel(llmForm.modelName)"
            >
              <AyuIcon name="inbox" size="sm" />
              Pull Model
            </AyuButton>
          </div>
        </AyuCallout>

        <div class="gbs-textarea-field">
          <div class="gbs-prompt-header">
            <label for="llm-prompt-textarea" class="gbs-textarea-label">Prompt</label>
            <div class="gbs-actions">
              <span class="gbs-eyebrow">Built-in Prompts</span>
              <AyuButton
                v-for="tpl in BUILT_IN_PROMPTS"
                :key="tpl.id"
                type="button"
                size="sm"
                variant="secondary"
                @click="applyPromptTemplate(tpl)"
              >
                <AyuIcon name="fileText" size="sm" />
                {{ tpl.label }}
              </AyuButton>
            </div>
          </div>
          <textarea
            id="llm-prompt-textarea"
            v-model="llmForm.prompt"
            class="gbs-textarea"
            rows="5"
            placeholder="Enter benchmark prompt…"
          />
        </div>
      </div>

      <div v-else-if="activeDialogModule === 'comfyui'" class="gbs-stack gbs-editor-body">
        <div class="gbs-import-row">
          <input
            ref="workflowInputRef"
            type="file"
            accept=".json,application/json"
            class="gbs-hidden-file"
            @change="onWorkflowFileSelected"
          />
          <input
            ref="imageInputRef"
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif,image/bmp,image/tiff"
            class="gbs-hidden-file"
            @change="onInputImageSelected"
          />
          <div class="gbs-actions">
            <AyuButton type="button" variant="secondary" @click="triggerWorkflowImport">
              <AyuIcon name="folder" size="sm" />
              Import ComfyUI API JSON
            </AyuButton>
            <AyuButton
              type="button"
              variant="ghost"
              :loading="validatingComfy"
              :disabled="!imgForm.workflowJson.trim()"
              @click="validateDialogComfyWorkflow"
            >
              <AyuIcon name="check" size="sm" />
              Validate Workflow
            </AyuButton>
          </div>
          <span v-if="comfyNodeGroups.length" class="gbs-muted-sm">
            {{ totalComfyFields }} input field(s) across {{ comfyNodeGroups.length }} node(s)
          </span>
        </div>

        <AyuCallout
          v-if="comfyWorkflowError"
          tone="error"
          title="Invalid Workflow JSON"
        >
          {{ comfyWorkflowError }}
        </AyuCallout>

        <AyuCallout
          v-if="dialogComfyValidation && dialogComfyValidation.status === 'missing_models'"
          tone="error"
          title="Missing ComfyUI Models"
        >
          <div class="gbs-stack-sm">
            <span>The following model files referenced by this workflow were not found in ComfyUI:</span>
            <ul class="gbs-missing-list">
              <li v-for="(m, idx) in dialogComfyValidation.missingModels" :key="idx">
                <code>{{ m.modelName }}</code>
                <span class="gbs-muted-sm"> ({{ m.classType }} · {{ m.inputName }})</span>
              </li>
            </ul>
          </div>
        </AyuCallout>

        <AyuCallout
          v-else-if="dialogComfyValidation && dialogComfyValidation.status === 'missing_nodes'"
          tone="warning"
          title="Missing ComfyUI Node Types"
        >
          {{ dialogComfyValidation.details }}
        </AyuCallout>

        <AyuCallout
          v-else-if="dialogComfyValidation && dialogComfyValidation.status === 'valid'"
          tone="success"
          title="Workflow Validated"
        >
          {{ dialogComfyValidation.details }}
        </AyuCallout>

        <template v-if="comfyNodeGroups.length">
          <AyuInput
            v-model="comfyFieldFilter"
            icon="search"
            placeholder="Filter nodes or input fields (e.g. seed, prompt, steps, lora)…"
          />

          <div class="gbs-comfy-nodes">
            <div
              v-for="group in filteredComfyNodeGroups"
              :key="group.nodeId"
              class="gbs-comfy-node"
            >
              <div class="gbs-comfy-node__head">
                <div class="gbs-comfy-node__title-row">
                  <span class="gbs-comfy-node__title">{{ group.title }}</span>
                  <AyuBadge tone="neutral" variant="soft" mono>{{ group.classType }}</AyuBadge>
                </div>
                <span class="gbs-comfy-node__id">#{{ group.nodeId }}</span>
              </div>

              <div class="gbs-comfy-node__fields">
                <template v-for="field in group.fields" :key="field.key">
                  <div v-if="field.valueType === 'boolean'" class="gbs-comfy-field gbs-comfy-field--switch">
                    <AyuSwitch
                      v-model="field.boolValue"
                      :label="field.inputName"
                    />
                  </div>
                  <label v-else-if="field.valueType === 'multiline'" class="gbs-textarea-field gbs-comfy-field--full">
                    <span class="gbs-textarea-label">{{ field.inputName }}</span>
                    <textarea
                      v-model="field.stringValue"
                      class="gbs-textarea"
                      rows="4"
                    />
                  </label>
                  <div v-else-if="field.isImageInput" class="gbs-comfy-field gbs-comfy-field--full gbs-comfy-field--image">
                    <div class="gbs-seed-input">
                      <AyuInput
                        v-model="field.stringValue"
                        :label="field.inputName"
                        placeholder="e.g. input.png"
                        mono
                      />
                    </div>
                    <AyuButton
                      type="button"
                      size="md"
                      variant="secondary"
                      class="gbs-model-refresh-btn"
                      :loading="uploadingImageKey === field.key"
                      :disabled="Boolean(uploadingImageKey)"
                      @click="triggerImageUpload(field)"
                    >
                      <AyuIcon name="inbox" size="sm" />
                      Upload Image
                    </AyuButton>
                  </div>
                  <div v-else-if="field.isSeed" class="gbs-comfy-field gbs-comfy-field--seed">
                    <div class="gbs-seed-input">
                      <AyuInput
                        v-model="field.stringValue"
                        :label="field.inputName"
                        inputmode="numeric"
                        :disabled="Boolean(field.randomSeed)"
                        :placeholder="field.randomSeed ? 'Random per run' : undefined"
                        mono
                      />
                    </div>
                    <div class="gbs-seed-toggle">
                      <AyuSwitch
                        :model-value="Boolean(field.randomSeed)"
                        label="Random"
                        @update:model-value="(v) => { field.randomSeed = v }"
                      />
                    </div>
                  </div>
                  <div v-else class="gbs-comfy-field">
                    <AyuInput
                      v-model="field.stringValue"
                      :label="field.inputName"
                      :inputmode="field.valueType === 'number' ? 'numeric' : undefined"
                      mono
                    />
                  </div>
                </template>
              </div>
            </div>
            <p v-if="!filteredComfyNodeGroups.length" class="gbs-muted-sm">
              No nodes or input fields match "{{ comfyFieldFilter }}".
            </p>
          </div>
        </template>

        <AyuCallout
          v-else
          tone="info"
          title="No Workflow Loaded"
        >
          Import a ComfyUI API-format JSON file to automatically expose every configurable input field across its nodes.
        </AyuCallout>
      </div>

      <div v-else-if="activeDialogModule === 'gaming'" class="gbs-stack gbs-editor-body">
        <div class="gbs-form-grid">
          <AyuSelect
            v-model="gamingForm.scene"
            label="3D Raster Scene"
            :options="RASTER_SCENES.map((s) => ({ value: s.value, label: s.label }))"
          />
          <AyuSelect
            v-model="gamingForm.api"
            label="Graphics API"
            :options="GRAPHICS_APIS.map((a) => ({ value: a.value, label: a.label }))"
          />
          <AyuSelect
            v-model="gamingForm.resolution"
            label="Output Resolution"
            :options="RASTER_RESOLUTIONS.map((r) => ({ value: r.value, label: r.label }))"
          />
          <AyuSelect
            v-model="gamingForm.quality"
            label="Quality Tier"
            :options="RASTER_QUALITIES.map((q) => ({ value: q.value, label: q.label }))"
          />
          <AyuSelect
            v-model="gamingForm.upscaler"
            label="Spatial Upscaler"
            :options="UPSCALER_MODES.map((u) => ({ value: u.value, label: u.label }))"
          />
          <AyuSelect
            v-model="gamingForm.renderScalePct"
            label="Render Scale"
            :options="RENDER_SCALE_OPTIONS.map((o) => ({ value: o.value, label: o.label }))"
          />
          <AyuInput
            v-if="gamingForm.upscaler === 'fsr1' || gamingForm.upscaler === 'cas'"
            v-model="gamingForm.sharpness"
            label="Sharpening (0.0 – 1.0)"
            inputmode="numeric"
            mono
          />
          <AyuSelect
            v-model="gamingForm.msaa"
            label="MSAA"
            :options="MSAA_OPTIONS.map((m) => ({ value: m.value, label: m.label }))"
          />
          <AyuInput
            v-model="gamingForm.durationS"
            label="Measured Duration (s)"
            inputmode="numeric"
            mono
          />
          <AyuInput
            v-model="gamingForm.warmupS"
            label="Warmup (s)"
            inputmode="numeric"
            mono
          />
        </div>

        <AyuCallout
          tone="info"
          :title="`${sceneLabel(gamingForm.scene)} · ${gamingPreviewRes.label}`"
        >
          <span>
            {{ RASTER_SCENES.find((s) => s.value === gamingForm.scene)?.desc }}
            — Render → Output: <code>{{ gamingPreviewRes.label }}</code>
            ({{ Math.round(gamingPreviewRes.pixelRatio * 100) }}% pixel workload).
          </span>
        </AyuCallout>

        <AyuCallout
          v-if="gamingFormApiCheck.status === 'unavailable'"
          tone="warning"
          title="Graphics API Not Detected"
        >
          <span>
            {{ gamingFormApiCheck.adapterLabel }}. Select <strong>Auto (Best Native)</strong> or an available backend detected on this machine.
          </span>
        </AyuCallout>

        <div class="gbs-toggle-bar">
          <AyuSwitch v-model="gamingForm.fullscreen" label="Borderless Fullscreen" />
          <AyuSwitch v-model="gamingForm.vsync" label="VSync (Cap to Display Refresh)" />
          <AyuSwitch v-model="gamingForm.showOverlay" label="Show Native FPS HUD" />
        </div>
      </div>

      <template #footer>
        <div class="gbs-dialog-footer">
          <div class="gbs-actions">
            <template v-if="!creatingModuleType && editingBenchmark">
              <AyuButton
                v-if="editingHasRuns || editingBenchmark.isArchived"
                :variant="confirmAction === 'archive' ? 'destructive' : 'secondary'"
                @click="toggleArchivePreset(editingBenchmark)"
              >
                <AyuIcon :name="editingBenchmark.isArchived ? 'rotateCcw' : 'inbox'" size="sm" />
                {{ editingBenchmark.isArchived ? 'Restore' : (confirmAction === 'archive' ? 'Confirm Archive' : 'Archive') }}
              </AyuButton>
              <AyuButton
                v-else
                variant="destructive"
                @click="removePreset(editingBenchmark)"
              >
                <AyuIcon name="trash" size="sm" />
                {{ confirmAction === 'delete' ? 'Confirm Delete' : 'Remove' }}
              </AyuButton>
              <AyuButton
                v-if="confirmAction"
                size="sm"
                variant="ghost"
                @click="resetConfirmAction"
              >
                Cancel
              </AyuButton>
              <AyuButton
                variant="secondary"
                @click="duplicatePreset(editingBenchmark)"
              >
                <AyuIcon name="copy" size="sm" />
                Duplicate
              </AyuButton>
            </template>
          </div>
          <div class="gbs-actions">
            <AyuButton variant="ghost" @click="() => { resetConfirmAction(); editorOpen = false }">
              <AyuIcon name="close" size="sm" />
              Cancel
            </AyuButton>
            <AyuButton
              variant="primary"
              :disabled="!creatingModuleType && editingBenchmark?.isLocked && !nameChanged"
              @click="saveBenchmark"
            >
              <AyuIcon name="check" size="sm" />
              {{ creatingModuleType ? 'Create Benchmark' : (editingBenchmark?.isLocked ? 'Save Name' : 'Save Benchmark') }}
            </AyuButton>
          </div>
        </div>
      </template>
    </AyuDialog>
  </section>
</template>

<style scoped>
.gbs-probe-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.gbs-probe-result {
  margin: var(--space-2) 0 0;
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-strong);
}

.gbs-muted-sm {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
  margin: 0;
}

.gbs-import-row,
.gbs-prompt-header,
.gbs-callout-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.gbs-model-select-row {
  grid-column: span 2;
  display: flex;
  align-items: flex-end;
  gap: var(--space-2);
}

.gbs-model-refresh-btn {
  flex-shrink: 0;
}

.gbs-missing-list {
  margin: 0;
  padding-left: var(--space-4);
  font-size: var(--text-body-sm);
}

.gbs-name-cell {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
}

.gbs-row-link {
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--text-strong);
  font: inherit;
  font-weight: var(--font-weight-medium);
  text-align: left;
  cursor: pointer;
}

.gbs-row-link:hover {
  color: var(--accent-primary);
}

.gbs-dialog-footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  width: 100%;
}

.gbs-hidden-file {
  display: none;
}

.gbs-textarea-field {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.gbs-textarea-label {
  font-family: var(--font-label);
  font-size: var(--text-label-md);
  color: var(--text-strong);
}

.gbs-textarea {
  width: 100%;
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-control);
  border: var(--border-width-thin) solid var(--border-default);
  background-color: var(--bg-panel);
  color: var(--text-primary);
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  resize: vertical;
}

.gbs-textarea:focus {
  outline: 2px solid var(--accent-secondary);
  outline-offset: -1px;
}

.gbs-comfy-nodes {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  max-height: 420px;
  overflow-y: auto;
  padding-right: var(--space-1);
}

.gbs-comfy-node {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  padding: var(--space-3);
  border-radius: var(--radius-control);
  border: var(--border-width-thin) solid var(--border-default);
  background-color: var(--bg-panel);
}

.gbs-comfy-node__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  flex-wrap: wrap;
}

.gbs-comfy-node__title-row {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  flex-wrap: wrap;
}

.gbs-comfy-node__title {
  font-weight: var(--font-weight-semibold);
  color: var(--text-strong);
  font-size: var(--text-body-sm);
}

.gbs-comfy-node__id {
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-muted);
}

.gbs-comfy-node__fields {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: var(--space-2) var(--space-3);
  align-items: end;
}

.gbs-comfy-field--full {
  grid-column: 1 / -1;
}

.gbs-comfy-field--switch {
  display: flex;
  align-items: center;
  min-height: 36px;
}

.gbs-comfy-field--seed,
.gbs-comfy-field--image {
  display: flex;
  align-items: flex-end;
  gap: var(--space-2);
}

.gbs-seed-input {
  flex: 1;
  min-width: 0;
}

.gbs-seed-toggle {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  min-height: 36px;
}

.gbs-backend-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: var(--space-3);
}

.gbs-backend-pill {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  padding: var(--space-3);
  border-radius: var(--radius-control);
  border: var(--border-width-thin) solid var(--border-default);
  background-color: var(--bg-panel);
}

.gbs-backend-pill__head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.gbs-backend-pill__meta {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.gbs-backend-pill__adapter {
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-strong);
  word-break: break-word;
}

.gbs-toggle-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-4);
  padding-top: var(--space-1);
}
</style>
