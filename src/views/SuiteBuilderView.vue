<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCard,
  AyuDialog,
  AyuIcon,
  AyuInput,
  AyuSelect,
  AyuTable,
  AyuTabs,
  useToast,
} from '@10jmellott/ayu-radix'
import type { TableColumn, TableRow } from '@10jmellott/ayu-radix/components/Table.vue'
import type { TabItem } from '@10jmellott/ayu-radix/components/Tabs.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import type { SuitePreset } from '@/types/bench'

const store = useBenchStore()
const toast = useToast()

const activeTab = ref('llm')
const testUrl = ref(store.settings.ollamaEndpoint)
const testType = ref('ollama')
const testResult = ref('')
const testing = ref(false)

const editorOpen = ref(false)
const editingBenchmark = ref<SuitePreset | null>(null)
const workflowInputRef = ref<HTMLInputElement | null>(null)
const importedVars = ref<string[]>([])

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

const llmBenchmarks = computed(() => store.presets.filter((p) => p.moduleType === 'llm'))
const imgBenchmarks = computed(() => store.presets.filter((p) => p.moduleType === 'comfyui'))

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

const llmCols: TableColumn[] = [
  { key: 'name', label: 'Benchmark' },
  { key: 'model', label: 'Model', mono: true },
  { key: 'context', label: 'Context', mono: true },
  { key: 'inputTokens', label: 'Input Tokens', mono: true },
  { key: 'maxTokens', label: 'Max Output', mono: true },
  { key: 'endpoint', label: 'Endpoint', mono: true },
  { key: 'actions', label: '' },
]

const llmRows = computed<TableRow[]>(() =>
  llmBenchmarks.value.map((p) => {
    const c = parseCfg(p.configJson)
    return {
      id: p.id,
      name: p.presetName,
      model: c.modelName ? String(c.modelName) : '-',
      context: c.numCtx ? String(c.numCtx) : '-',
      inputTokens: c.targetInputTokens ? String(c.targetInputTokens) : '-',
      maxTokens: c.maxTokens ? String(c.maxTokens) : '-',
      endpoint: c.endpointType ? String(c.endpointType) : '-',
      isLocked: p.isLocked,
      raw: p,
    }
  })
)

const imgCols: TableColumn[] = [
  { key: 'name', label: 'Benchmark' },
  { key: 'size', label: 'Size', mono: true },
  { key: 'steps', label: 'Steps', mono: true },
  { key: 'batch', label: 'Batch', mono: true },
  { key: 'sampler', label: 'Sampler', mono: true },
  { key: 'actions', label: '' },
]

const imgRows = computed<TableRow[]>(() =>
  imgBenchmarks.value.map((p) => {
    const c = parseCfg(p.configJson)
    return {
      id: p.id,
      name: p.presetName,
      size: c.resolution ? String(c.resolution) : '-',
      steps: c.steps ? String(c.steps) : '-',
      batch: c.batchSize ? String(c.batchSize) : '1',
      sampler: c.sampler ? String(c.sampler) : '-',
      isLocked: p.isLocked,
      raw: p,
    }
  })
)

function openEditor(preset: SuitePreset) {
  editingBenchmark.value = preset
  importedVars.value = []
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
      workflowJson: c.workflowJson ? String(c.workflowJson) : '',
    })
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

async function saveBenchmark() {
  const b = editingBenchmark.value
  if (!b) return
  const existing = parseCfg(b.configJson)
  const nextCfg =
    b.moduleType === 'llm'
      ? {
          ...existing,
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
          ...existing,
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
            </div>
            <AyuTable :columns="llmCols" :rows="llmRows" compact striped>
              <template #cell-actions="{ row }">
                <div class="gbs-actions">
                  <AyuButton size="sm" variant="ghost" @click="openEditor(row.raw as SuitePreset)">
                    Configure
                  </AyuButton>
                  <AyuButton
                    size="sm"
                    variant="soft"
                    @click="() => { store.selectedPresetId = row.id; store.setActiveView('monitor') }"
                  >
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
                <p class="gbs-muted-sm">Measures generation time, iterations per second, and peak VRAM. Import a ComfyUI API JSON to auto-capture its parameters.</p>
              </div>
            </div>
            <AyuTable :columns="imgCols" :rows="imgRows" compact striped>
              <template #cell-actions="{ row }">
                <div class="gbs-actions">
                  <AyuButton size="sm" variant="ghost" @click="openEditor(row.raw as SuitePreset)">
                    Configure
                  </AyuButton>
                  <AyuButton
                    size="sm"
                    variant="soft"
                    @click="() => { store.selectedPresetId = row.id; store.setActiveView('monitor') }"
                  >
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
      :title="editingBenchmark?.presetName ?? 'Configure Benchmark'"
      :description="editingBenchmark?.isLocked ? 'This benchmark has recorded runs and is locked from modification.' : 'Adjust parameters and prompt template for this benchmark.'"
    >
      <div v-if="editingBenchmark?.moduleType === 'llm'" class="gbs-stack">
        <div class="gbs-template-row">
          <span class="gbs-eyebrow">Built-in Prompts</span>
          <div class="gbs-actions">
            <AyuButton
              v-for="tpl in BUILT_IN_PROMPTS"
              :key="tpl.id"
              size="sm"
              variant="secondary"
              @click="applyPromptTemplate(tpl)"
            >
              {{ tpl.label }}
            </AyuButton>
          </div>
        </div>

        <div class="gbs-form-grid">
          <AyuInput v-model="llmForm.modelName" label="Model Name" mono placeholder="e.g. gemma-4-12b-unified" />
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

        <label class="gbs-textarea-field">
          <span class="gbs-textarea-label">Prompt</span>
          <textarea v-model="llmForm.prompt" class="gbs-textarea" rows="5" placeholder="Enter benchmark prompt…" />
        </label>
      </div>

      <div v-else-if="editingBenchmark?.moduleType === 'comfyui'" class="gbs-stack">
        <div class="gbs-import-row">
          <input
            ref="workflowInputRef"
            type="file"
            accept=".json,application/json"
            class="gbs-hidden-file"
            @change="onWorkflowFileSelected"
          />
          <AyuButton type="button" variant="secondary" @click="triggerWorkflowImport">
            Import ComfyUI API JSON
          </AyuButton>
          <span v-if="importedVars.length" class="gbs-muted-sm">
            Captured: {{ importedVars.join(' · ') }}
          </span>
        </div>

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
        <div class="gbs-actions">
          <AyuButton variant="ghost" @click="editorOpen = false">Cancel</AyuButton>
          <AyuButton
            variant="primary"
            :disabled="editingBenchmark?.isLocked"
            @click="saveBenchmark"
          >
            Save Benchmark
          </AyuButton>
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

.gbs-template-row,
.gbs-import-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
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
