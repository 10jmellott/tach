<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCallout,
  AyuCard,
  AyuCode,
  AyuDialog,
  AyuIcon,
  AyuInput,
  AyuSelect,
  AyuTable,
  AyuTabs,
  useToast,
} from '@10jmellott/ayu-radix'
import type { TableColumn } from '@10jmellott/ayu-radix/components/Table.vue'
import type { TabItem } from '@10jmellott/ayu-radix/components/Tabs.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import type { SuitePreset } from '@/types/bench'

const store = useBenchStore()
const toast = useToast()

const activeTab = ref('llm')
const testUrl = ref(store.settings.ollamaEndpoint)
const testType = ref('ollama')
const testResult = ref<string>('')
const testing = ref(false)
const inspectPreset = ref<SuitePreset | null>(null)
const inspectOpen = ref(false)
const editableJson = ref('')

const tabs = computed<TabItem[]>(() => [
  { id: 'llm', label: 'LLM Inference', icon: 'code', badge: llmPresets.value.length },
  { id: 'comfyui', label: 'ComfyUI Generative', icon: 'palette', badge: comfyPresets.value.length },
  { id: 'gaming', label: 'Gaming / PresentMon', icon: 'desktop', badge: gamingPresets.value.length },
])

const llmPresets = computed(() => store.presets.filter((p) => p.moduleType === 'llm'))
const comfyPresets = computed(() => store.presets.filter((p) => p.moduleType === 'comfyui'))
const gamingPresets = computed(() => store.presets.filter((p) => p.moduleType === 'gaming'))

function parseCfg(json: string): Record<string, unknown> {
  try {
    return JSON.parse(json) as Record<string, unknown>
  } catch {
    return {}
  }
}

const modelMatrixCols: TableColumn[] = [
  { key: 'id', label: 'Matrix ID', mono: true },
  { key: 'model', label: 'Model & Architecture' },
  { key: 'quant', label: 'Quant Target', mono: true },
  { key: 'placement', label: 'Memory Placement' },
  { key: 'focus', label: 'Evaluation Intent' },
]

const modelMatrixRows = [
  {
    id: 'LLM-Fast-Dense',
    model: 'Gemma 4 12B Unified',
    quant: 'UD-Q4_K_XL',
    placement: '100% GPU (~8–9 GB VRAM)',
    focus: 'Pure VRAM bandwidth, TTFT, and decode tok/s baseline',
  },
  {
    id: 'LLM-MoE-Primary',
    model: 'Gemma 4 26B-A4B MoE (~4B active)',
    quant: 'UD-GGUF',
    placement: '100% GPU / Cache (16 GB VRAM)',
    focus: 'Sparse MoE routing efficiency and high-throughput decode',
  },
  {
    id: 'LLM-MoE-Large',
    model: 'Qwen4-35B-A3B (~3B active)',
    quant: 'UD-GGUF',
    placement: 'Hybrid VRAM + 32 GB RAM',
    focus: 'Engram offloading, PCIe transfer latency, DDR5 interaction',
  },
  {
    id: 'LLM-Dense-Ceiling',
    model: 'Qwen 3.8 27B / Gemma 4 31B Dense',
    quant: '4-bit / UD-GGUF',
    placement: 'Partial Spillover (VRAM + DDR5)',
    focus: '16 GB VRAM overflow ceiling and spillover degradation',
  },
]

const presetCols: TableColumn[] = [
  { key: 'id', label: 'Preset ID', mono: true },
  { key: 'presetName', label: 'Preset Name' },
  { key: 'details', label: 'Locked Parameters', mono: true },
  { key: 'isLocked', label: 'Status' },
  { key: 'actions', label: 'Actions' },
]

const llmRows = computed(() =>
  llmPresets.value.map((p) => {
    const c = parseCfg(p.configJson)
    return {
      id: p.id,
      presetName: p.presetName,
      details: `in ~${c.targetInputTokens ?? '?'} · out ${c.maxTokens ?? '?'} · ctx ${c.numCtx ?? '?'} · seed ${c.seed ?? 42}`,
      isLocked: p.isLocked,
      raw: p,
    }
  })
)

const comfyRows = computed(() =>
  comfyPresets.value.map((p) => {
    const c = parseCfg(p.configJson)
    return {
      id: p.id,
      presetName: p.presetName,
      details: `${c.resolution ?? '?'} · ${c.steps ?? '?'} steps · ${c.sampler ?? '?'} · B${c.batchSize ?? 1} · ${c.precision ?? ''}`,
      isLocked: p.isLocked,
      raw: p,
    }
  })
)

const gamingRows = computed(() =>
  gamingPresets.value.map((p) => {
    const c = parseCfg(p.configJson)
    return {
      id: p.id,
      presetName: p.presetName,
      details: `${c.api ?? ''} · ${c.resolution ?? ''} · ${c.upscalerMode ?? ''} · RT ${c.rtEnabled ? 'On' : 'Off'}`,
      isLocked: p.isLocked,
      raw: p,
    }
  })
)

function openInspector(preset: SuitePreset) {
  inspectPreset.value = preset
  editableJson.value = preset.configJson
  inspectOpen.value = true
}

async function savePresetJson() {
  if (!inspectPreset.value) return
  try {
    await store.updatePresetConfig(inspectPreset.value.id, editableJson.value)
    inspectOpen.value = false
    toast.push({ title: 'Preset updated', description: `${inspectPreset.value.id} saved.`, variant: 'success' })
  } catch (err) {
    toast.push({
      title: 'Update blocked',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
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
        <h1 class="gbs-page-title">Suite Builder &amp; Locked Presets</h1>
        <p class="gbs-page-subtitle">
          Strict versioned prompts, seeds, workflows, and graphics configs. Presets lock read-only once baseline runs reference them.
        </p>
      </div>
      <div class="gbs-actions">
        <AyuBadge tone="primary" variant="soft" mono>Temp 0.0 · Seed 42</AyuBadge>
        <AyuBadge tone="info" variant="soft" mono>{{ store.presets.filter((p) => p.isLocked).length }} Locked</AyuBadge>
      </div>
    </div>

    <AyuTabs v-model="activeTab" :tabs="tabs" aria-label="Benchmark module configuration">
      <template #llm>
        <div class="gbs-stack">
          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-card-head">
              <h2 class="gbs-section-title">Local Endpoint Probe</h2>
              <AyuBadge tone="success" variant="soft">Loopback / LAN Only</AyuBadge>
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
              <AyuButton variant="primary" :loading="testing" @click="pingEndpoint">
                Test Connection
              </AyuButton>
            </div>
            <p v-if="testResult" class="gbs-probe-result">{{ testResult }}</p>
          </AyuCard>

          <AyuCard variant="elevated" padding="lg">
            <h2 class="gbs-section-title">Locked Model &amp; Quantization Matrix (16 GB VRAM + 32 GB RAM)</h2>
            <AyuTable :columns="modelMatrixCols" :rows="modelMatrixRows" compact striped />
          </AyuCard>

          <AyuCard variant="elevated" padding="lg">
            <h2 class="gbs-section-title">Standard Prompt Suite (5 Presets)</h2>
            <AyuTable :columns="presetCols" :rows="llmRows" compact>
              <template #cell-isLocked="{ value }">
                <AyuBadge :tone="value ? 'warning' : 'success'" variant="soft" mono>
                  {{ value ? 'LOCKED' : 'EDITABLE' }}
                </AyuBadge>
              </template>
              <template #cell-actions="{ row }">
                <div class="gbs-actions">
                  <AyuButton size="sm" variant="ghost" @click="openInspector(row.raw as SuitePreset)">
                    {{ row.isLocked ? 'Inspect' : 'Edit JSON' }}
                  </AyuButton>
                  <AyuButton size="sm" variant="soft" @click="() => { store.selectedPresetId = row.id; store.setActiveView('monitor'); }">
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
          <AyuCallout tone="warning" title="Hardware Precision Parity (RDNA 2 vs Ada Lovelace)">
            The <strong>RX 6950 XT</strong> (RDNA 2) lacks native hardware FP8 Tensor Cores found on the
            <strong>RTX 4080 Super</strong> (Ada Lovelace). The harness logs checkpoint SHA-256 hashes and flags
            BF16/FP16 fallback or CPU text-encoder offloading so speedups are properly contextualized.
          </AyuCallout>

          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-card-head">
              <h2 class="gbs-section-title">Modern 16 GB ComfyUI Presets</h2>
              <AyuBadge tone="info" variant="soft" mono>{{ store.settings.comfyuiEndpoint }}</AyuBadge>
            </div>
            <AyuTable :columns="presetCols" :rows="comfyRows" compact>
              <template #cell-isLocked="{ value }">
                <AyuBadge :tone="value ? 'warning' : 'success'" variant="soft" mono>
                  {{ value ? 'LOCKED' : 'EDITABLE' }}
                </AyuBadge>
              </template>
              <template #cell-actions="{ row }">
                <div class="gbs-actions">
                  <AyuButton size="sm" variant="ghost" @click="openInspector(row.raw as SuitePreset)">
                    {{ row.isLocked ? 'Inspect JSON' : 'Edit JSON' }}
                  </AyuButton>
                  <AyuButton size="sm" variant="soft" @click="() => { store.selectedPresetId = row.id; store.setActiveView('monitor'); }">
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
          <AyuCallout tone="info" title="Resolution &amp; Upscaling Isolation (PRD §11.1)">
            Never compare Native or FSR rendering on Card A against DLSS or Frame Generation on Card B in the same row.
            Capture modes support Automated Launch, Global Hotkey (<strong>{{ store.settings.globalHotkey }}</strong>), and PresentMon CSV Import.
          </AyuCallout>

          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-card-head">
              <h2 class="gbs-section-title">Game Evaluation Matrix (4 Target Titles)</h2>
              <AyuButton size="sm" variant="primary" @click="store.setActiveView('history')">
                <AyuIcon name="inbox" size="sm" />
                Import PresentMon CSV
              </AyuButton>
            </div>
            <AyuTable :columns="presetCols" :rows="gamingRows" compact>
              <template #cell-isLocked="{ value }">
                <AyuBadge :tone="value ? 'warning' : 'success'" variant="soft" mono>
                  {{ value ? 'LOCKED' : 'EDITABLE' }}
                </AyuBadge>
              </template>
              <template #cell-actions="{ row }">
                <AyuButton size="sm" variant="ghost" @click="openInspector(row.raw as SuitePreset)">
                  Inspect
                </AyuButton>
              </template>
            </AyuTable>
          </AyuCard>
        </div>
      </template>
    </AyuTabs>

    <AyuDialog
      v-model="inspectOpen"
      :title="inspectPreset ? `${inspectPreset.id} — ${inspectPreset.isLocked ? 'Locked Spec' : 'Edit Config'}` : 'Preset'"
      :description="inspectPreset?.isLocked ? 'Read-only preset referenced by baseline runs (drift protection active).' : 'Modify JSON configuration and increment schema version.'"
    >
      <div v-if="inspectPreset" class="gbs-stack">
        <AyuCode v-if="inspectPreset.isLocked" block size="sm">{{ inspectPreset.configJson }}</AyuCode>
        <textarea
          v-else
          v-model="editableJson"
          aria-label="Editable preset configuration JSON"
          class="gbs-textarea"
        />
        <div class="gbs-actions" style="justify-content: flex-end">
          <AyuButton variant="secondary" @click="inspectOpen = false">Close</AyuButton>
          <AyuButton v-if="!inspectPreset.isLocked" variant="primary" @click="savePresetJson">
            Save Configuration
          </AyuButton>
        </div>
      </div>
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
  margin: 0;
  font-family: var(--font-code);
  font-size: var(--text-code-sm);
  color: var(--text-primary);
}
</style>
