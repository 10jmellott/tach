import type { RunPhase, RunStatus } from '@/types/bench'

const RUN_PHASE_LABELS: Record<RunPhase, string> = {
  idle: 'Idle',
  preflight: 'Preflight',
  idle_baseline: 'Idle Baseline',
  warmup_run: 'Warmup Run',
  cooldown_gate: 'Cooldown Gate',
  measured_run: 'Benchmark Running',
  finalize: 'Finalizing',
  complete: 'Complete',
  aborted: 'Aborted',
  failed_oom: 'Failed (Out of Memory)',
  failed: 'Failed',
}

const RUN_STATUS_LABELS: Record<RunStatus, string> = {
  pending: 'Pending',
  running: 'Running',
  completed: 'Completed',
  failed: 'Failed',
  aborted: 'Aborted',
}

function fallbackLabel(raw: string): string {
  return raw
    .split('_')
    .filter(Boolean)
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1).toLowerCase())
    .join(' ')
}

export function formatRunPhase(phase: RunPhase | string): string {
  return RUN_PHASE_LABELS[phase as RunPhase] ?? fallbackLabel(phase)
}

export function formatRunStatus(status: RunStatus | string): string {
  return RUN_STATUS_LABELS[status as RunStatus] ?? fallbackLabel(status)
}
