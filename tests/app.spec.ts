import { describe, expect, it, beforeEach, afterEach, vi } from 'vitest'
import { mount, flushPromises, enableAutoUnmount } from '@vue/test-utils'
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join, resolve } from 'node:path'
import App from '@/App.vue'
import ImageDiffSlider from '@/components/ImageDiffSlider.vue'
import { setActiveView, useBenchStore } from '@/composables/useBenchStore'
import { bridge } from '@/services/tauriBridge'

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
    useBenchStore().uacModalOpen = false
    useBenchStore().settingsDirty = false
    useBenchStore().registerSettingsSaveHandler(null)
  })

  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('mounts Tach AppShell, renders active-card Overview, and switches across all 7 views with Tach titles', async () => {
    const wrapper = mount(App)
    await flushPromises()

    expect(wrapper.text()).toContain('Tach')
    expect(wrapper.text()).toContain('Active System Record')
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
      { label: 'Overview', heading: 'Active System Record', title: 'Overview | Tach' },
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

  it('handles UAC relaunch rejection, cross-account keep-open, and same-account exit lock', async () => {
    const spy = vi
      .spyOn(bridge, 'requestAdminRelaunch')
      .mockRejectedValueOnce(new Error('UAC declined'))
      .mockResolvedValueOnce({
        exiting: false,
        message: 'Keeping this window open.',
      })
      .mockResolvedValueOnce({
        exiting: true,
        message: 'Closing this window…',
      })

    mount(App, { attachTo: document.body })
    await flushPromises()

    useBenchStore().uacModalOpen = true
    await flushPromises()

    const findRelaunchBtn = () =>
      Array.from(document.body.querySelectorAll('button')).find((b) =>
        b.textContent?.includes('Relaunch as Administrator')
      )

    let btn = findRelaunchBtn()
    expect(btn, 'Missing Relaunch as Administrator button').toBeTruthy()
    expect(btn!.disabled).toBe(false)

    // 1. Rejection -> button recovers so user can retry
    btn!.click()
    await flushPromises()
    expect(spy).toHaveBeenCalledTimes(1)
    expect(btn!.disabled).toBe(false)
    expect(useBenchStore().uacModalOpen).toBe(true)

    // 2. Cross-account keep-open -> button recovers and modal closes
    btn!.click()
    await flushPromises()
    expect(spy).toHaveBeenCalledTimes(2)
    expect(useBenchStore().uacModalOpen).toBe(false)

    // Re-open modal and verify 3. Same-account exiting -> stays busy/disabled and ignores duplicate click
    useBenchStore().uacModalOpen = true
    await flushPromises()
    btn = findRelaunchBtn()
    expect(btn, 'Missing Relaunch as Administrator button after reopening').toBeTruthy()
    expect(btn!.disabled).toBe(false)

    btn!.click()
    await flushPromises()
    expect(spy).toHaveBeenCalledTimes(3)
    expect(btn!.disabled).toBe(true)

    btn!.click()
    await flushPromises()
    expect(spy).toHaveBeenCalledTimes(3)
  })

  it('warns on unsaved settings before relaunch and aborts relaunch if save fails', async () => {
    const relaunchSpy = vi
      .spyOn(bridge, 'requestAdminRelaunch')
      .mockResolvedValue({ exiting: true, message: 'Closing this window…' })

    const saveHandler = vi
      .fn<() => Promise<boolean>>()
      .mockResolvedValueOnce(false)
      .mockResolvedValueOnce(true)

    mount(App, { attachTo: document.body })
    await flushPromises()

    const store = useBenchStore()
    store.settingsDirty = true
    store.registerSettingsSaveHandler(saveHandler)
    store.uacModalOpen = true
    await flushPromises()

    expect(document.body.textContent).toContain('Unsaved Settings Changes')
    const saveAndRelaunch = () =>
      Array.from(document.body.querySelectorAll('button')).find((b) =>
        b.textContent?.includes('Save & Relaunch')
      )

    const btn = saveAndRelaunch()
    expect(btn, 'Missing Save & Relaunch button').toBeTruthy()

    // Save fails -> relaunch is NOT called and button remains usable
    btn!.click()
    await flushPromises()
    expect(saveHandler).toHaveBeenCalledTimes(1)
    expect(relaunchSpy).not.toHaveBeenCalled()
    expect(btn!.disabled).toBe(false)

    // Save succeeds -> relaunch IS called
    btn!.click()
    await flushPromises()
    expect(saveHandler).toHaveBeenCalledTimes(2)
    expect(relaunchSpy).toHaveBeenCalledTimes(1)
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

    const suiteBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Benchmarks'))
    await suiteBtn!.trigger('click')
    await flushPromises()

    // gemma-4-26b-a4b-moe is not in mocked Ollama models -> flagged as Missing model with destructive Pull and no Run button
    expect(wrapper.text()).toContain('Missing model')
    const codeGenRow = wrapper.findAll('tr').find((tr) => tr.text().includes('Code Gen'))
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

    const suiteBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Benchmarks'))
    await suiteBtn!.trigger('click')
    await flushPromises()

    const imgTab = wrapper.findAll('[role="tab"]').find((el) => el.text().includes('Image (ComfyUI)'))
    await imgTab!.trigger('click')
    await flushPromises()

    expect(wrapper.text()).toContain('Missing 1 model(s)')
    expect(wrapper.text()).toContain('Validate Models')
  })

  it('moves Archive/Remove into modal, shows Archive only for benchmarks with runs, and hides Run when model is missing', async () => {
    const wrapper = mount(App, { attachTo: document.body })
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
    removeModalBtn!.click()
    await flushPromises()
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Custom Test LLM'))).toBeUndefined()

    // Open modal for locked benchmark with runs -> shows Archive, NOT Remove
    const shortQaRow = wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA'))
    expect(shortQaRow).toBeTruthy()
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
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA'))).toBeUndefined()
    expect(wrapper.text()).toContain('Show archived (1)')

    // Verify it is hidden in Run view
    const runBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().trim().startsWith('Run'))
    await runBtn!.trigger('click')
    await flushPromises()
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA'))).toBeUndefined()

    // Go back to Benchmarks, toggle Show archived, open modal and restore
    await suiteBtn!.trigger('click')
    await flushPromises()
    const showArchivedSwitch = wrapper.find('[role="switch"]')
    await showArchivedSwitch.trigger('click')
    await flushPromises()
    const archivedRow = wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA'))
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
    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('Short QA'))).toBeTruthy()
  })

  it('deletes a recorded run from the Run Detail drawer in History', async () => {
    const wrapper = mount(App, { attachTo: document.body })
    await flushPromises()

    const store = useBenchStore()
    // Seed a run via PresentMon CSV import
    await store.importPresentMonCsv({
      profileId: store.activeProfileId,
      presetId: 'GAME-POE2-4K',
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

    const runRow = wrapper.findAll('tr').find((tr) => tr.text().includes('GAME-POE2-4K'))
    expect(runRow).toBeTruthy()
    await runRow!.trigger('click')
    await flushPromises()

    const deleteBtn = Array.from(document.body.querySelectorAll('button')).find(
      (b) => b.textContent?.trim() === 'Delete Run'
    )
    expect(deleteBtn).toBeTruthy()
    deleteBtn!.click()
    await flushPromises()

    expect(wrapper.findAll('tr').find((tr) => tr.text().includes('GAME-POE2-4K'))).toBeUndefined()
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
})
