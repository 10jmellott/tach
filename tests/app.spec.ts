import { describe, expect, it, beforeEach, afterEach, vi } from 'vitest'
import { mount, flushPromises, enableAutoUnmount } from '@vue/test-utils'
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join, resolve } from 'node:path'
import App from '@/App.vue'
import ImageDiffSlider from '@/components/ImageDiffSlider.vue'
import { setActiveView, useBenchStore } from '@/composables/useBenchStore'
import { bridge } from '@/services/tauriBridge'
import {
  applyComfyFieldEdits,
  isSeedFieldName,
  parseComfyWorkflowNodes,
  presetHasRandomSeeds,
  summarizeComfyWorkflow,
} from '@/utils/comfyWorkflow'
import {
  computeInternalResolution,
  formatAutoBenchmarkName,
  formatUpscalerBadge,
  getApiAvailability,
  isNativeRasterPreset,
  parseNativeBenchConfig,
} from '@/utils/gamingBench'
import { exportProfileReport } from '@/utils/profileExport'

enableAutoUnmount(afterEach)

function collectFiles(dir: string, exts: string[]): string[] {
  const results: string[] = []
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry)
    const st = statSync(full)
    if (st.isDirectory()) {
      results.push(...collectFiles(full, exts))
    } else if (exts.some((ext) => full.endsWith(ext))) {
      results.push(full)
    }
  }
  return results
}

describe('Tach UI & Design System Contracts', () => {
  beforeEach(() => {
    window.localStorage.clear()
    setActiveView('dashboard')
    useBenchStore().catalogTab = 'builder'
    useBenchStore().settingsDirty = false
    useBenchStore().nativeGraphicsProbe = null
    useBenchStore().nativeGraphicsProbeError = null
    useBenchStore().registerSettingsSaveHandler(null)
  })

  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('mounts Tach AppShell, renders active-card Overview, and switches across all 7 views with Tach titles', async () => {
    const wrapper = mount(App)
    await flushPromises()

    expect(wrapper.text()).toContain('Tach')
    expect(wrapper.text()).toContain('Active System Overview')
    expect(wrapper.text()).not.toContain('Measured Performance')
    expect(wrapper.text()).not.toContain('Pre-Swap Execution Checklist')
    expect(document.title).toBe('Overview | Tach')

    const navTargets: Array<{ label: string; heading: string; title: string }> = [
      { label: 'Run', heading: 'Run Benchmarks', title: 'Run | Tach' },
      { label: 'Benchmarks', heading: 'Benchmarks', title: 'Benchmarks | Tach' },
      { label: 'Results', heading: 'Results & Run History', title: 'Results | Tach' },
      { label: 'Hardware', heading: 'Hardware Catalog & Profiles', title: 'Hardware | Tach' },
      { label: 'Compare', heading: 'Compare Profiles', title: 'Compare | Tach' },
      { label: 'Settings', heading: 'Settings', title: 'Settings | Tach' },
      { label: 'Overview', heading: 'Active System Overview', title: 'Overview | Tach' },
    ]

    for (const target of navTargets) {
      const btn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().trim().startsWith(target.label))
      expect(btn, `Missing sidebar nav button for ${target.label}`).toBeTruthy()
      await btn!.trigger('click')
      await flushPromises()
      expect(wrapper.text()).toContain(target.heading)
      expect(document.title).toBe(target.title)
    }
  })

  it('loads seeded hardware catalog counts, filters GPUs by vendor, detects socket mismatch, and shows new profile on Overview', async () => {
    const wrapper = mount(App)
    await flushPromises()

    const hwBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Hardware'))
    await hwBtn!.trigger('click')
    await flushPromises()

    // Switch to GPUs tab and filter to Intel (scoped to GPUs tabpanel since AyuTabs uses v-show)
    const gpuTab = wrapper.findAll('[role="tab"]').find((el) => el.text().trim().startsWith('GPUs'))
    expect(gpuTab).toBeTruthy()
    await gpuTab!.trigger('click')
    await flushPromises()
    const gpuPanel = wrapper.find('[id$="-panel-gpus"]')
    expect(gpuPanel.exists()).toBe(true)
    expect(gpuPanel.text()).toContain('Arc B580')

    const gpuVendorTrigger = gpuPanel.find('[role="combobox"]')
    expect(gpuVendorTrigger.exists()).toBe(true)
    await gpuVendorTrigger.trigger('click')
    await flushPromises()
    const intelOpt = gpuPanel.findAll('[role="option"]').find((el) => el.text().trim() === 'Intel')
    expect(intelOpt).toBeTruthy()
    await intelOpt!.trigger('click')
    await flushPromises()
    expect(gpuPanel.text()).toContain('Intel Arc B580')
    expect(gpuPanel.text()).not.toContain('NVIDIA GeForce RTX 5090')

    // Click Build Profile on Intel Arc B580 row -> auto-fills Profile Builder
    const arcRow = gpuPanel.findAll('tr').find((tr) => tr.text().includes('Intel Arc B580'))
    expect(arcRow).toBeTruthy()
    await arcRow!.find('button').trigger('click')
    await flushPromises()

    const builderPanel = wrapper.find('[id$="-panel-builder"]')
    expect(builderPanel.exists()).toBe(true)
    expect(builderPanel.text()).toContain('1. Identity & Test Conditions')

    // Select an AM5 CPU and an LGA1851 chipset -> live mismatch warning appears
    const pickCustomOption = async (panel: typeof builderPanel, labelText: string, optionSubstring: string) => {
      const label = panel.findAll('label').find((l) => l.text().includes(labelText))
      expect(label).toBeTruthy()
      const triggerId = label!.attributes('for')
      const trigger = panel.find(`#${triggerId}`)
      expect(trigger.exists()).toBe(true)
      await trigger.trigger('click')
      await flushPromises()
      const option = panel.findAll('[role="option"]').find((o) => o.text().includes(optionSubstring))
      expect(option).toBeTruthy()
      await option!.trigger('click')
      await flushPromises()
    }

    await pickCustomOption(builderPanel, 'Pick CPU from Seeded Catalog', 'Ryzen 7 9800X3D')
    await pickCustomOption(builderPanel, 'Pick Motherboard Chipset from Catalog', 'Z890')
    expect(builderPanel.text()).toContain('CPU / Chipset Socket Mismatch')

    // Save the profile with auto-filled GPU specs and verify Overview shows it with empty-run state
    await builderPanel.find('form').trigger('submit')
    await flushPromises()

    const overviewBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Overview'))
    await overviewBtn!.trigger('click')
    await flushPromises()
    expect(wrapper.text()).toContain('Intel')
    expect(wrapper.text()).toContain('Battlemage')
    expect(wrapper.text()).not.toContain('Measured Performance')
  })

  it('switches tri-mode Ayu appearance across light, mirage, and dark', async () => {
    const wrapper = mount(App)
    await flushPromises()

    const themeButtons = wrapper.findAll('button[aria-label="Light"], button[aria-label="Mirage"], button[aria-label="Dark"]')
    expect(themeButtons.length).toBeGreaterThanOrEqual(3)

    for (const [label, expected] of [
      ['Light', 'light'],
      ['Dark', 'dark'],
      ['Mirage', 'mirage'],
    ] as const) {
      const btn = wrapper.find(`button[aria-label="${label}"]`)
      expect(btn.exists()).toBe(true)
      await btn.trigger('click')
      await flushPromises()
      expect(wrapper.find('.ayu-theme-root').attributes('data-theme')).toBe(expected)
    }
  })

  it('shows locked presets in Suites as read-only inspect actions', async () => {
    const wrapper = mount(App)
    await flushPromises()

    const suiteBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Benchmarks'))
    await suiteBtn!.trigger('click')
    await flushPromises()

    expect(wrapper.text()).toContain('LLM Benchmarks')
    expect(wrapper.text()).toContain('Run')
  })

  it('renders Compare Parity Matrix, Swap Checklist tab, and ImageDiffSlider', async () => {
    const wrapper = mount(App)
    await flushPromises()

    const compareBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Compare'))
    await compareBtn!.trigger('click')
    await flushPromises()

    expect(wrapper.text()).toContain('No shared presets between selected profiles')

    const checklistTab = wrapper.findAll('[role="tab"]').find((el) => el.text().includes('Swap Checklist'))
    expect(checklistTab).toBeTruthy()
    await checklistTab!.trigger('click')
    await flushPromises()
    expect(wrapper.text()).toContain('GPU Swap Checklist')

    const diffWrapper = mount(ImageDiffSlider, {
      props: {
        baselineLabel: 'Radeon RX 6950 XT',
        challengerLabel: 'GeForce RTX 4080 Super',
      },
    })
    const slider = diffWrapper.find('input[type="range"]')
    expect(slider.exists()).toBe(true)
    await slider.setValue('72')
    expect(diffWrapper.text()).toContain('72%')
  })

  it('enforces Ayu Radix invariants: zero raw hex literals and zero external CDN URLs in src/', () => {
    const srcDir = resolve(process.cwd(), 'src')
    const files = collectFiles(srcDir, ['.vue', '.css'])
    expect(files.length).toBeGreaterThan(8)

    const hexRegex = /#[0-9a-fA-F]{3,8}\b/g
    const externalFontRegex = /fonts\.googleapis\.com|fonts\.gstatic\.com|cdn\.jsdelivr\.net|unpkg\.com/i

    for (const file of files) {
      const content = readFileSync(file, 'utf8')
      const hexMatches = content.match(hexRegex)
      expect(hexMatches, `Raw hex color found in ${file}: ${hexMatches?.join(', ')}`).toBeNull()
      expect(externalFontRegex.test(content), `External CDN URL found in ${file}`).toBe(false)
    }
  })

  it('hides Overview telemetry graphs when data is not real unless simulating', async () => {
    const wrapper = mount(App)
    await flushPromises()

    const store = useBenchStore()
    const origProvider = store.settings.sensorProvider
    const origHistory = [...store.telemetryHistory]

    try {
      // Simulation mode enabled -> telemetry strip visible
      store.settings.sensorProvider = 'simulated'
      await flushPromises()
      expect(wrapper.text()).toContain('Core Temp')
      expect(wrapper.text()).toContain('Board Power')
      expect(wrapper.text()).toContain('VRAM Usage')
      expect(wrapper.text()).toContain('Core Clock')

      // Not simulating, simulated sample -> hidden
      store.settings.sensorProvider = 'auto'
      await flushPromises()
      expect(wrapper.text()).not.toContain('Core Temp')
      expect(wrapper.text()).not.toContain('Board Power')
      expect(wrapper.text()).not.toContain('VRAM Usage')
      expect(wrapper.text()).not.toContain('Core Clock')

      // Not simulating, no telemetry samples -> hidden
      store.telemetryHistory = []
      await flushPromises()
      expect(wrapper.text()).not.toContain('Core Temp')

      // Not simulating, real sensor provider sample -> visible
      store.telemetryHistory = [{
        ...origHistory[0]!,
        provider: 'nvml',
      }]
      await flushPromises()
      expect(wrapper.text()).toContain('Core Temp')
      expect(wrapper.text()).toContain('Board Power')
      expect(wrapper.text()).toContain('VRAM Usage')
      expect(wrapper.text()).toContain('Core Clock')
    } finally {
      store.settings.sensorProvider = origProvider
      store.telemetryHistory = origHistory
    }
  })

  it('shows Ollama dropdown, flags missing Ollama models with Pull button, and keeps Built-in Prompts above the Prompt box', async () => {
    vi.spyOn(bridge, 'testSingleEndpoint').mockResolvedValue({
      endpointUrl: 'http://127.0.0.1:11434',
      serviceType: 'ollama',
      reachable: true,
      latencyMs: 12,
      details: 'Connected (2 model(s) listed)',
      modelsOrStats: ['gemma-4-12b-unified:latest', 'llama3.2:latest'],
    })
    const pullSpy = vi.spyOn(bridge, 'pullOllamaModel').mockResolvedValue('Pulled model')

    const wrapper = mount(App, { attachTo: document.body })
    await flushPromises()

    const store = useBenchStore()
    const createdLlm = await store.createPreset(
      'llm',
      'Code Gen Test',
      JSON.stringify({ modelName: 'gemma-4-26b-a4b-moe', endpointType: 'ollama', numCtx: 4096, targetInputTokens: 400, maxTokens: 768, prompt: 'Test' })
    )
    await flushPromises()

    try {
      const suiteBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Benchmarks'))
      await suiteBtn!.trigger('click')
      await flushPromises()

      // gemma-4-26b-a4b-moe is not in mocked Ollama models -> flagged as Missing model with destructive Pull and no Run button
      expect(wrapper.text()).toContain('Missing model')
      const codeGenRow = wrapper.findAll('tr').find((tr) => tr.text().includes('Code Gen Test'))
      expect(codeGenRow).toBeTruthy()
      const pullBtn = codeGenRow!.findAll('button').find((b) => b.text().trim() === 'Pull')
      expect(pullBtn).toBeTruthy()
      expect(pullBtn!.classes()).toContain('ayu-btn--destructive')
      expect(codeGenRow!.findAll('button').find((b) => b.text().trim() === 'Run')).toBeUndefined()
      await pullBtn!.trigger('click')
      await flushPromises()
      expect(pullSpy).toHaveBeenCalledTimes(1)

      // Open Configure dialog by clicking the row name (Configure/Archive/Remove buttons are hidden outside)
      expect(codeGenRow!.findAll('button').find((b) => b.text().trim() === 'Configure')).toBeUndefined()
      await codeGenRow!.trigger('click')
      await flushPromises()

      // Verify Built-in Prompts sits inside the Prompt field directly above the textarea
      const textarea = document.body.querySelector('#llm-prompt-textarea')
      expect(textarea).toBeTruthy()
      const promptContainer = textarea!.parentElement
      expect(promptContainer?.textContent).toContain('Built-in Prompts')
      expect(promptContainer?.textContent).toContain('Short QA')

      // Verify missing model callout and Ollama dropdown exist in dialog
      expect(document.body.textContent).toContain('Model not installed in Ollama')
      const comboboxes = Array.from(document.body.querySelectorAll('[role="combobox"]'))
      expect(comboboxes.length).toBeGreaterThanOrEqual(2)
    } finally {
      await store.deletePreset(createdLlm.id)
    }
  })

  it('flags ComfyUI benchmarks with missing models returned from validation API', async () => {
    vi.spyOn(bridge, 'validateComfyUiWorkflows').mockImplementation(async (_url, workflows) =>
      workflows.map((w, idx) =>
        idx === 0
          ? {
              id: w.id,
              status: 'missing_models',
              missingModels: [
                {
                  nodeId: '4',
                  classType: 'CheckpointLoaderSimple',
                  inputName: 'ckpt_name',
                  modelName: 'zimage_turbo.safetensors',
                },
              ],
              missingNodes: [],
              details: 'Missing model(s): zimage_turbo.safetensors',
            }
          : {
              id: w.id,
              status: 'valid',
              missingModels: [],
              missingNodes: [],
              details: 'All workflow nodes and models are available.',
            }
      )
    )

    const wrapper = mount(App)
    await flushPromises()

    const store = useBenchStore()
    const createdImg = await store.createPreset(
      'comfyui',
      'Comfy Validation Test',
      JSON.stringify({
        workflowJson: JSON.stringify({
          '4': { class_type: 'CheckpointLoaderSimple', inputs: { ckpt_name: 'zimage_turbo.safetensors' } },
        }),
      })
    )
    await flushPromises()

    try {
      const suiteBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Benchmarks'))
      await suiteBtn!.trigger('click')
      await flushPromises()

      const imgTab = wrapper.findAll('[role="tab"]').find((el) => el.text().includes('Image (ComfyUI)'))
      await imgTab!.trigger('click')
      await flushPromises()

      expect(wrapper.text()).toContain('Missing 1 model(s)')
      expect(wrapper.text()).toContain('Validate Models')
    } finally {
      await store.deletePreset(createdImg.id)
    }
  })

  it('exposes dynamic ComfyUI workflow inputs grouped by node and writes edits back to JSON', () => {
    const kreaSample = JSON.stringify({
      '49': {
        class_type: 'ResolutionSelector',
        _meta: { title: 'Resolution Selector' },
        inputs: {
          aspect_ratio: '2:3 (Portrait Photo)',
          megapixels: 1,
          multiple: 8,
        },
      },
      '30:3': {
        class_type: 'KSampler',
        _meta: { title: 'KSampler' },
        inputs: {
          seed: 810905377228938,
          steps: 8,
          cfg: 1,
          sampler_name: 'euler',
          model: ['30:22', 0],
        },
      },
      '30:19': {
        class_type: 'PrimitiveStringMultiline',
        _meta: { title: 'Text String (User Prompt)' },
        inputs: {
          value: 'A surreal digital illustration showing a human hand holding a martini glass.',
        },
      },
      '30:23': {
        class_type: 'PrimitiveBoolean',
        _meta: { title: 'Boolean (Enable LoRA?)' },
        inputs: { value: false },
      },
      '51': {
        class_type: 'PreviewImage',
        _meta: { title: 'Preview Image' },
        inputs: { images: ['30:8', 0] },
      },
    })

    const groups = parseComfyWorkflowNodes(kreaSample)
    // Node 51 only has a link input, so it should be skipped.
    expect(groups.map((g) => g.nodeId)).toEqual(['49', '30:3', '30:19', '30:23'])

    const ksampler = groups.find((g) => g.nodeId === '30:3')!
    // Link input `model` should be excluded; scalar inputs exposed.
    expect(ksampler.fields.map((f) => f.inputName)).toEqual(['seed', 'steps', 'cfg', 'sampler_name'])
    ksampler.fields.find((f) => f.inputName === 'steps')!.stringValue = '12'

    const loraToggle = groups.find((g) => g.nodeId === '30:23')!
    expect(loraToggle.fields[0]!.valueType).toBe('boolean')
    loraToggle.fields[0]!.boolValue = true

    const updatedJson = applyComfyFieldEdits(kreaSample, groups)
    const parsed = JSON.parse(updatedJson)
    expect(parsed['30:3'].inputs.steps).toBe(12)
    expect(parsed['30:3'].inputs.model).toEqual(['30:22', 0])
    expect(parsed['30:23'].inputs.value).toBe(true)

    const summary = summarizeComfyWorkflow(updatedJson)
    expect(summary.resolution).toBe('2:3 · 1MP')
    expect(summary.steps).toBe(12)
    expect(summary.sampler).toBe('euler')
    expect(summary.seed).toBe(810905377228938)
    expect(summary.prompt).toContain('martini glass')
  })

  it('moves Archive/Remove into modal and supports Duplicate, Archive, and Restore', async () => {
    const wrapper = mount(App, { attachTo: document.body })
    await flushPromises()

    const store = useBenchStore()
    const createdLlm = await store.createPreset(
      'llm',
      'Short QA Test',
      JSON.stringify({ modelName: 'test-model', endpointType: 'ollama', numCtx: 2048, targetInputTokens: 100, maxTokens: 256, prompt: 'Test' })
    )
    // Mark as archived-eligible by giving it a simulated run in store.runs
    store.runs.push({
      id: 'run-lock-fixture',
      profileId: store.activeProfileId || 'p1',
      presetId: createdLlm.id,
      profileLabel: 'Test',
      presetName: createdLlm.presetName,
      moduleType: 'llm',
      status: 'completed',
      isWarmup: false,
      iterationIndex: 1,
      startedAtUtc: '2026-12-27T20:00:00.000Z',
      endedAtUtc: '2026-12-27T20:00:01.000Z',
      primaryMetricLabel: 'tok/s',
      primaryMetricValue: 50,
      efficiencyLabel: 'tok/s/W',
      efficiencyValue: 0.2,
      cvPct: 1.0,
      errorMessage: null,
    })
    await flushPromises()

    const suiteBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Benchmarks'))
    await suiteBtn!.trigger('click')
    await flushPromises()

    // Add a new unused LLM benchmark
    const addBtn = wrapper.findAll('button').find((b) => b.text().includes('Add LLM Benchmark'))
    expect(addBtn).toBeTruthy()
    await addBtn!.trigger('click')
    await flushPromises()

    const nameInput = Array.from(document.body.querySelectorAll('input')).find(
      (i) => i.getAttribute('placeholder')?.includes('Llama 3.2')
    ) as HTMLInputElement | undefined
    expect(nameInput).toBeTruthy()
    nameInput!.value = 'Custom Test LLM'
    nameInput!.dispatchEvent(new Event('input', { bubbles: true }))
    await flushPromises()

    const createBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Create Benchmark'
    )
    expect(createBtn).toBeTruthy()
    createBtn!.click()
    await flushPromises()
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Custom Test LLM'))).toBeTruthy()

    // Row actions should NOT contain Archive, Remove, or Configure
    const customRow = wrapper.findAll('tr').find((tr) => tr.text().includes('Custom Test LLM'))
    expect(customRow!.findAll('button').find((b) => b.text().trim() === 'Archive')).toBeUndefined()
    expect(customRow!.findAll('button').find((b) => b.text().trim() === 'Remove')).toBeUndefined()
    expect(customRow!.findAll('button').find((b) => b.text().trim() === 'Configure')).toBeUndefined()

    // Open modal for unused benchmark -> shows Remove, NOT Archive
    await customRow!.trigger('click')
    await flushPromises()
    const removeModalBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Remove'
    )
    const archiveModalBtnForUnused = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Archive'
    )
    expect(removeModalBtn).toBeTruthy()
    expect(archiveModalBtnForUnused).toBeUndefined()
    // First click requires confirmation
    removeModalBtn!.click()
    await flushPromises()
    const confirmRemoveBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Confirm Delete'
    )
    expect(confirmRemoveBtn).toBeTruthy()
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Custom Test LLM'))).toBeTruthy()
    confirmRemoveBtn!.click()
    await flushPromises()
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Custom Test LLM'))).toBeUndefined()

    // Open modal for benchmark with runs -> shows Archive and Duplicate, NOT Remove
    const shortQaRow = wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA Test'))
    expect(shortQaRow).toBeTruthy()
    await shortQaRow!.trigger('click')
    await flushPromises()
    const duplicateModalBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Duplicate'
    )
    expect(duplicateModalBtn).toBeTruthy()
    duplicateModalBtn!.click()
    await flushPromises()
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA Test (Copy)'))).toBeTruthy()
    // Duplicated copy opens unlocked, showing Remove instead of Archive (two-click confirm)
    const copyRemoveBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Remove'
    )
    expect(copyRemoveBtn).toBeTruthy()
    copyRemoveBtn!.click()
    await flushPromises()
    const confirmCopyRemoveBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Confirm Delete'
    )
    expect(confirmCopyRemoveBtn).toBeTruthy()
    confirmCopyRemoveBtn!.click()
    await flushPromises()
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('(Copy)'))).toBeUndefined()

    // Re-open benchmark with runs -> Archive it (two-click confirm)
    await shortQaRow!.trigger('click')
    await flushPromises()
    const archiveModalBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Archive'
    )
    const removeModalBtnForLocked = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Remove'
    )
    expect(archiveModalBtn).toBeTruthy()
    expect(removeModalBtnForLocked).toBeUndefined()
    archiveModalBtn!.click()
    await flushPromises()
    const confirmArchiveBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Confirm Archive'
    )
    expect(confirmArchiveBtn).toBeTruthy()
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA Test'))).toBeTruthy()
    confirmArchiveBtn!.click()
    await flushPromises()
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA Test'))).toBeUndefined()
    expect(wrapper.text()).toContain('Show archived (1)')

    // Verify it is hidden in Run view
    const runBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().trim().startsWith('Run'))
    await runBtn!.trigger('click')
    await flushPromises()
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA Test'))).toBeUndefined()

    // Go back to Benchmarks, toggle Show archived, open modal and restore
    await suiteBtn!.trigger('click')
    await flushPromises()
    const showArchivedSwitch = wrapper.find('[role="switch"]')
    await showArchivedSwitch.trigger('click')
    await flushPromises()
    const archivedRow = wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA Test'))
    expect(archivedRow).toBeTruthy()
    expect(archivedRow!.text()).toContain('Archived')

    await archivedRow!.trigger('click')
    await flushPromises()
    const restoreModalBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Restore'
    )
    expect(restoreModalBtn).toBeTruthy()
    restoreModalBtn!.click()
    await flushPromises()
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA Test'))).toBeTruthy()

    // Clean up fixture
    store.runs = store.runs.filter((r) => r.id !== 'run-lock-fixture')
    await store.deletePreset(createdLlm.id)
  })

  it('deletes a recorded run from the Run Detail drawer in History', async () => {
    const wrapper = mount(App, { attachTo: document.body })
    await flushPromises()

    const store = useBenchStore()
    // Seed a run via PresentMon CSV import
    await store.importPresentMonCsv({
      profileId: store.activeProfileId,
      presetId: 'IMPORT-GAME-CSV',
      gameTitle: 'Path of Exile 2 Delete Test',
      api: 'DirectX 12',
      resolution: '3840x2160',
      presetLabel: 'High',
      upscalerMode: 'Native (100%)',
      rtEnabled: false,
      avgPowerW: 300,
      csvContent: 'MsBetweenPresents\n12.5\n12.8\n12.2',
    })
    await flushPromises()

    const resultsBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Results'))
    await resultsBtn!.trigger('click')
    await flushPromises()

    const runRow = wrapper.findAll('tr').find((tr) => tr.text().includes('IMPORT-GAME-CSV'))
    expect(runRow).toBeTruthy()
    await runRow!.trigger('click')
    await flushPromises()

    const deleteBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Delete Run'
    )
    expect(deleteBtn).toBeTruthy()
    deleteBtn!.click()
    await flushPromises()

    const confirmDeleteBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Confirm Delete'
    )
    expect(confirmDeleteBtn).toBeTruthy()
    confirmDeleteBtn!.click()
    await flushPromises()

    expect(wrapper.text()).toContain('Results & Run History')
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('IMPORT-GAME-CSV'))).toBeUndefined()
  })

  it('shows Endpoints in sidebar below the active card and probes on startup and every 60s', async () => {
    vi.useFakeTimers()
    const checkSpy = vi.spyOn(bridge, 'checkEndpoints').mockResolvedValue([])
    try {
      const wrapper = mount(App)
      await flushPromises()

      const sidebar = wrapper.find('.gbs-sidebar')
      expect(sidebar.text()).toContain('Endpoints')
      expect(sidebar.text()).toContain('Ollama')
      expect(sidebar.text()).toContain('ComfyUI')
      expect(wrapper.text()).not.toContain('Probe Endpoints')

      expect(checkSpy).toHaveBeenCalledTimes(1)

      await vi.advanceTimersByTimeAsync(60_000)
      await flushPromises()
      expect(checkSpy).toHaveBeenCalledTimes(2)
    } finally {
      vi.useRealTimers()
    }
  })

  it('queues multiple selected LLM benchmarks, shows live output and step progress, navigates to Results, and opens Run Detail drawer', async () => {
    const store = useBenchStore()
    const startedIds: string[] = []
    const recordedRuns: Array<{
      id: string
      profileId: string
      profileLabel: string
      presetId: string
      presetName: string
      moduleType: 'llm'
      status: 'completed'
      isWarmup: boolean
      iterationIndex: number
      startedAtUtc: string
      endedAtUtc: string
      primaryMetricLabel: string
      primaryMetricValue: number
      efficiencyLabel: string
      efficiencyValue: number
      cvPct: number | null
      errorMessage: string | null
    }> = []

    const sha256 = 'c000129d5ff7782ce77081f59e079c8ad8ba03a3ad1cab1114c504b5f233e923'
    vi.spyOn(bridge, 'listRuns').mockImplementation(async () => [...recordedRuns])
    vi.spyOn(bridge, 'getRunDetail').mockImplementation(async (id) => {
      const preset = store.presets.find((p) => p.moduleType === 'llm')!
      return {
        run: {
          id,
          profileId: store.activeProfileId,
          presetId: preset.id,
          status: 'completed',
          isWarmup: false,
          iterationIndex: 1,
          startedAtUtc: '2026-12-27T21:02:00.000Z',
          endedAtUtc: '2026-12-27T21:02:01.000Z',
          idlePowerW: 34,
          idleTempC: 41.2,
          errorMessage: null,
        },
        profile: store.activeProfile!,
        preset,
        llmSamples: [{
        id: 1,
        runId: id,
        endpointType: 'ollama',
        modelName: 'eriktonon/qwen3.8-uncensored:9b',
        quantLabel: 'Q4_K_M',
        backendTag: 'CUDA',
        promptTokens: 160,
        outputTokens: 64,
        ttftMs: 51.1,
        tpotMeanMs: 11.79,
        tpotP95Ms: 13.5,
        prefillTps: 4117.66,
        decodeTps: 84.82,
        coldLoadMs: 3.1,
        totalMs: 804.6,
        peakVramMb: 6100,
        ramSpilloverFlag: false,
        outputSha256: sha256,
      }],
      comfyuiSamples: [],
      gamingCaptures: [],
      telemetrySamples: [],
      }
    })

    vi.spyOn(bridge, 'startRun').mockImplementation(async (profileId, presetId, dryRun) => {
      expect(dryRun).toBe(false)
      startedIds.push(presetId)
      return {
        phase: 'measured_run',
        runId: `run-${presetId}`,
        profileId,
        presetId,
        iteration: 1,
        totalIterations: 1,
        progressPct: 60,
        message: `Measured iteration 1/1 — ${presetId}…`,
        dryRun,
        currentStep: 12,
        totalSteps: 64,
        latestTtftMs: 51.1,
        latestDecodeTps: 84.8,
        updatedAtUtc: new Date().toISOString(),
      }
    })

    const wrapper = mount(App, { attachTo: document.body })
    await flushPromises()

    if (!store.activeProfile) {
      await store.createProfile({
        label: 'Local GPU',
        gpuVendor: 'NVIDIA',
        gpuName: 'Test GPU',
        vramMb: 16384,
        driverVersion: '570.00',
        vbios: null,
        cpuName: 'Test CPU',
        ramGb: 32,
        rebarEnabled: true,
        hagsEnabled: true,
        monitorConfigJson: '{}',
        ambientTempC: 22,
        notes: null,
        gpuCatalogId: null,
        gpuArchitecture: null,
        gpuMemoryType: null,
        gpuMemoryBusBit: null,
        gpuMemoryBandwidthGbps: null,
        gpuPcieInterface: null,
        gpuTdpW: null,
        gpuFp8Native: false,
        cpuCatalogId: null,
        cpuVendor: null,
        cpuArchitecture: null,
        cpuSocket: null,
        cpuCores: null,
        cpuThreads: null,
        chipsetId: null,
        chipsetName: null,
        motherboardModel: null,
        biosVersion: null,
        ramCatalogId: null,
        ramType: null,
        ramSpeedMts: null,
        ramTimings: null,
        ramChannels: null,
        ramEcc: false,
        storageSpec: null,
        psuSpec: null,
        osVersion: null,
        powerPlan: null,
        chassisCooling: null,
      })
      await flushPromises()
    }

    // Create two LLM presets for this test (no default LLM presets are seeded).
    const firstPreset = await store.createPreset('llm', 'Queue First LLM', JSON.stringify({ modelName: 'test-model', endpointType: 'ollama' }))
    const secondPreset = await store.createPreset('llm', 'Queue Second LLM', JSON.stringify({ modelName: 'test-model', endpointType: 'ollama' }))
    await flushPromises()

    // Start queue of 2 benchmarks directly (as RunMonitorView's Start Run does with multi-select)
    store.selectedPresetId = firstPreset.id
    const runNavBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().trim().startsWith('Run'))
    await runNavBtn!.trigger('click')
    await flushPromises()

    await store.startRunQueue(store.activeProfileId, [firstPreset.id, secondPreset.id], false)
    store.tokenOutputBuffer = '- **Memory Bandwidth Bottleneck**: During decoding, the model reads weights from VRAM.'
    await flushPromises()

    // Active run view shows live step count, live metrics, and live output text
    expect(startedIds).toEqual([firstPreset.id])
    expect(store.runQueue).toEqual([secondPreset.id])
    expect(wrapper.text()).toContain('Live Output')
    expect(wrapper.text()).toContain('Step 12/64')
    expect(wrapper.text()).toContain('84.8 tok/s')
    expect(wrapper.text()).toContain('TTFT 51.1 ms')
    expect(wrapper.find('.gbs-stream-box').text()).toContain('Memory Bandwidth Bottleneck')

    // Populate completed run and verify Results view + Detail drawer
    recordedRuns.push({
      id: `run-${firstPreset.id}`,
      profileId: store.activeProfileId,
      profileLabel: store.activeProfile!.label,
      presetId: firstPreset.id,
      presetName: firstPreset.presetName,
      moduleType: 'llm',
      status: 'completed',
      isWarmup: false,
      iterationIndex: 1,
      startedAtUtc: '2026-12-27T21:02:00.000Z',
      endedAtUtc: '2026-12-27T21:02:01.000Z',
      primaryMetricLabel: 'tok/s',
      primaryMetricValue: 84.82,
      efficiencyLabel: 'tok/s/W',
      efficiencyValue: 0.42,
      cvPct: null,
      errorMessage: null,
    })
    store.orchestratorState = {
      ...store.orchestratorState,
      phase: 'complete',
      progressPct: 100,
    }
    store.runQueue = []
    await store.refreshRunsAndCompare()
    store.setActiveView('history')
    await flushPromises()

    expect(wrapper.text()).toContain('Results & Run History')
    expect(wrapper.text()).toContain('84.82 tok/s')

    const resultRow = wrapper.findAll('tr').find((tr) => tr.text().includes(firstPreset.id))
    expect(resultRow).toBeTruthy()
    await resultRow!.trigger('click')
    await flushPromises()

    const bodyText = document.body.textContent ?? ''
    expect(bodyText).toContain('Back to history')
    expect(bodyText).toContain(firstPreset.id)
    expect(bodyText).toContain('CUDA')
    expect(bodyText).toContain('Q4_K_M')
    expect(bodyText).toContain('51.1 ms')
    expect(bodyText).toContain('13.5 ms')
    expect(bodyText).not.toContain('PSU')
    expect(bodyText).not.toContain('Cooling')
    expect(bodyText).not.toContain('Chipset')

    // Output hash is replaced by Preview link that opens modal with full details
    expect(bodyText).toContain('Preview')
    const previewBtn = Array.from(document.body.querySelectorAll<HTMLButtonElement>('button.preview-link')).find(
      (b) => b.textContent?.trim() === 'Preview'
    )
    expect(previewBtn).toBeTruthy()
    previewBtn!.click()
    await flushPromises()
    expect(document.body.textContent ?? '').toContain('c000129d5ff7782c')

    await store.deletePreset(firstPreset.id)
    await store.deletePreset(secondPreset.id)
  })

  it('detects seed field variations, enables randomSeed by default on import, and renames presets', async () => {
    expect(isSeedFieldName('seed')).toBe(true)
    expect(isSeedFieldName('noise_seed')).toBe(true)
    expect(isSeedFieldName('RandomSeed')).toBe(true)
    expect(isSeedFieldName('rng-seed')).toBe(true)
    expect(isSeedFieldName('steps')).toBe(false)

    const wf = JSON.stringify({
      '3': { class_type: 'KSampler', inputs: { seed: 42, steps: 20, noise_seed: 99 } },
    })
    const importedGroups = parseComfyWorkflowNodes(wf, { defaultRandomSeeds: true })
    const fields = importedGroups[0]!.fields
    expect(fields.find((f) => f.inputName === 'seed')?.randomSeed).toBe(true)
    expect(fields.find((f) => f.inputName === 'noise_seed')?.randomSeed).toBe(true)
    expect(fields.find((f) => f.inputName === 'steps')?.isSeed).toBe(false)

    const loadedGroups = parseComfyWorkflowNodes(wf, { randomSeeds: ['3::noise_seed'] })
    const loadedFields = loadedGroups[0]!.fields
    expect(loadedFields.find((f) => f.inputName === 'seed')?.randomSeed).toBe(false)
    expect(loadedFields.find((f) => f.inputName === 'noise_seed')?.randomSeed).toBe(true)

    expect(presetHasRandomSeeds('{"randomSeeds":[]}')).toBe(false)
    expect(presetHasRandomSeeds('{}')).toBe(false)
    expect(presetHasRandomSeeds('{"randomSeeds":["3::noise_seed"]}')).toBe(true)

    const store = useBenchStore()
    const created = await store.createPreset('llm', 'Original Name', '{"modelName":"m"}')
    const renamed = await store.renamePreset(created.id, 'Renamed Benchmark')
    expect(renamed.presetName).toBe('Renamed Benchmark')
    expect(store.presets.find((p) => p.id === created.id)?.presetName).toBe('Renamed Benchmark')
    await store.deletePreset(created.id)
  })

  it('parses native raster benchmark configs, computes internal resolutions, upscaler badges, auto names, and API availability', () => {
    const parsed = parseNativeBenchConfig(
      JSON.stringify({
        scene: 'fur_torus',
        api: 'vulkan',
        resolution: '3840x2160',
        quality: 'ultra',
        upscaler: 'fsr1',
        renderScalePct: 67,
        sharpness: 0.75,
        msaa: 4,
        durationS: 30,
        warmupS: 5,
        vsync: false,
        fullscreen: true,
        showOverlay: false,
      })
    )
    expect(parsed.scene).toBe('fur_torus')
    expect(parsed.api).toBe('vulkan')
    expect(parsed.msaa).toBe(4)
    expect(parsed.upscaler).toBe('fsr1')
    expect(parsed.renderScalePct).toBe(67)
    expect(parsed.showOverlay).toBe(false)

    const fallback = parseNativeBenchConfig('not-json')
    expect(fallback.scene).toBe('fur_torus')
    expect(fallback.resolution).toBe('2560x1440')
    expect(fallback.showOverlay).toBe(true)

    const resFsr = computeInternalResolution('3840x2160', 67, 'fsr1')
    expect(resFsr.outputW).toBe(3840)
    expect(resFsr.outputH).toBe(2160)
    expect(resFsr.renderW).toBe(2572)
    expect(resFsr.renderH).toBe(1448)
    expect(resFsr.label).toBe('2572×1448 → 3840×2160')
    expect(resFsr.pixelRatio).toBeLessThan(0.5)

    const resNative = computeInternalResolution('2560x1440', 100, 'none')
    expect(resNative.label).toBe('2560×1440')
    expect(resNative.pixelRatio).toBe(1)

    expect(formatUpscalerBadge(parsed)).toBe('FSR1 · 67%')
    expect(formatUpscalerBadge(fallback)).toBe('Native (100%)')
    expect(formatUpscalerBadge({ ...fallback, renderScalePct: 150 })).toBe('Native + SSAA · 150%')
    expect(formatAutoBenchmarkName(parsed)).toBe('Fur Torus — 4K FSR1 67% (Vulkan)')

    const probe = {
      platform: 'linux',
      recommendedApi: 'vulkan',
      backends: [
        {
          api: 'vulkan',
          displayName: 'Vulkan',
          available: true,
          adapterName: 'AMD Radeon RX 6950 XT',
          deviceType: 'DiscreteGpu',
          driver: 'radv',
          driverInfo: null,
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
          driverInfo: null,
          supportsTimestamps: false,
          maxTextureDim: 0,
        },
      ],
    }
    expect(getApiAvailability('auto', probe).status).toBe('ready')
    expect(getApiAvailability('vulkan', probe).adapterLabel).toContain('RX 6950 XT')
    expect(getApiAvailability('dx12', probe).status).toBe('unavailable')
    expect(getApiAvailability('auto', null).status).toBe('unknown')
  })

  it('renders detected graphics backends, seeded RASTER presets, creates a raster preset, and shows selectable benchmarks in Run view', async () => {
    vi.spyOn(bridge, 'probeNativeGraphicsBackends').mockResolvedValue({
      platform: 'linux',
      recommendedApi: 'vulkan',
      backends: [
        {
          api: 'vulkan',
          displayName: 'Vulkan',
          available: true,
          adapterName: 'Test Vulkan GPU',
          deviceType: 'DiscreteGpu',
          driver: 'radv',
          driverInfo: null,
          supportsTimestamps: true,
          maxTextureDim: 16384,
        },
        {
          api: 'opengl',
          displayName: 'OpenGL',
          available: true,
          adapterName: 'Test GL Adapter',
          deviceType: 'IntegratedGpu',
          driver: 'mesa',
          driverInfo: null,
          supportsTimestamps: false,
          maxTextureDim: 8192,
        },
      ],
    })

    const wrapper = mount(App, { attachTo: document.body })
    await flushPromises()

    const suiteBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Benchmarks'))
    await suiteBtn!.trigger('click')
    await flushPromises()

    const gamingTab = wrapper.findAll('[role="tab"]').find((el) => el.text().includes('Gaming / Raster'))
    expect(gamingTab).toBeTruthy()
    await gamingTab!.trigger('click')
    await flushPromises()

    const gamingPanel = wrapper.find('[id$="-panel-gaming"]')
    expect(gamingPanel.exists()).toBe(true)
    expect(gamingPanel.text()).toContain('Native Graphics Backends (Rust / wgpu)')
    expect(gamingPanel.text()).toContain('Test Vulkan GPU')
    expect(gamingPanel.text()).toContain('GPU Timestamps')
    expect(gamingPanel.text()).not.toContain('Coming soon')
    expect(gamingPanel.text()).toContain('Fur Torus')
    expect(gamingPanel.text()).toContain('Tessellated Knot')

    // Create a new raster benchmark via modal
    const addBtn = gamingPanel.findAll('button').find((b) => b.text().includes('Add Raster Benchmark'))
    expect(addBtn).toBeTruthy()
    await addBtn!.trigger('click')
    await flushPromises()

    const autoBtn = document.body.querySelector<HTMLButtonElement>('button[aria-label="Automatic benchmark name"]')
    expect(autoBtn).toBeTruthy()
    autoBtn!.click()
    await flushPromises()

    const store = useBenchStore()
    const existingIds = new Set(store.presets.map((p) => p.id))

    const createBtn = Array.from(document.body.querySelectorAll('button')).find((b) =>
      b.textContent?.includes('Create Benchmark')
    )
    expect(createBtn).toBeTruthy()
    createBtn!.click()
    await flushPromises()

    const created = store.presets.find(
      (p) => !existingIds.has(p.id) && p.moduleType === 'gaming' && p.presetName.includes('Fur Torus — 1440p')
    )
    expect(created).toBeTruthy()

    // Navigate to Run view and confirm native raster benchmarks are selectable
    const runBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().trim().startsWith('Run'))
    await runBtn!.trigger('click')
    await flushPromises()

    expect(wrapper.text()).not.toContain('Coming soon')
    expect(wrapper.text()).toContain(created!.presetName)

    if (created) {
      await store.deletePreset(created.id)
    }
  })

  it('distinguishes native raster presets, hides legacy/import-only entries from Run and Benchmarks, and rejects CSV imports into native presets', async () => {
    expect(isNativeRasterPreset(JSON.stringify({ scene: 'fur_torus', resolution: '2560x1440' }))).toBe(true)
    expect(isNativeRasterPreset(JSON.stringify({ importOnly: true, captureMode: 'imported' }))).toBe(false)
    expect(isNativeRasterPreset(JSON.stringify({ importOnly: true, scene: 'fur_torus' }))).toBe(false)
    expect(isNativeRasterPreset(JSON.stringify({ gameTitle: 'Legacy Game', api: 'DirectX 12' }))).toBe(false)
    expect(isNativeRasterPreset('not-json')).toBe(false)

    await expect(
      bridge.importPresentMonCsv({
        profileId: 'PROF-RX6950XT',
        presetId: 'RASTER-FUR-1440P-VK',
        gameTitle: 'External Game',
        api: 'DirectX 12',
        resolution: '2560x1440',
        presetLabel: 'High',
        upscalerMode: 'Native (100%)',
        rtEnabled: false,
        avgPowerW: 300,
        csvContent: 'MsBetweenPresents\n12.5\n12.8',
      })
    ).rejects.toThrow(/native rasterization benchmark/i)

    const store = useBenchStore()
    const legacy = await store.createPreset(
      'gaming',
      'Legacy External Game Preset',
      JSON.stringify({ gameTitle: 'Legacy Game', api: 'DirectX 12' })
    )
    try {
      const wrapper = mount(App, { attachTo: document.body })
      await flushPromises()

      const suiteBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Benchmarks'))
      await suiteBtn!.trigger('click')
      await flushPromises()

      const gamingTab = wrapper.findAll('[role="tab"]').find((el) => el.text().includes('Gaming / Raster'))
      await gamingTab!.trigger('click')
      await flushPromises()

      const gamingPanel = wrapper.find('[id$="-panel-gaming"]')
      expect(gamingPanel.text()).not.toContain('IMPORT-GAME-CSV')
      expect(gamingPanel.text()).not.toContain('Legacy External Game Preset')
      expect(gamingPanel.text()).toContain('Fur Torus')

      const runBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().trim().startsWith('Run'))
      await runBtn!.trigger('click')
      await flushPromises()

      expect(wrapper.text()).not.toContain('IMPORT-GAME-CSV')
      expect(wrapper.text()).not.toContain('Legacy External Game Preset')
    } finally {
      await store.deletePreset(legacy.id)
    }
  })

  it('surfaces graphics backend probe failures in SuiteBuilderView and clears error on retry', async () => {
    const probeSpy = vi
      .spyOn(bridge, 'probeNativeGraphicsBackends')
      .mockRejectedValueOnce(new Error('Probe subprocess timed out (10s)'))
      .mockResolvedValueOnce({
        platform: 'linux',
        recommendedApi: 'vulkan',
        backends: [
          {
            api: 'vulkan',
            displayName: 'Vulkan',
            available: true,
            adapterName: 'Recovered Vulkan GPU',
            deviceType: 'DiscreteGpu',
            driver: 'radv',
            driverInfo: null,
            supportsTimestamps: true,
            maxTextureDim: 16384,
          },
        ],
      })

    const wrapper = mount(App, { attachTo: document.body })
    await flushPromises()

    const suiteBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Benchmarks'))
    await suiteBtn!.trigger('click')
    await flushPromises()

    const gamingTab = wrapper.findAll('[role="tab"]').find((el) => el.text().includes('Gaming / Raster'))
    await gamingTab!.trigger('click')
    await flushPromises()

    const gamingPanel = wrapper.find('[id$="-panel-gaming"]')
    expect(gamingPanel.text()).toContain('Graphics Backend Probe Failed')
    expect(gamingPanel.text()).toContain('Probe subprocess timed out (10s)')
    const retryBtn = gamingPanel.findAll('button').find((b) => b.text().includes('Retry Probe'))
    expect(retryBtn).toBeTruthy()

    await retryBtn!.trigger('click')
    await flushPromises()

    expect(probeSpy).toHaveBeenCalledTimes(2)
    expect(gamingPanel.text()).not.toContain('Graphics Backend Probe Failed')
    expect(gamingPanel.text()).toContain('Recovered Vulkan GPU')
  })

  it('shows 1% low FPS in HistoryView, RunDetailPage KPI/iterations, and profile CSV/Markdown exports', async () => {
    const store = useBenchStore()
    const wrapper = mount(App, { attachTo: document.body })
    await flushPromises()

    const cap = await store.importPresentMonCsv({
      profileId: store.activeProfileId,
      presetId: 'IMPORT-GAME-CSV',
      gameTitle: 'One Percent Low Display Test',
      api: 'Vulkan',
      resolution: '2560x1440',
      presetLabel: 'High',
      upscalerMode: 'Native (100%)',
      rtEnabled: false,
      avgPowerW: 250,
      csvContent: 'MsBetweenPresents\n10.0\n10.0\n10.0\n20.0',
    })
    await flushPromises()

    expect(cap.low1pctFps).toBeGreaterThan(0)
    const expectedLow = `${cap.low1pctFps.toFixed(1)} FPS`

    const resultsBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Results'))
    await resultsBtn!.trigger('click')
    await flushPromises()

    expect(wrapper.text()).not.toContain('1% Low')
    const runRow = wrapper.findAll('tr').find((tr) => tr.text().includes('IMPORT-GAME-CSV'))
    expect(runRow).toBeTruthy()
    expect(runRow!.text()).not.toContain(expectedLow)
    expect(runRow!.text()).toContain('GAMING')
    expect(runRow!.find('.ayu-badge').exists()).toBe(true)

    await runRow!.trigger('click')
    await flushPromises()

    expect(wrapper.text()).toContain('1% Low')
    expect(wrapper.text()).toContain(expectedLow)

    const profile = store.profiles.find((p) => p.id === store.activeProfileId) ?? store.profiles[0]
    if (profile) {
      const importedRuns = store.runs.filter((r) => r.presetId === 'IMPORT-GAME-CSV')
      const csv = exportProfileReport(profile, importedRuns, 'csv')
      expect(csv).toContain('low_1pct_fps')
      expect(csv).toContain(cap.low1pctFps.toFixed(3))
      const md = exportProfileReport(profile, importedRuns, 'markdown')
      expect(md).toContain(`1% low ${cap.low1pctFps.toFixed(1)}`)
    }

    const deleteBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Delete Run'
    )
    if (deleteBtn) {
      deleteBtn.click()
      await flushPromises()
      const confirmDeleteBtn = Array.from(document.body.querySelectorAll('button')).find(
        (b) => b.textContent?.trim() === 'Confirm Delete'
      )
      confirmDeleteBtn?.click()
      await flushPromises()
    }
  })

  it('displays highlighted GPU telemetry, benchmark results so far, and dual ETAs during MEASURED_RUN and updates with each measurement', async () => {
    const store = useBenchStore()
    const wrapper = mount(App)
    await flushPromises()

    setActiveView('monitor')
    await flushPromises()

    const preset = await store.createPreset(
      'llm',
      'Live Metrics Test LLM',
      JSON.stringify({ modelName: 'test-live-model', endpointType: 'ollama' })
    )
    const now = Date.now()
    store.runStartedAtMs = now - 10_000
    store.iterationStartedAtMs = now - 4_000
    store.completedIterationDurationsMs = [8_000]
    store.sessionRunIds = ['run-live-1', 'run-live-2']
    store.orchestratorState = {
      phase: 'measured_run',
      runId: 'run-live-2',
      profileId: store.activeProfileId,
      presetId: preset.id,
      iteration: 2,
      totalIterations: 3,
      progressPct: 50,
      message: 'Measured iteration 2/3',
      dryRun: false,
      currentStep: 25,
      totalSteps: 50,
      latestTtftMs: 42.5,
      latestDecodeTps: 91.2,
      latestFps: null,
      latestFrameTimeMs: null,
      updatedAtUtc: new Date(now).toISOString(),
    }
    store.telemetryHistory = [
      {
        id: 101,
        runId: 'run-live-2',
        elapsedMs: 4000,
        timestampUtc: new Date(now).toISOString(),
        provider: 'nvml',
        gpuTempC: 68.5,
        hotspotTempC: 81.0,
        memTempC: 76.0,
        powerW: 295.4,
        coreClockMhz: 2685,
        memClockMhz: 11200,
        fanRpm: 1650,
        fanPct: 58,
        gpuUtilPct: 98.5,
        vramUsedMb: 10240,
        cpuTempC: 61.0,
        cpuPowerW: 72.5,
        cpuUtilPct: 24.0,
        ramUsedGb: 18.4,
        throttleFlags: 0,
      },
    ]
    await flushPromises()

    // Dual ETA estimates are shown separately (current iteration vs all iterations)
    const etaIter = wrapper.find('[data-testid="eta-current-iter"]')
    const etaAll = wrapper.find('[data-testid="eta-all-iters"]')
    expect(etaIter.exists()).toBe(true)
    expect(etaAll.exists()).toBe(true)
    expect(etaIter.text()).toBe('4s')
    expect(etaAll.text()).toBe('13s')

    // Benchmark results so far highlight live decode speed and TTFT
    const resultsCard = wrapper.find('[data-testid="results-so-far-card"]')
    expect(resultsCard.exists()).toBe(true)
    expect(resultsCard.text()).toContain('91.2')
    expect(resultsCard.text()).toContain('42.5')

    // All measured GPU metrics and reported system sensors appear as highlighted tiles
    const gpuCard = wrapper.find('[data-testid="gpu-telemetry-card"]')
    expect(gpuCard.exists()).toBe(true)
    expect(gpuCard.text()).toContain('68.5')
    expect(gpuCard.text()).toContain('81.0')
    expect(gpuCard.text()).toContain('76.0')
    expect(gpuCard.text()).toContain('295.4')
    expect(gpuCard.text()).toContain('2685')
    expect(gpuCard.text()).toContain('11200')
    expect(gpuCard.text()).toContain('1650')
    expect(gpuCard.text()).toContain('98.5')
    expect(gpuCard.text()).toContain('10240')
    expect(gpuCard.text()).toContain('NONE')
    expect(wrapper.find('[data-testid="system-telemetry-grid"]').text()).toContain('61.0')

    // New telemetry measurement updates the displayed GPU metrics immediately
    store.telemetryHistory = [
      ...store.telemetryHistory,
      {
        ...store.telemetryHistory[0]!,
        id: 102,
        gpuTempC: 73.2,
        powerW: 318.0,
        throttleFlags: 2,
      },
    ]
    await flushPromises()
    expect(gpuCard.text()).toContain('73.2')
    expect(gpuCard.text()).toContain('318.0')
    expect(gpuCard.text()).toContain('0x2')

    store.orchestratorState = { ...store.orchestratorState, phase: 'idle' }
    await store.deletePreset(preset.id)
  })

  it('starts a single-iteration live run from the Benchmarks tab Quick Test button without changing saved iterations', async () => {
    const store = useBenchStore()
    await store.init()
    const profile = store.profiles[0] ?? await store.createProfile({
      label: 'Quick Test GPU',
      gpuVendor: 'NVIDIA',
      gpuName: 'GeForce RTX 4090',
      vramMb: 24576,
      driverVersion: '570.00',
      vbios: null,
      cpuName: 'Ryzen 9 9950X',
      ramGb: 64,
      rebarEnabled: true,
      hagsEnabled: true,
      monitorConfigJson: '{}',
      ambientTempC: 22,
      notes: null,
      gpuCatalogId: null,
      gpuArchitecture: null,
      gpuMemoryType: 'GDDR6X',
      gpuMemoryBusBit: 384,
      gpuMemoryBandwidthGbps: 1008,
      gpuPcieInterface: 'PCIe 4.0 x16',
      gpuTdpW: 450,
      gpuFp8Native: true,
      cpuCatalogId: null,
      cpuVendor: 'AMD',
      cpuArchitecture: null,
      cpuSocket: 'AM5',
      cpuCores: 16,
      cpuThreads: 32,
      chipsetId: null,
      chipsetName: null,
      motherboardModel: null,
      biosVersion: null,
      ramCatalogId: null,
      ramType: 'DDR5',
      ramSpeedMts: 6000,
      ramTimings: null,
      ramChannels: 'Dual',
      ramEcc: false,
      storageSpec: null,
      psuSpec: null,
      osVersion: null,
      powerPlan: null,
      chassisCooling: null,
    })
    store.activeProfileId = profile.id
    const preset = await store.createPreset(
      'llm',
      'Quick Test LLM',
      JSON.stringify({ modelName: 'llama3.2:latest', endpointType: 'openai', numCtx: 4096, targetInputTokens: 512, maxTokens: 128 }),
    )
    const savedIterations = 3
    store.settings = { ...store.settings, measuredIterations: savedIterations }
    const startRunSpy = vi.spyOn(bridge, 'startRun').mockResolvedValue({
      phase: 'measured_run',
      runId: 'quick-test-run-1',
      profileId: profile.id,
      presetId: preset.id,
      iteration: 1,
      totalIterations: 1,
      progressPct: 35,
      message: 'Measured iteration 1/1…',
      dryRun: false,
      currentStep: 12,
      totalSteps: 128,
      latestTtftMs: null,
      latestDecodeTps: null,
      latestFps: null,
      latestFrameTimeMs: null,
      updatedAtUtc: new Date().toISOString(),
    })

    setActiveView('suite')
    const wrapper = mount(App)
    await flushPromises()

    const row = wrapper.findAll('tr').find((tr) => tr.text().includes('Quick Test LLM'))
    expect(row).toBeTruthy()
    const quickBtn = row!.findAll('button').find((b) => b.text().trim() === 'Quick Test')
    expect(quickBtn).toBeTruthy()

    await quickBtn!.trigger('click')
    await flushPromises()

    expect(startRunSpy).toHaveBeenCalledTimes(1)
    expect(startRunSpy).toHaveBeenCalledWith(profile.id, preset.id, false, 1)
    expect(store.selectedPresetId).toBe(preset.id)
    expect(store.activeView).toBe('monitor')
    expect(store.settings.measuredIterations).toBe(savedIterations)

    const metricsRow = wrapper.findAll('tr').find((tr) => tr.text().includes('Quick Test LLM'))
    expect(metricsRow).toBeTruthy()
    expect(metricsRow!.text()).toContain('1/1')
    expect(metricsRow!.text()).not.toContain('1/3')

    store.orchestratorState = { ...store.orchestratorState, phase: 'idle' }
    await store.deletePreset(preset.id)
  })
})
