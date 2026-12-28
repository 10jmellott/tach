import type { RunDetail, RunListItem, TelemetrySample } from '@/types/bench'

/** Runs of the same profile+preset started within this gap of each other are one session. */
const SESSION_GAP_MS = 30 * 60 * 1000

export interface RunGroup {
  /** Stable key: id of the earliest run in the group. */
  id: string
  runs: RunListItem[]
  measured: RunListItem[]
  profileId: string
  profileLabel: string
  presetId: string
  presetName: string
  moduleType: RunListItem['moduleType']
  startedAtUtc: string
  endedAtUtc: string | null
  status: RunListItem['status']
  primaryMetricLabel: string
  efficiencyLabel: string
  primaryMedian: number | null
  low1pctMedian: number | null
  efficiencyMedian: number | null
  cvPct: number | null
}

export function median(values: number[]): number | null {
  if (!values.length) return null
  const s = [...values].sort((a, b) => a - b)
  const mid = Math.floor(s.length / 2)
  return s.length % 2 ? s[mid]! : (s[mid - 1]! + s[mid]!) / 2
}

export function maxOf(values: number[]): number | null {
  return values.length ? Math.max(...values) : null
}

export function minOf(values: number[]): number | null {
  return values.length ? Math.min(...values) : null
}

const nums = (xs: (number | null)[]) => xs.filter((x): x is number => x != null)

export function groupRuns(runs: RunListItem[]): RunGroup[] {
  const buckets = new Map<string, RunListItem[]>()
  for (const r of runs) {
    const k = `${r.profileId}|${r.presetId}`
    const arr = buckets.get(k)
    if (arr) arr.push(r)
    else buckets.set(k, [r])
  }

  const groups: RunGroup[] = []
  for (const bucket of buckets.values()) {
    bucket.sort((a, b) => Date.parse(a.startedAtUtc) - Date.parse(b.startedAtUtc))
    let current: RunListItem[] = []
    let lastEnd = 0
    const flush = () => {
      if (current.length) groups.push(buildGroup(current))
      current = []
    }
    for (const r of bucket) {
      const start = Date.parse(r.startedAtUtc)
      if (current.length && start - lastEnd > SESSION_GAP_MS) flush()
      current.push(r)
      lastEnd = Math.max(lastEnd, r.endedAtUtc ? Date.parse(r.endedAtUtc) : start)
    }
    flush()
  }
  return groups.sort((a, b) => Date.parse(b.startedAtUtc) - Date.parse(a.startedAtUtc))
}

function buildGroup(runs: RunListItem[]): RunGroup {
  const first = runs[0]!
  const measured = runs.filter((r) => !r.isWarmup)
  const basis = measured.length ? measured : runs
  const ends = runs.map((r) => r.endedAtUtc).filter((e): e is string => !!e)
  const bad = runs.find((r) => r.status !== 'completed')
  const cvs = nums(runs.map((r) => r.cvPct))
  return {
    id: first.id,
    runs,
    measured: basis,
    profileId: first.profileId,
    profileLabel: first.profileLabel,
    presetId: first.presetId,
    presetName: first.presetName,
    moduleType: first.moduleType,
    startedAtUtc: first.startedAtUtc,
    endedAtUtc: ends.length ? ends.sort().at(-1)! : null,
    status: bad ? bad.status : 'completed',
    primaryMetricLabel: first.primaryMetricLabel,
    efficiencyLabel: first.efficiencyLabel,
    primaryMedian: median(nums(basis.map((r) => r.primaryMetricValue))),
    low1pctMedian: median(nums(basis.map((r) => r.low1pctFps ?? null))),
    efficiencyMedian: median(nums(basis.map((r) => r.efficiencyValue))),
    cvPct: cvs.length ? cvs[cvs.length - 1]! : null,
  }
}

/** Energy in Wh from telemetry (trapezoidal integral of board power). */
export function telemetryEnergyWh(samples: TelemetrySample[]): number | null {
  if (samples.length < 2) return null
  const s = [...samples].sort((a, b) => a.elapsedMs - b.elapsedMs)
  let joules = 0
  for (let i = 1; i < s.length; i++) {
    const dt = (s[i]!.elapsedMs - s[i - 1]!.elapsedMs) / 1000
    joules += ((s[i]!.powerW + s[i - 1]!.powerW) / 2) * dt
  }
  return joules / 3600
}

/** Best-available energy estimate (Wh) for one run. */
export function runEnergyWh(d: RunDetail): number | null {
  const t = telemetryEnergyWh(d.telemetrySamples)
  if (t != null) return t
  if (d.comfyuiSamples.length) return d.comfyuiSamples.reduce((a, s) => a + s.energyWh, 0)
  if (d.gamingCaptures.length) {
    return d.gamingCaptures.reduce((a, g) => a + (g.avgPowerW * g.durationS) / 3600, 0)
  }
  return null
}
