import { describe, expect, it, beforeEach } from 'vitest'
import { mount, flushPromises } from '@vue/test-utils'
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join, resolve } from 'node:path'
import App from '@/App.vue'
import ImageDiffSlider from '@/components/ImageDiffSlider.vue'
import { setActiveView } from '@/composables/useBenchStore'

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

describe('GPU Bench Studio UI & Design System Contracts', () => {
  beforeEach(() => {
    window.localStorage.clear()
    setActiveView('dashboard')
  })

  it('mounts AppShell, renders Dashboard, and switches across all 6 views with title updates', async () => {
    const wrapper = mount(App)
    await flushPromises()

    expect(wrapper.text()).toContain('GPU Bench Studio')
    expect(wrapper.text()).toContain('Hardware Profile Dashboard')
    expect(document.title).toBe('Dashboard | GPU Bench Studio')

    const navTargets: Array<{ label: string; heading: string; title: string }> = [
      { label: 'Suite Builder', heading: 'Suite Builder & Locked Presets', title: 'Suite Builder | GPU Bench Studio' },
      { label: 'Live Monitor', heading: 'Live Execution Monitor', title: 'Live Monitor | GPU Bench Studio' },
      { label: 'A/B Studio', heading: 'A/B Comparison Studio', title: 'A/B Studio | GPU Bench Studio' },
      { label: 'Run History', heading: 'Historical Archive & Artifact Explorer', title: 'Run History | GPU Bench Studio' },
      { label: 'Settings', heading: 'System Settings & Diagnostics', title: 'Settings | GPU Bench Studio' },
      { label: 'Dashboard', heading: 'Hardware Profile Dashboard', title: 'Dashboard | GPU Bench Studio' },
    ]

    for (const target of navTargets) {
      const btn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes(target.label))
      expect(btn, `Missing sidebar nav button for ${target.label}`).toBeTruthy()
      await btn!.trigger('click')
      await flushPromises()
      expect(wrapper.text()).toContain(target.heading)
      expect(document.title).toBe(target.title)
    }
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

  it('shows locked presets in Suite Builder as read-only inspect actions', async () => {
    const wrapper = mount(App)
    await flushPromises()

    const suiteBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('Suite Builder'))
    await suiteBtn!.trigger('click')
    await flushPromises()

    expect(wrapper.text()).toContain('Gemma 4 12B Unified')
    expect(wrapper.text()).toContain('LLM-Short-QA')
    expect(wrapper.text()).toContain('LOCKED')
  })

  it('renders A/B Studio speedup deltas and updates ImageDiffSlider via native range input', async () => {
    const wrapper = mount(App)
    await flushPromises()

    const compareBtn = wrapper.findAll('.ayu-sidenav__item').find((el) => el.text().includes('A/B Studio'))
    await compareBtn!.trigger('click')
    await flushPromises()

    expect(wrapper.text()).toContain('LLM Decode Speedup')
    expect(wrapper.text()).toContain('ComfyUI Speedup')
    expect(wrapper.text()).toContain('Gaming Avg Speedup')

    const diffWrapper = mount(ImageDiffSlider, {
      props: {
        baselineLabel: 'Card A — RX 6950 XT',
        challengerLabel: 'Card B — RTX 4080 Super',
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
    expect(files.length).toBeGreaterThan(5)

    const hexRegex = /#[0-9a-fA-F]{3,8}\b/g
    const externalFontRegex = /fonts\.googleapis\.com|fonts\.gstatic\.com|cdn\.jsdelivr\.net|unpkg\.com/i

    for (const file of files) {
      const content = readFileSync(file, 'utf8')
      const hexMatches = content.match(hexRegex)
      expect(hexMatches, `Raw hex color found in ${file}: ${hexMatches?.join(', ')}`).toBeNull()
      expect(externalFontRegex.test(content), `External CDN URL found in ${file}`).toBe(false)
    }
  })
})
