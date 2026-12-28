import type { NativeBenchConfig, NativeGraphicsProbeReport } from '@/types/bench'

export const RASTER_SCENES = [
  { value: 'fur_torus', label: 'Fur Torus', desc: 'Multi-shell FurMark-style overdraw & anisotropic strand shading' },
  { value: 'geometry_knot', label: 'Tessellated Knot', desc: 'High-poly torus knot with instanced orbital crystals' },
  { value: 'shader_tunnel', label: 'Volumetric Core', desc: 'Procedural SDF raymarching shader throughput stress' },
  { value: 'pbr_grid', label: 'PBR Monolith Array', desc: 'Instanced Cook-Torrance GGX city grid with orbiting lights' },
] as const

export const GRAPHICS_APIS = [
  { value: 'auto', label: 'Auto (Best Native)' },
  { value: 'vulkan', label: 'Vulkan' },
  { value: 'dx12', label: 'DirectX 12' },
  { value: 'opengl', label: 'OpenGL' },
  { value: 'metal', label: 'Metal' },
] as const

export const RASTER_RESOLUTIONS = [
  { value: '1280x720', label: '1280×720 (720p)' },
  { value: '1920x1080', label: '1920×1080 (1080p)' },
  { value: '2560x1440', label: '2560×1440 (1440p)' },
  { value: '3440x1440', label: '3440×1440 (UWQHD)' },
  { value: '3840x2160', label: '3840×2160 (4K UHD)' },
] as const

export const RASTER_QUALITIES = [
  { value: 'low', label: 'Low' },
  { value: 'medium', label: 'Medium' },
  { value: 'high', label: 'High' },
  { value: 'ultra', label: 'Ultra' },
  { value: 'extreme', label: 'Extreme' },
] as const

export const UPSCALER_MODES = [
  { value: 'none', label: 'Native (Off)' },
  { value: 'fsr1', label: 'FSR1 (EASU + RCAS)' },
  { value: 'cas', label: 'CAS (Contrast-Adaptive)' },
  { value: 'bicubic', label: 'Bicubic (Catmull-Rom)' },
  { value: 'bilinear', label: 'Bilinear' },
] as const

export const RENDER_SCALE_OPTIONS = [
  { value: '50', label: '50% — Performance' },
  { value: '59', label: '59% — Balanced' },
  { value: '67', label: '67% — Quality' },
  { value: '77', label: '77% — Ultra Quality' },
  { value: '100', label: '100% — Native' },
  { value: '125', label: '125% — Supersample' },
  { value: '150', label: '150% — SSAA' },
  { value: '200', label: '200% — 4× SSAA' },
] as const

export const MSAA_OPTIONS = [
  { value: '1', label: 'Off (1×)' },
  { value: '4', label: '4× MSAA' },
] as const

export const DEFAULT_NATIVE_BENCH_CONFIG: NativeBenchConfig = {
  scene: 'fur_torus',
  api: 'auto',
  resolution: '2560x1440',
  fullscreen: false,
  quality: 'high',
  msaa: 1,
  upscaler: 'none',
  renderScalePct: 100,
  sharpness: 0.5,
  vsync: false,
  durationS: 20,
  warmupS: 3,
  showOverlay: true,
}

function normalizeScene(raw: unknown): NativeBenchConfig['scene'] {
  const s = String(raw ?? '').trim().toLowerCase()
  if (s === 'geometry_knot' || s.includes('knot')) return 'geometry_knot'
  if (s === 'shader_tunnel' || s.includes('tunnel') || s.includes('volumetric')) return 'shader_tunnel'
  if (s === 'pbr_grid' || s.includes('pbr') || s.includes('monolith')) return 'pbr_grid'
  return 'fur_torus'
}

function normalizeApi(raw: unknown): NativeBenchConfig['api'] {
  const s = String(raw ?? '').trim().toLowerCase()
  if (s === 'vulkan' || s === 'vk') return 'vulkan'
  if (s === 'dx12' || s === 'd3d12' || s.includes('directx')) return 'dx12'
  if (s === 'opengl' || s === 'gl' || s === 'gles') return 'opengl'
  if (s === 'metal') return 'metal'
  return 'auto'
}

function normalizeQuality(raw: unknown): NativeBenchConfig['quality'] {
  const s = String(raw ?? '').trim().toLowerCase()
  if (s === 'low') return 'low'
  if (s === 'medium' || s === 'med') return 'medium'
  if (s === 'ultra') return 'ultra'
  if (s === 'extreme') return 'extreme'
  return 'high'
}

function normalizeUpscaler(raw: unknown): NativeBenchConfig['upscaler'] {
  const s = String(raw ?? '').trim().toLowerCase()
  if (s.includes('fsr')) return 'fsr1'
  if (s.includes('cas')) return 'cas'
  if (s.includes('bicubic')) return 'bicubic'
  if (s.includes('bilinear')) return 'bilinear'
  return 'none'
}

function clampInt(raw: unknown, fallback: number, min: number, max: number): number {
  const n = Math.round(Number(raw))
  if (!Number.isFinite(n)) return fallback
  return Math.min(max, Math.max(min, n))
}

const NATIVE_SCENES = new Set(['fur_torus', 'geometry_knot', 'shader_tunnel', 'pbr_grid'])

export function isNativeRasterPreset(configJson: string): boolean {
  try {
    const cfg = JSON.parse(configJson) as Record<string, unknown>
    if (cfg.importOnly === true) return false
    return typeof cfg.scene === 'string' && NATIVE_SCENES.has(cfg.scene.trim().toLowerCase())
  } catch {
    return false
  }
}

export function parseNativeBenchConfig(configJson: string): NativeBenchConfig {
  try {
    const cfg = JSON.parse(configJson) as Record<string, unknown>
    const sharpnessNum = Number(cfg.sharpness)
    return {
      scene: normalizeScene(cfg.scene),
      api: normalizeApi(cfg.api),
      resolution: typeof cfg.resolution === 'string' && cfg.resolution.includes('x') ? cfg.resolution.trim() : '2560x1440',
      fullscreen: Boolean(cfg.fullscreen),
      quality: normalizeQuality(cfg.quality ?? cfg.presetLabel),
      msaa: Number(cfg.msaa) >= 4 ? 4 : 1,
      upscaler: normalizeUpscaler(cfg.upscaler ?? cfg.upscalerMode),
      renderScalePct: clampInt(cfg.renderScalePct, 100, 33, 200),
      sharpness: Number.isFinite(sharpnessNum) ? Math.min(1, Math.max(0, sharpnessNum)) : 0.5,
      vsync: Boolean(cfg.vsync),
      durationS: clampInt(cfg.durationS, 20, 5, 300),
      warmupS: clampInt(cfg.warmupS, 3, 0, 30),
      showOverlay: cfg.showOverlay !== false,
    }
  } catch {
    return { ...DEFAULT_NATIVE_BENCH_CONFIG }
  }
}

export function sceneLabel(scene: string): string {
  return RASTER_SCENES.find((s) => s.value === scene)?.label ?? 'Fur Torus'
}

export function apiLabel(api: string): string {
  return GRAPHICS_APIS.find((a) => a.value === api)?.label ?? api.toUpperCase()
}

export function computeInternalResolution(
  resolution: string,
  renderScalePct: number,
  upscaler: string
): {
  outputW: number
  outputH: number
  renderW: number
  renderH: number
  label: string
  pixelRatio: number
} {
  const parts = resolution.toLowerCase().split('x')
  const rawW = Number(parts[0])
  const rawH = Number(parts[1])
  const outputW = Number.isFinite(rawW) && rawW > 0 ? Math.min(7680, Math.max(320, Math.round(rawW))) : 1920
  const outputH = Number.isFinite(rawH) && rawH > 0 ? Math.min(4320, Math.max(240, Math.round(rawH))) : 1080
  const pct = clampInt(renderScalePct, 100, 33, 200)
  if (upscaler === 'none' && pct === 100) {
    return {
      outputW,
      outputH,
      renderW: outputW,
      renderH: outputH,
      label: `${outputW}×${outputH}`,
      pixelRatio: 1,
    }
  }
  const scale = pct / 100
  const roundEven = (v: number, minV: number) => Math.max(minV, Math.round(v / 2) * 2)
  const renderW = roundEven(outputW * scale, 160)
  const renderH = roundEven(outputH * scale, 90)
  const pixelRatio = (renderW * renderH) / Math.max(1, outputW * outputH)
  return {
    outputW,
    outputH,
    renderW,
    renderH,
    label: `${renderW}×${renderH} → ${outputW}×${outputH}`,
    pixelRatio,
  }
}

export function formatUpscalerBadge(cfg: NativeBenchConfig): string {
  const pct = clampInt(cfg.renderScalePct, 100, 33, 200)
  if (cfg.upscaler === 'none') {
    if (pct === 100) return 'Native (100%)'
    if (pct > 100) return `Native + SSAA · ${pct}%`
    return `Native Scale · ${pct}%`
  }
  const names: Record<NativeBenchConfig['upscaler'], string> = {
    none: 'Native',
    fsr1: 'FSR1',
    cas: 'CAS',
    bicubic: 'Bicubic',
    bilinear: 'Bilinear',
  }
  return `${names[cfg.upscaler]} · ${pct}%`
}

export function formatAutoBenchmarkName(cfg: NativeBenchConfig): string {
  const resShort =
    cfg.resolution === '3840x2160'
      ? '4K'
      : cfg.resolution === '2560x1440'
        ? '1440p'
        : cfg.resolution === '1920x1080'
          ? '1080p'
          : cfg.resolution === '1280x720'
            ? '720p'
            : cfg.resolution
  const mode =
    cfg.upscaler === 'none'
      ? cfg.renderScalePct === 100
        ? 'Native'
        : `SSAA ${cfg.renderScalePct}%`
      : `${cfg.upscaler.toUpperCase()} ${cfg.renderScalePct}%`
  const apiShort =
    cfg.api === 'dx12'
      ? 'DirectX 12'
      : cfg.api === 'vulkan'
        ? 'Vulkan'
        : cfg.api === 'opengl'
          ? 'OpenGL'
          : cfg.api === 'metal'
            ? 'Metal'
            : 'Auto'
  return `${sceneLabel(cfg.scene)} — ${resShort} ${mode} (${apiShort})`
}

export function getApiAvailability(
  api: string,
  probe: NativeGraphicsProbeReport | null
): { status: 'ready' | 'unavailable' | 'unknown'; adapterLabel: string } {
  if (!probe || probe.backends.length === 0) {
    return { status: 'unknown', adapterLabel: 'Probe pending' }
  }
  const norm = normalizeApi(api)
  if (norm === 'auto') {
    const rec = probe.backends.find((b) => b.api === probe.recommendedApi && b.available)
      ?? probe.backends.find((b) => b.available)
    if (rec) {
      return {
        status: 'ready',
        adapterLabel: `${rec.displayName} · ${rec.adapterName ?? 'Detected'}`,
      }
    }
    return { status: 'unavailable', adapterLabel: 'No native graphics backend available' }
  }
  const match = probe.backends.find((b) => b.api === norm)
  if (!match) {
    return { status: 'unavailable', adapterLabel: `${apiLabel(norm)} not supported on ${probe.platform}` }
  }
  if (match.available) {
    return {
      status: 'ready',
      adapterLabel: match.adapterName ?? `${match.displayName} ready`,
    }
  }
  return {
    status: 'unavailable',
    adapterLabel: `${match.displayName} unavailable on ${probe.platform}`,
  }
}
