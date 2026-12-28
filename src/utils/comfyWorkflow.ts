export type ComfyInputValueType = 'string' | 'multiline' | 'number' | 'boolean'

export interface ComfyInputField {
  key: string
  nodeId: string
  nodeTitle: string
  classType: string
  inputName: string
  valueType: ComfyInputValueType
  stringValue: string
  boolValue: boolean
  isInteger: boolean
  isSeed?: boolean
  randomSeed?: boolean
  isImageInput?: boolean
}

export interface ParseComfyWorkflowOptions {
  randomSeeds?: string[]
  defaultRandomSeeds?: boolean
}

/**
 * Returns true if a ComfyUI preset config JSON has at least one randomized seed field enabled.
 */
export function presetHasRandomSeeds(configJson: string): boolean {
  try {
    const cfg = JSON.parse(configJson) as Record<string, unknown>
    return (
      Array.isArray(cfg.randomSeeds) &&
      cfg.randomSeeds.some((k) => typeof k === 'string' && k.trim().length > 0)
    )
  } catch {
    return false
  }
}

/**
 * Matches ComfyUI seed parameter names and common variations
 * (e.g. seed, noise_seed, random_seed, rng_seed, subseed, KSamplerSeed).
 */
export function isSeedFieldName(inputName: string): boolean {
  const normalized = inputName.toLowerCase().replace(/[\s_-]+/g, '')
  return normalized.includes('seed')
}

/**
 * Matches ComfyUI input-image loader fields (e.g. LoadImage.image, LoadImageMask.image).
 */
export function isImageInputField(classType: string, inputName: string): boolean {
  const cls = classType.toLowerCase()
  const inp = inputName.toLowerCase()
  return cls.includes('loadimage') && inp === 'image'
}

export interface ComfyNodeGroup {
  nodeId: string
  title: string
  classType: string
  fields: ComfyInputField[]
}

export interface ComfyWorkflowSummary {
  resolution: string
  steps: number | null
  batchSize: number | null
  sampler: string
  cfg: number | null
  seed: number | null
  modelName: string
  prompt: string
}

type RawComfyNode = {
  class_type?: unknown
  inputs?: unknown
  _meta?: unknown
}

function isNodeLink(val: unknown): boolean {
  return (
    Array.isArray(val) &&
    val.length === 2 &&
    typeof val[0] === 'string' &&
    typeof val[1] === 'number'
  )
}

function getNodeTitle(nodeId: string, node: RawComfyNode): { title: string; classType: string } {
  const classType = typeof node.class_type === 'string' ? node.class_type : 'Node'
  const meta = node._meta
  const metaTitle =
    meta && typeof meta === 'object' && 'title' in meta && typeof (meta as { title?: unknown }).title === 'string'
      ? (meta as { title: string }).title.trim()
      : ''
  return {
    title: metaTitle || classType || `Node ${nodeId}`,
    classType,
  }
}

function classifyString(val: string, inputName: string): ComfyInputValueType {
  if (val.includes('\n') || val.length > 90) return 'multiline'
  const lower = inputName.toLowerCase()
  if (lower === 'prompt' || lower === 'text' || lower === 'positive' || lower === 'negative') {
    return val.length > 50 ? 'multiline' : 'string'
  }
  return 'string'
}

/**
 * Parses a ComfyUI API-format workflow JSON string and extracts every scalar
 * (non-link) input field grouped by node.
 */
export function parseComfyWorkflowNodes(
  rawJson: string,
  options?: ParseComfyWorkflowOptions
): ComfyNodeGroup[] {
  const trimmed = rawJson.trim()
  if (!trimmed || trimmed === '{}') return []

  let doc: unknown
  try {
    doc = JSON.parse(trimmed)
  } catch {
    return []
  }

  if (!doc || typeof doc !== 'object' || Array.isArray(doc)) return []

  const savedRandomSet = options?.randomSeeds ? new Set(options.randomSeeds) : null
  const groups: ComfyNodeGroup[] = []
  for (const [nodeId, rawNode] of Object.entries(doc as Record<string, unknown>)) {
    if (!rawNode || typeof rawNode !== 'object' || Array.isArray(rawNode)) continue
    const node = rawNode as RawComfyNode
    if (!node.inputs || typeof node.inputs !== 'object' || Array.isArray(node.inputs)) continue

    const { title, classType } = getNodeTitle(nodeId, node)
    const fields: ComfyInputField[] = []

    for (const [inputName, value] of Object.entries(node.inputs as Record<string, unknown>)) {
      if (isNodeLink(value)) continue
      const key = `${nodeId}::${inputName}`

      if (typeof value === 'boolean') {
        fields.push({
          key,
          nodeId,
          nodeTitle: title,
          classType,
          inputName,
          valueType: 'boolean',
          stringValue: String(value),
          boolValue: value,
          isInteger: false,
        })
      } else if (typeof value === 'number' && Number.isFinite(value)) {
        const isSeed = isSeedFieldName(inputName)
        const randomSeed = isSeed
          ? savedRandomSet
            ? savedRandomSet.has(key)
            : Boolean(options?.defaultRandomSeeds)
          : false
        fields.push({
          key,
          nodeId,
          nodeTitle: title,
          classType,
          inputName,
          valueType: 'number',
          stringValue: String(value),
          boolValue: false,
          isInteger: Number.isInteger(value),
          isSeed,
          randomSeed,
        })
      } else if (typeof value === 'string') {
        const isImageInput = isImageInputField(classType, inputName)
        fields.push({
          key,
          nodeId,
          nodeTitle: title,
          classType,
          inputName,
          valueType: isImageInput ? 'string' : classifyString(value, inputName),
          stringValue: value,
          boolValue: false,
          isInteger: false,
          isImageInput,
        })
      }
    }

    if (fields.length > 0) {
      groups.push({ nodeId, title, classType, fields })
    }
  }

  return groups
}

/**
 * Applies edited dynamic field values back into the ComfyUI API workflow JSON string.
 */
export function applyComfyFieldEdits(rawJson: string, groups: ComfyNodeGroup[]): string {
  const trimmed = rawJson.trim()
  if (!trimmed || trimmed === '{}') return rawJson

  let doc: Record<string, unknown>
  try {
    const parsed: unknown = JSON.parse(trimmed)
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return rawJson
    doc = parsed as Record<string, unknown>
  } catch {
    return rawJson
  }

  for (const group of groups) {
    const node = doc[group.nodeId]
    if (!node || typeof node !== 'object' || Array.isArray(node)) continue
    const inputs = (node as { inputs?: Record<string, unknown> }).inputs
    if (!inputs || typeof inputs !== 'object' || Array.isArray(inputs)) continue

    for (const field of group.fields) {
      if (field.valueType === 'boolean') {
        inputs[field.inputName] = field.boolValue
      } else if (field.valueType === 'number') {
        const parsedNum = Number(field.stringValue)
        if (Number.isFinite(parsedNum)) {
          inputs[field.inputName] = field.isInteger ? Math.trunc(parsedNum) : parsedNum
        }
      } else {
        inputs[field.inputName] = field.stringValue
      }
    }
  }

  return JSON.stringify(doc, null, 2)
}

/**
 * Extracts optional display-summary metadata from a ComfyUI API workflow JSON
 * for table columns (Size, Steps, Batch, Sampler) and DB sample metadata.
 */
export function summarizeComfyWorkflow(rawJson: string): ComfyWorkflowSummary {
  const summary: ComfyWorkflowSummary = {
    resolution: '',
    steps: null,
    batchSize: null,
    sampler: '',
    cfg: null,
    seed: null,
    modelName: '',
    prompt: '',
  }

  const trimmed = rawJson.trim()
  if (!trimmed || trimmed === '{}') return summary

  let doc: Record<string, RawComfyNode>
  try {
    const parsed: unknown = JSON.parse(trimmed)
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return summary
    doc = parsed as Record<string, RawComfyNode>
  } catch {
    return summary
  }

  for (const node of Object.values(doc)) {
    if (!node || typeof node !== 'object' || !node.inputs || typeof node.inputs !== 'object') continue
    const inp = node.inputs as Record<string, unknown>
    const cls = typeof node.class_type === 'string' ? node.class_type : ''

    if (!summary.resolution) {
      if (typeof inp.width === 'number' && typeof inp.height === 'number') {
        summary.resolution = `${inp.width}x${inp.height}`
      } else if (cls === 'ResolutionSelector' && typeof inp.aspect_ratio === 'string') {
        const ratio = inp.aspect_ratio.split(' ')[0] || inp.aspect_ratio
        const mp = typeof inp.megapixels === 'number' ? ` · ${inp.megapixels}MP` : ''
        summary.resolution = `${ratio}${mp}`
      }
    }
    if (summary.batchSize == null && typeof inp.batch_size === 'number') {
      summary.batchSize = inp.batch_size
    }
    if (summary.steps == null && typeof inp.steps === 'number') {
      summary.steps = inp.steps
    }
    if (summary.cfg == null && typeof inp.cfg === 'number') {
      summary.cfg = inp.cfg
    }
    if (!summary.sampler && typeof inp.sampler_name === 'string') {
      summary.sampler = inp.sampler_name
    }
    if (summary.seed == null && typeof inp.seed === 'number') {
      summary.seed = inp.seed
    }
    if (!summary.modelName && (cls.includes('Checkpoint') || cls.includes('UNET'))) {
      const m = inp.ckpt_name ?? inp.unet_name
      if (typeof m === 'string') summary.modelName = m
    }
    if (!summary.prompt && cls === 'CLIPTextEncode' && typeof inp.text === 'string' && inp.text.trim()) {
      summary.prompt = inp.text.trim()
    }
  }

  // Fallback for user prompt stored in PrimitiveStringMultiline (e.g. krea2_t2i.json)
  if (!summary.prompt) {
    for (const node of Object.values(doc)) {
      if (!node || typeof node !== 'object' || !node.inputs || typeof node.inputs !== 'object') continue
      const inp = node.inputs as Record<string, unknown>
      const meta = node._meta as { title?: string } | undefined
      const title = typeof meta?.title === 'string' ? meta.title.toLowerCase() : ''
      if (title.includes('user prompt') && typeof inp.value === 'string' && inp.value.trim()) {
        summary.prompt = inp.value.trim()
        break
      }
    }
  }

  return summary
}
