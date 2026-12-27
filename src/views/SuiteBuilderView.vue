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
import type { ComfyWorkflowValidation, OllamaPullProgress, SuitePreset } from '@/types/bench'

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
const creatingModuleType = ref<'llm' | 'comfyui' | null>(null)
const newPresetName = ref('')
const showArchived = ref(false)
const workflowInputRef = ref<HTMLInputElement | null>(null)
const importedVars = ref<string[]>([])

const activeDialogModule = computed<'llm' | 'comfyui' | null>(() => {
  if (creatingModuleType.value) return creatingModuleType.value
  const mt = editingBenchmark.value?.moduleType
  return mt === 'llm' || mt === 'comfyui' ? mt : null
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

const BUILT_IN_PROMPTS: { id: string; label: string; targetInputTokens: number; maxTokens: number; numCtx: number; prompt: string }[] = [
  {
    id: 'short-qa',
    label: 'Short QA',
    targetInputTokens: 100,
    maxTokens: 256,
    numCtx: 2048,
    prompt: 'Explain in concise bullet points how GPU VRAM capacity and memory bandwidth affect local language model inference.',
  },
  {
    id: 'code-gen',
    label: 'Code Gen',
    targetInputTokens: 400,
    maxTokens: 768,
    numCtx: 4096,
    prompt: 'Write a clean, well-typed TypeScript utility that computes median, p95, mean, and coefficient of variation for an array of frame times in milliseconds.',
  },
  {
    id: 'rag-summary',
    label: 'RAG Summary',
    targetInputTokens: 2048,
    maxTokens: 256,
    numCtx: 4096,
    prompt: 'Summarize the following technical specification into key hardware constraints, thermal limits, and recommended power delivery requirements.',
  },
  {
    id: 'reasoning',
    label: 'Reasoning',
    targetInputTokens: 300,
    maxTokens: 1024,
    numCtx: 4096,
    prompt: 'Compare two workstation GPUs with identical 16 GB VRAM capacity where one has 30% higher memory bandwidth and native FP8 support. Walk through trade-offs step by step.',
  },
]

const llmForm = reactive({
  modelName: '',
  endpointType: 'ollama',
  numCtx: '4096',
  targetInputTokens: '400',
  maxTokens: '512',
  temperature: '0.0',
  seed: '42',
  prompt: '',
})

const imgForm = reactive({
  resolution: '1024x1024',
  steps: '8',
  batchSize: '1',
  sampler: 'Euler',
  cfg: '1.0',
  seed: '42',
  modelName: '',
  prompt: '',
  workflowJson: '',
})

const llmBenchmarks = computed(() =>
  store.presets.filter((p) => p.moduleType === 'llm' && (showArchived.value || !p.isArchived))
)
const imgBenchmarks = computed(() =>
  store.presets.filter((p) => p.moduleType === 'comfyui' && (showArchived.value || !p.isArchived))
)
const archivedLlmCount = computed(() =>
  store.presets.filter((p) => p.moduleType === 'llm' && p.isArchived).length
)
const archivedImgCount = computed(() =>
  store.presets.filter((p) => p.moduleType === 'comfyui' && p.isArchived).length
)

const tabs = computed<TabItem[]>(() => [
  { id: 'llm', label: 'LLM Benchmarks', icon: 'code', badge: llmBenchmarks.value.length },
  { id: 'comfyui', label: 'Image (ComfyUI)', icon: 'palette', badge: imgBenchmarks.value.length },
  { id: 'gaming', label: 'Games', icon: 'desktop' },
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
  const b = editingBenchmark.value
  if (!b) return
  validatingComfy.value = true
  try {
    const results = await bridge.validateComfyUiWorkflows(store.settings.comfyuiEndpoint, [
      { id: b.id, workflowJson: imgForm.workflowJson },
    ])
    const res = results[0] ?? null
    dialogComfyValidation.value = res
    if (res) {
      comfyValidations.value = { ...comfyValidations.value, [b.id]: res }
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
})

onUnmounted(() => {
  unlistenPull?.()
  unlistenPull = null
})

function openCreator(moduleType: 'llm' | 'comfyui') {
  editingBenchmark.value = null
  creatingModuleType.value = moduleType
  newPresetName.value = ''
  importedVars.value = []
  dialogComfyValidation.value = null
  if (moduleType === 'llm') {
    Object.assign(llmForm, {
      modelName: ollamaModels.value[0] ?? '',
      endpointType: 'ollama',
      numCtx: '4096',
      targetInputTokens: '400',
      maxTokens: '512',
      temperature: '0.0',
      seed: '42',
      prompt: BUILT_IN_PROMPTS[0]?.prompt ?? '',
    })
    if (!ollamaReachable.value) void refreshOllamaModels()
  } else {
    Object.assign(imgForm, {
      resolution: '1024x1024',
      steps: '8',
      batchSize: '1',
      sampler: 'Euler',
      cfg: '1.0',
      seed: '42',
      modelName: '',
      prompt: '',
      workflowJson: '',
    })
  }
  editorOpen.value = true
}

function openEditor(preset: SuitePreset) {
  creatingModuleType.value = null
  newPresetName.value = preset.presetName
  editingBenchmark.value = preset
  importedVars.value = []
  dialogComfyValidation.value = null
  const c = parseCfg(preset.configJson)
  if (preset.moduleType === 'llm') {
    Object.assign(llmForm, {
      modelName: c.modelName ? String(c.modelName) : '',
      endpointType: c.endpointType ? String(c.endpointType) : 'ollama',
      numCtx: c.numCtx != null ? String(c.numCtx) : '4096',
      targetInputTokens: c.targetInputTokens != null ? String(c.targetInputTokens) : '400',
      maxTokens: c.maxTokens != null ? String(c.maxTokens) : '512',
      temperature: c.temperature != null ? String(c.temperature) : '0.0',
      seed: c.seed != null ? String(c.seed) : '42',
      prompt: c.prompt ? String(c.prompt) : '',
    })
    if (!ollamaReachable.value && llmForm.endpointType === 'ollama') {
      void refreshOllamaModels()
    }
  } else {
    Object.assign(imgForm, {
      resolution: c.resolution ? String(c.resolution) : '1024x1024',
      steps: c.steps != null ? String(c.steps) : '8',
      batchSize: c.batchSize != null ? String(c.batchSize) : '1',
      sampler: c.sampler ? String(c.sampler) : 'Euler',
      cfg: c.cfg != null ? String(c.cfg) : '1.0',
      seed: c.seed != null ? String(c.seed) : '42',
      modelName: c.modelName ? String(c.modelName) : '',
      prompt: c.prompt ? String(c.prompt) : '',
      workflowJson: getComfyWorkflowJsonFromConfig(c),
    })
    dialogComfyValidation.value = comfyValidations.value[preset.id] ?? null
  }
  editorOpen.value = true
}

function applyPromptTemplate(tpl: (typeof BUILT_IN_PROMPTS)[number]) {
  llmForm.targetInputTokens = String(tpl.targetInputTokens)
  llmForm.maxTokens = String(tpl.maxTokens)
  llmForm.numCtx = String(tpl.numCtx)
  llmForm.prompt = tpl.prompt
  toast.push({
    title: `Loaded "${tpl.label}" prompt`,
    description: 'Review parameters and click Save Benchmark.',
    variant: 'info',
  })
}

function triggerWorkflowImport() {
  workflowInputRef.value?.click()
}

/**
 * Parses a ComfyUI API-format workflow JSON and extracts common benchmark parameters.
 */
function extractComfyVariables(raw: string): string[] {
  const captured: string[] = []
  const doc = JSON.parse(raw) as Record<string, { class_type?: string; inputs?: Record<string, unknown> }>
  let width: number | undefined
  let height: number | undefined

  for (const node of Object.values(doc)) {
    if (!node || typeof node !== 'object' || !node.inputs) continue
    const inp = node.inputs
    const cls = node.class_type ?? ''

    if (typeof inp.width === 'number' && typeof inp.height === 'number' && width == null) {
      width = inp.width
      height = inp.height
      imgForm.resolution = `${width}x${height}`
      captured.push(`size=${imgForm.resolution}`)
    }
    if (typeof inp.batch_size === 'number') {
      imgForm.batchSize = String(inp.batch_size)
      captured.push(`batch=${inp.batch_size}`)
    }
    if (typeof inp.steps === 'number') {
      imgForm.steps = String(inp.steps)
      captured.push(`steps=${inp.steps}`)
    }
    if (typeof inp.cfg === 'number') {
      imgForm.cfg = String(inp.cfg)
      captured.push(`cfg=${inp.cfg}`)
    }
    if (typeof inp.sampler_name === 'string') {
      imgForm.sampler = inp.sampler_name
      captured.push(`sampler=${inp.sampler_name}`)
    }
    if (typeof inp.seed === 'number') {
      imgForm.seed = String(inp.seed)
      captured.push(`seed=${inp.seed}`)
    }
    if ((cls.includes('Checkpoint') || cls.includes('UNET')) && !imgForm.modelName) {
      const m = inp.ckpt_name ?? inp.unet_name
      if (typeof m === 'string') {
        imgForm.modelName = m
        captured.push(`model=${m}`)
      }
    }
    if (cls === 'CLIPTextEncode' && typeof inp.text === 'string' && inp.text.trim() && !imgForm.prompt) {
      imgForm.prompt = inp.text.trim()
      captured.push('prompt')
    }
  }
  return captured
}

async function onWorkflowFileSelected(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  try {
    const raw = await file.text()
    imgForm.workflowJson = raw
    imgForm.prompt = ''
    imgForm.modelName = ''
    const vars = extractComfyVariables(raw)
    importedVars.value = vars
    toast.push({
      title: 'ComfyUI workflow imported',
      description: vars.length
        ? `Captured: ${vars.join(', ')}`
        : 'Workflow JSON loaded (no standard sampler/size nodes detected).',
      variant: 'success',
    })
    await validateDialogComfyWorkflow()
  } catch (err) {
    toast.push({
      title: 'Invalid workflow JSON',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  } finally {
    input.value = ''
  }
}

async function toggleArchivePreset(preset: SuitePreset) {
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
  if (moduleType !== 'llm' && moduleType !== 'comfyui') return

  const cfgObj =
    moduleType === 'llm'
      ? {
          modelName: llmForm.modelName.trim(),
          endpointType: llmForm.endpointType,
          numCtx: Number(llmForm.numCtx) || 4096,
          targetInputTokens: Number(llmForm.targetInputTokens) || 0,
          maxTokens: Number(llmForm.maxTokens) || 256,
          temperature: Number(llmForm.temperature) || 0,
          seed: Number(llmForm.seed) || 42,
          prompt: llmForm.prompt,
        }
      : {
          resolution: imgForm.resolution.trim() || '1024x1024',
          steps: Number(imgForm.steps) || 8,
          batchSize: Number(imgForm.batchSize) || 1,
          sampler: imgForm.sampler.trim() || 'Euler',
          cfg: Number(imgForm.cfg) || 1.0,
          seed: Number(imgForm.seed) || 42,
          modelName: imgForm.modelName.trim(),
          prompt: imgForm.prompt,
          workflowJson: imgForm.workflowJson,
        }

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
          targetInputTokens: Number(llmForm.targetInputTokens) || 0,
          maxTokens: Number(llmForm.maxTokens) || 256,
          temperature: Number(llmForm.temperature) || 0,
          seed: Number(llmForm.seed) || 42,
          prompt: llmForm.prompt,
        }
      : {
          resolution: imgForm.resolution.trim() || '1024x1024',
          steps: Number(imgForm.steps) || 8,
          batchSize: Number(imgForm.batchSize) || 1,
          sampler: imgForm.sampler.trim() || 'Euler',
          cfg: Number(imgForm.cfg) || 1.0,
          seed: Number(imgForm.seed) || 42,
          modelName: imgForm.modelName.trim(),
          prompt: imgForm.prompt,
          workflowJson: imgForm.workflowJson,
        }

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
  const existing = parseCfg(b.configJson)
  const nextCfg = { ...existing, ...cfgObj }

  try {
    await store.updatePresetConfig(b.id, JSON.stringify(nextCfg, null, 2))
    editorOpen.value = false
    toast.push({
      title: 'Benchmark saved',
      description: `${b.presetName} updated.`,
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
</script>

<template>
  <section class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <h1 class="gbs-page-title">Benchmarks</h1>
        <p class="gbs-page-subtitle">
          Configure LLM prompts and parameters, import ComfyUI API workflows, and tune each test before running.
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
        <AyuCard variant="panel" padding="lg">
          <div class="gbs-card-head">
            <div>
              <h2 class="gbs-section-title">Game Benchmarks</h2>
              <p class="gbs-muted-sm">Automated PresentMon frame-time capture for local games.</p>
            </div>
            <AyuBadge tone="neutral" variant="soft" mono>Coming soon</AyuBadge>
          </div>
        </AyuCard>
      </template>
    </AyuTabs>

    <!-- Structured Benchmark Editor Dialog -->
    <AyuDialog
      v-model="editorOpen"
      :title="creatingModuleType ? (creatingModuleType === 'llm' ? 'Add LLM Benchmark' : 'Add Image Benchmark') : (editingBenchmark?.presetName ?? 'Configure Benchmark')"
      :description="creatingModuleType ? 'Create a new reusable benchmark configuration.' : (editingBenchmark?.isLocked ? 'This benchmark has recorded runs and is locked from modification. Archive it or create a new benchmark.' : 'Adjust parameters and prompt template for this benchmark.')"
    >
      <div v-if="creatingModuleType" class="gbs-stack-sm" style="margin-bottom: var(--space-3)">
        <AyuInput
          v-model="newPresetName"
          label="Benchmark Name"
          :placeholder="creatingModuleType === 'llm' ? 'e.g. Llama 3.2 — Short QA' : 'e.g. SDXL Base — 1024x1024'"
          required
        />
      </div>

      <div v-if="activeDialogModule === 'llm'" class="gbs-stack">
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
              size="sm"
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
          <AyuInput v-model="llmForm.targetInputTokens" label="Input Tokens" inputmode="numeric" mono />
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

      <div v-else-if="activeDialogModule === 'comfyui'" class="gbs-stack">
        <div class="gbs-import-row">
          <input
            ref="workflowInputRef"
            type="file"
            accept=".json,application/json"
            class="gbs-hidden-file"
            @change="onWorkflowFileSelected"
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
              @click="validateDialogComfyWorkflow"
            >
              <AyuIcon name="check" size="sm" />
              Validate Workflow
            </AyuButton>
          </div>
          <span v-if="importedVars.length" class="gbs-muted-sm">
            Captured: {{ importedVars.join(' · ') }}
          </span>
        </div>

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

        <div class="gbs-form-grid">
          <AyuInput v-model="imgForm.resolution" label="Size (WxH)" mono placeholder="1024x1024" />
          <AyuInput v-model="imgForm.steps" label="Steps" inputmode="numeric" mono />
          <AyuInput v-model="imgForm.batchSize" label="Batch Size" inputmode="numeric" mono />
          <AyuInput v-model="imgForm.sampler" label="Sampler" mono placeholder="Euler" />
          <AyuInput v-model="imgForm.cfg" label="CFG Scale" inputmode="numeric" mono />
          <AyuInput v-model="imgForm.seed" label="Seed" inputmode="numeric" mono />
          <AyuInput v-model="imgForm.modelName" label="Model / Checkpoint" mono placeholder="Auto-filled from JSON" />
        </div>

        <label class="gbs-textarea-field">
          <span class="gbs-textarea-label">Positive Prompt</span>
          <textarea v-model="imgForm.prompt" class="gbs-textarea" rows="3" placeholder="Extracted from CLIPTextEncode or enter manually…" />
        </label>
      </div>

      <template #footer>
        <div class="gbs-dialog-footer">
          <div class="gbs-actions">
            <template v-if="!creatingModuleType && editingBenchmark">
              <AyuButton
                v-if="editingHasRuns || editingBenchmark.isArchived"
                variant="secondary"
                @click="toggleArchivePreset(editingBenchmark)"
              >
                <AyuIcon :name="editingBenchmark.isArchived ? 'rotateCcw' : 'inbox'" size="sm" />
                {{ editingBenchmark.isArchived ? 'Restore' : 'Archive' }}
              </AyuButton>
              <AyuButton
                v-else
                variant="destructive"
                @click="removePreset(editingBenchmark)"
              >
                <AyuIcon name="trash" size="sm" />
                Remove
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
            <AyuButton variant="ghost" @click="editorOpen = false">
              <AyuIcon name="close" size="sm" />
              Cancel
            </AyuButton>
            <AyuButton
              variant="primary"
              :disabled="!creatingModuleType && editingBenchmark?.isLocked"
              @click="saveBenchmark"
            >
              <AyuIcon name="check" size="sm" />
              {{ creatingModuleType ? 'Create Benchmark' : 'Save Benchmark' }}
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
  text-decoration: underline;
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
</style>
