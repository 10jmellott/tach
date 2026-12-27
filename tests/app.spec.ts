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
    expect(wrapper.text()).toContain('Measured Performance')
    expect(wrapper.text()).toContain('Run Benchmark')
    expect(wrapper.text()).not.toContain('Pre-Swap Execution Checklist')
    expect(document.title).toBe('Overview | Tach')

    const navTargets: Array<{ label: string; heading: string; title: string }> = [
      { label: 'Run', heading: 'Benchmark Runner', title: 'Run | Tach' },
      { label: 'Suites', heading: 'Benchmark Suites', title: 'Suites | Tach' },
      { label: 'Results', heading: 'Results & Run History', title: 'Results | Tach' },
      { label: 'Hardware', heading: 'Hardware Catalog & Profiles', title: 'Hardware | Tach' },
      { label: 'Compare', heading: 'Compare Profiles', title: 'Compare | Tach' },
      { label: 'Settings', heading: 'Settings', title: 'Settings | Tach' },
      { label: 'Overview', heading: 'Measured Performance', title: 'Overview | Tach' },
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

    // Check KPI summary cards meet comprehensive catalog floors
    const kpiValues = wrapper.findAll('.gbs-kpi-value').map((el) => Number(el.text().trim()))
    expect(kpiValues[0]).toBeGreaterThanOrEqual(65)
    expect(kpiValues[1]).toBeGreaterThanOrEqual(40)
    expect(kpiValues[2]).toBeGreaterThanOrEqual(20)
    expect(kpiValues[3]).toBeGreaterThanOrEqual(25)

    // Switch to GPUs tab and filter to Intel (scoped to GPUs tabpanel since AyuTabs uses v-show)
    const gpuTab = wrapper.findAll('[role="tab"]').find((el) => el.text().trim().startsWith('GPUs'))
    expect(gpuTab).toBeTruthy()
    await gpuTab!.trigger('click')
    await flushPromises()
    const gpuPanel = wrapper.find('[id$="-panel-gpus"]')
    expect(gpuPanel.exists()).toBe(true)
    expect(gpuPanel.text()).toContain('Arc B580')

    const gpuVendorSelect = gpuPanel.find('select')
    expect(gpuVendorSelect.exists()).toBe(true)
    await gpuVendorSelect.setValue('Intel')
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

    // Select an LGA1851 chipset while default socket is AM5 -> live mismatch warning appears
    const chipsetSelect = builderPanel.findAll('select').find((s) => s.html().includes('intel-z890'))
    expect(chipsetSelect).toBeTruthy()
    await chipsetSelect!.setValue('intel-z890')
    await flushPromises()
    expect(builderPanel.text()).toContain('CPU / Chipset Socket Mismatch')

    // Save the profile with auto-filled GPU specs and verify Overview shows it with empty-run state
    await builderPanel.find('form').trigger('submit')
    await flushPromises()

    const overviewBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Overview'))
    await overviewBtn!.trigger('click')
    await flushPromises()
    expect(wrapper.text()).toContain('Intel')
    expect(wrapper.text()).toContain('Battlemage')
    expect(wrapper.text()).toContain('No benchmarks recorded')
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

    const suiteBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Suites'))
    await suiteBtn!.trigger('click')
    await flushPromises()

    expect(wrapper.text()).toContain('Gemma 4 12B Unified')
    expect(wrapper.text()).toContain('LLM-Short-QA')
    expect(wrapper.text()).toContain('LOCKED')
  })

  it('renders Compare Parity Matrix, Swap Checklist tab, and ImageDiffSlider', async () => {
    const wrapper = mount(App)
    await flushPromises()

    const compareBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Compare'))
    await compareBtn!.trigger('click')
    await flushPromises()

    expect(wrapper.text()).toContain('Hardware & Platform Parity Matrix')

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
})
