import type { HardwareProfile, RunListItem } from '@/types/bench'

export type ProfileExportFormat = 'json' | 'csv' | 'markdown'

function csvEscape(val: string | number | boolean | null | undefined): string {
  const s = val == null ? '' : String(val)
  return /[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s
}

export function profileSlug(label: string): string {
  return label
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '') || 'profile'
}

export function exportProfileReport(
  profile: HardwareProfile,
  runs: RunListItem[],
  format: ProfileExportFormat
): string {
  const profileRuns = runs.filter((r) => r.profileId === profile.id)
  if (format === 'json') {
    return JSON.stringify(
      {
        exportedAtUtc: new Date().toISOString(),
        tool: 'Tach',
        profile,
        runs: profileRuns,
      },
      null,
      2
    )
  }

  if (format === 'csv') {
    const header = [
      'profile_label',
      'gpu_name',
      'gpu_arch',
      'vram_mb',
      'driver_version',
      'cpu_name',
      'chipset_name',
      'ram_gb',
      'ram_type',
      'ram_speed_mts',
      'preset_id',
      'module',
      'status',
      'iteration',
      'primary_metric',
      'primary_value',
      'low_1pct_fps',
      'efficiency_metric',
      'efficiency_value',
      'cv_pct',
      'started_at_utc',
    ].join(',')
    const lines = profileRuns.map((r) =>
      [
        profile.label,
        profile.gpuName,
        profile.gpuArchitecture ?? '',
        profile.vramMb,
        profile.driverVersion,
        profile.cpuName,
        profile.chipsetName ?? '',
        profile.ramGb,
        profile.ramType ?? '',
        profile.ramSpeedMts ?? '',
        r.presetId,
        r.moduleType,
        r.status,
        r.iterationIndex,
        r.primaryMetricLabel,
        r.primaryMetricValue != null ? r.primaryMetricValue.toFixed(3) : '',
        r.low1pctFps != null ? r.low1pctFps.toFixed(3) : '',
        r.efficiencyLabel,
        r.efficiencyValue != null ? r.efficiencyValue.toFixed(4) : '',
        r.cvPct != null ? r.cvPct.toFixed(2) : '',
        r.startedAtUtc,
      ]
        .map(csvEscape)
        .join(',')
    )
    return [header, ...lines].join('\n')
  }

  const specLines = [
    `# Tach — ${profile.label}`,
    '',
    `- **GPU:** ${profile.gpuName} (${Math.round(profile.vramMb / 1024)} GB ${profile.gpuMemoryType ?? ''} · ${profile.gpuArchitecture ?? '—'} · ${profile.gpuPcieInterface ?? '—'})`,
    `- **Driver / VBIOS:** \`${profile.driverVersion}\` / \`${profile.vbios ?? '—'}\``,
    `- **CPU:** ${profile.cpuName}${profile.cpuCores ? ` (${profile.cpuCores}C/${profile.cpuThreads ?? '?'}T, ${profile.cpuSocket ?? '—'})` : ''}`,
    `- **Chipset / Board:** ${profile.chipsetName ?? '—'} / ${profile.motherboardModel ?? '—'}`,
    `- **Memory:** ${profile.ramGb} GB ${profile.ramType ?? ''} @ ${profile.ramSpeedMts ?? '?'} MT/s${profile.ramTimings ? ` (${profile.ramTimings})` : ''}${profile.ramEcc ? ' ECC' : ''}`,
    `- **Storage / PSU:** ${profile.storageSpec ?? '—'} · ${profile.psuSpec ?? '—'}`,
    `- **OS / Cooling:** ${profile.osVersion ?? '—'} · ${profile.chassisCooling ?? '—'}`,
    `- **Exported (UTC):** \`${new Date().toISOString()}\``,
    '',
  ]

  if (!profileRuns.length) {
    specLines.push('_No completed benchmark runs recorded for this profile yet._')
    return specLines.join('\n')
  }

  specLines.push(
    '| Preset | Module | Result | Efficiency | CV% | Status |',
    '| --- | --- | ---: | ---: | ---: | --- |'
  )
  for (const r of profileRuns) {
    const baseVal = r.primaryMetricValue != null ? `${r.primaryMetricValue.toFixed(2)} ${r.primaryMetricLabel}` : '—'
    const val = r.low1pctFps != null && r.primaryMetricValue != null ? `${baseVal} (1% low ${r.low1pctFps.toFixed(1)})` : baseVal
    const eff = r.efficiencyValue != null ? `${r.efficiencyValue.toFixed(2)} ${r.efficiencyLabel}` : '—'
    const cv = r.cvPct != null ? `${r.cvPct.toFixed(1)}%` : '—'
    specLines.push(`| \`${r.presetId}\` | ${r.moduleType} | ${val} | ${eff} | ${cv} | ${r.status} |`)
  }
  return specLines.join('\n')
}

export function downloadTextFile(content: string, filename: string, mime: string): void {
  const blob = new Blob([content], { type: mime })
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = filename
  link.click()
  URL.revokeObjectURL(url)
}
