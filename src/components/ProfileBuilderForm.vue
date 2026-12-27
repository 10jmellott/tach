<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCallout,
  AyuCard,
  AyuIcon,
  AyuInput,
  AyuSelect,
  AyuSwitch,
  useToast,
} from '@10jmellott/ayu-radix'
import { useBenchStore } from '@/composables/useBenchStore'
import type { CreateProfileInput, HardwareProfile } from '@/types/bench'

const store = useBenchStore()
const toast = useToast()

const mode = ref<'create' | 'edit'>('create')
const editingId = ref<string | null>(null)
const saving = ref(false)
const deleting = ref(false)

const gpuVendorFilter = ref('all')
const cpuVendorFilter = ref('all')
const ramTypeFilter = ref('all')

const form = reactive({
  label: '',
  driverVersion: '',
  vbios: '',
  ambientTempC: '22.5',
  notes: '',
  // GPU
  gpuCatalogId: '',
  gpuVendor: 'NVIDIA',
  gpuName: '',
  gpuArchitecture: '',
  vramMb: '16384',
  gpuMemoryType: 'GDDR6X',
  gpuMemoryBusBit: '256',
  gpuMemoryBandwidthGbps: '736',
  gpuPcieInterface: 'PCIe 4.0 x16',
  gpuTdpW: '320',
  gpuFp8Native: false,
  // CPU
  cpuCatalogId: '',
  cpuVendor: 'AMD',
  cpuName: '',
  cpuArchitecture: '',
  cpuSocket: 'AM5',
  cpuCores: '8',
  cpuThreads: '16',
  // Chipset & Board
  chipsetId: '',
  chipsetName: '',
  motherboardModel: '',
  biosVersion: '',
  // Memory
  ramCatalogId: '',
  ramGb: '32',
  ramType: 'DDR5',
  ramSpeedMts: '6000',
  ramTimings: '30-36-36-76',
  ramChannels: 'Dual Channel (2 DIMMs)',
  ramEcc: false,
  // Platform & Environment
  storagePresetId: '',
  storageSpec: 'PCIe 4.0 x4 NVMe SSD',
  psuPresetId: '',
  psuSpec: 'ATX 3.0 1000W (80+ Gold, 12VHPWR 600W)',
  primaryDisplay: '3840x2160@144Hz HDR',
  secondaryDisplay: '2560x1440@144Hz SDR',
  hdrEnabled: true,
  vrrMode: 'FreeSync / G-Sync Compatible',
  osPresetId: '',
  osVersion: 'Windows 11 Pro 24H2',
  powerPlan: 'High Performance',
  coolingPresetId: '',
  chassisCooling: 'Closed Mid-Tower (360mm AIO)',
  rebarEnabled: true,
  hagsEnabled: true,
})

const catalog = computed(() => store.catalog)

const gpuVendorOptions = computed(() => {
  const vendors = new Set((catalog.value?.gpus ?? []).map((g) => g.vendor))
  return [
    { value: 'all', label: 'All Vendors' },
    ...Array.from(vendors).sort().map((v) => ({ value: v, label: v })),
  ]
})

const cpuVendorOptions = computed(() => {
  const vendors = new Set((catalog.value?.cpus ?? []).map((c) => c.vendor))
  return [
    { value: 'all', label: 'All Vendors' },
    ...Array.from(vendors).sort().map((v) => ({ value: v, label: v })),
  ]
})

const ramTypeOptions = computed(() => {
  const types = new Set((catalog.value?.memoryKits ?? []).map((m) => m.memType))
  return [
    { value: 'all', label: 'All Memory Types' },
    ...Array.from(types).sort().map((t) => ({ value: t, label: t })),
  ]
})

const gpuSelectOptions = computed(() => [
  { value: '', label: 'Select GPU from catalog (optional)…' },
  ...(catalog.value?.gpus ?? [])
    .filter((g) => gpuVendorFilter.value === 'all' || g.vendor === gpuVendorFilter.value)
    .map((g) => ({
      value: g.id,
      label: `${g.vendor} · ${g.modelName} (${Math.round(g.vramMb / 1024)} GB ${g.memoryType})`,
    })),
])

const cpuSelectOptions = computed(() => [
  { value: '', label: 'Select CPU from catalog (optional)…' },
  ...(catalog.value?.cpus ?? [])
    .filter((c) => cpuVendorFilter.value === 'all' || c.vendor === cpuVendorFilter.value)
    .map((c) => ({
      value: c.id,
      label: `${c.vendor} · ${c.modelName} (${c.socket}, ${c.cores}C/${c.threads}T)`,
    })),
])

const chipsetSelectOptions = computed(() => [
  { value: '', label: 'Select chipset from catalog (optional)…' },
  ...(catalog.value?.chipsets ?? []).map((ch) => ({
    value: ch.id,
    label: `${ch.name} (${ch.socket} · ${ch.memoryTypes.join('/')})`,
  })),
])

const memorySelectOptions = computed(() => [
  { value: '', label: 'Select memory kit from catalog (optional)…' },
  ...(catalog.value?.memoryKits ?? [])
    .filter((m) => ramTypeFilter.value === 'all' || m.memType === ramTypeFilter.value)
    .map((m) => ({
      value: m.id,
      label: `${m.label} (${m.memType} · ${m.timings}${m.ecc ? ' · ECC' : ''})`,
    })),
])

const ramCapacityOptions = computed(() =>
  (catalog.value?.platformOptions.ramCapacitiesGb ?? [16, 32, 64, 96, 128, 192, 256]).map((gb) => ({
    value: String(gb),
    label: `${gb} GB`,
  }))
)

const ramChannelOptions = computed(() =>
  (catalog.value?.platformOptions.ramChannelConfigs ?? ['Dual Channel (2 DIMMs)']).map((c) => ({
    value: c,
    label: c,
  }))
)

const storageOptions = computed(() => [
  { value: '', label: 'Custom / keep manual spec' },
  ...(catalog.value?.platformOptions.storage ?? []).map((o) => ({ value: o.id, label: `${o.label} — ${o.spec}` })),
])

const psuOptions = computed(() => [
  { value: '', label: 'Custom / keep manual spec' },
  ...(catalog.value?.platformOptions.psus ?? []).map((o) => ({ value: o.id, label: `${o.label} — ${o.spec}` })),
])

const displayOptions = computed(() => [
  { value: '', label: 'Custom / manual display string' },
  ...(catalog.value?.platformOptions.displays ?? []).map((o) => ({ value: o.spec, label: `${o.label} (${o.spec})` })),
])

const osOptions = computed(() => [
  { value: '', label: 'Custom / keep manual OS' },
  ...(catalog.value?.platformOptions.osConfigs ?? []).map((o) => ({ value: o.id, label: `${o.label} — ${o.spec}` })),
])

const coolingOptions = computed(() => [
  { value: '', label: 'Custom / keep manual cooling' },
  ...(catalog.value?.platformOptions.coolingOptions ?? []).map((o) => ({ value: o.id, label: `${o.label} — ${o.spec}` })),
])

const editProfileOptions = computed(() => [
  { value: '', label: 'Create new blank profile' },
  ...store.profiles.map((p) => ({ value: p.id, label: `Edit: ${p.label}` })),
])

const selectedChipset = computed(() =>
  (catalog.value?.chipsets ?? []).find((ch) => ch.id === form.chipsetId) ?? null
)

const socketMismatchWarning = computed(() => {
  const ch = selectedChipset.value
  const sock = form.cpuSocket.trim()
  if (!ch || !sock) return null
  if (ch.socket.toLowerCase() === sock.toLowerCase()) return null
  return `CPU socket (${sock}) does not match selected chipset ${ch.name} socket (${ch.socket}). Verify motherboard selection before saving.`
})

const ramTypeMismatchWarning = computed(() => {
  const ch = selectedChipset.value
  const rt = form.ramType.trim()
  if (!ch || !rt || !ch.memoryTypes.length) return null
  const matched = ch.memoryTypes.some((allowed) => {
    const a = allowed.toLowerCase()
    const r = rt.toLowerCase()
    return r === a || r.startsWith(a) || a.startsWith(r)
  })
  if (matched) return null
  return `Selected memory type (${rt}) is not listed as supported by chipset ${ch.name} (${ch.memoryTypes.join(', ')}).`
})

function applyGpuCatalog(id: string) {
  form.gpuCatalogId = id
  const gpu = catalog.value?.gpus.find((g) => g.id === id)
  if (!gpu) return
  form.gpuVendor = gpu.vendor
  form.gpuName = gpu.modelName
  form.gpuArchitecture = gpu.architecture
  form.vramMb = String(gpu.vramMb)
  form.gpuMemoryType = gpu.memoryType
  form.gpuMemoryBusBit = String(gpu.memoryBusBit)
  form.gpuMemoryBandwidthGbps = String(gpu.memoryBandwidthGbps)
  form.gpuPcieInterface = gpu.pcieInterface
  form.gpuTdpW = String(gpu.tdpW)
  form.gpuFp8Native = gpu.fp8Native
  if (!form.label.trim() && mode.value === 'create') {
    form.label = `Rig — ${gpu.modelName.replace(/^NVIDIA GeForce |^AMD Radeon |^Intel |^Apple /i, '')}`
  }
}

function applyCpuCatalog(id: string) {
  form.cpuCatalogId = id
  const cpu = catalog.value?.cpus.find((c) => c.id === id)
  if (!cpu) return
  form.cpuVendor = cpu.vendor
  form.cpuName = cpu.modelName
  form.cpuArchitecture = cpu.architecture
  form.cpuSocket = cpu.socket
  form.cpuCores = String(cpu.cores)
  form.cpuThreads = String(cpu.threads)
}

function applyChipsetCatalog(id: string) {
  form.chipsetId = id
  const ch = catalog.value?.chipsets.find((c) => c.id === id)
  if (!ch) return
  form.chipsetName = ch.name
  form.rebarEnabled = ch.supportsRebar
}

function applyMemoryCatalog(id: string) {
  form.ramCatalogId = id
  const kit = catalog.value?.memoryKits.find((m) => m.id === id)
  if (!kit) return
  form.ramType = kit.memType
  form.ramSpeedMts = String(kit.speedMts)
  form.ramTimings = kit.timings
  form.ramEcc = kit.ecc
  if (kit.capacitiesGb.length && !kit.capacitiesGb.includes(Number(form.ramGb))) {
    form.ramGb = String(kit.capacitiesGb[0])
  }
}

function applyStoragePreset(id: string) {
  form.storagePresetId = id
  const opt = catalog.value?.platformOptions.storage.find((o) => o.id === id)
  if (opt) form.storageSpec = opt.spec
}

function applyPsuPreset(id: string) {
  form.psuPresetId = id
  const opt = catalog.value?.platformOptions.psus.find((o) => o.id === id)
  if (opt) form.psuSpec = `${opt.label} (${opt.spec})`
}

function applyOsPreset(id: string) {
  form.osPresetId = id
  const opt = catalog.value?.platformOptions.osConfigs.find((o) => o.id === id)
  if (opt) {
    form.osVersion = opt.label
    form.powerPlan = opt.spec
  }
}

function applyCoolingPreset(id: string) {
  form.coolingPresetId = id
  const opt = catalog.value?.platformOptions.coolingOptions.find((o) => o.id === id)
  if (opt) form.chassisCooling = `${opt.label} (${opt.spec})`
}

function applyPrimaryDisplayPreset(val: string) {
  if (val) form.primaryDisplay = val
}

function applySecondaryDisplayPreset(val: string) {
  if (val) form.secondaryDisplay = val
}

function resetToCreate() {
  mode.value = 'create'
  editingId.value = null
  gpuVendorFilter.value = 'all'
  cpuVendorFilter.value = 'all'
  ramTypeFilter.value = 'all'
  Object.assign(form, {
    label: '',
    driverVersion: '',
    vbios: '',
    ambientTempC: '22.5',
    notes: '',
    gpuCatalogId: '',
    gpuVendor: 'NVIDIA',
    gpuName: '',
    gpuArchitecture: '',
    vramMb: '16384',
    gpuMemoryType: 'GDDR6X',
    gpuMemoryBusBit: '256',
    gpuMemoryBandwidthGbps: '736',
    gpuPcieInterface: 'PCIe 4.0 x16',
    gpuTdpW: '320',
    gpuFp8Native: false,
    cpuCatalogId: '',
    cpuVendor: 'AMD',
    cpuName: '',
    cpuArchitecture: '',
    cpuSocket: 'AM5',
    cpuCores: '8',
    cpuThreads: '16',
    chipsetId: '',
    chipsetName: '',
    motherboardModel: '',
    biosVersion: '',
    ramCatalogId: '',
    ramGb: '32',
    ramType: 'DDR5',
    ramSpeedMts: '6000',
    ramTimings: '30-36-36-76',
    ramChannels: 'Dual Channel (2 DIMMs)',
    ramEcc: false,
    storagePresetId: '',
    storageSpec: 'PCIe 4.0 x4 NVMe SSD',
    psuPresetId: '',
    psuSpec: 'ATX 3.0 1000W (80+ Gold, 12VHPWR 600W)',
    primaryDisplay: '3840x2160@144Hz HDR',
    secondaryDisplay: '2560x1440@144Hz SDR',
    hdrEnabled: true,
    vrrMode: 'FreeSync / G-Sync Compatible',
    osPresetId: '',
    osVersion: 'Windows 11 Pro 24H2',
    powerPlan: 'High Performance',
    coolingPresetId: '',
    chassisCooling: 'Closed Mid-Tower (360mm AIO)',
    rebarEnabled: true,
    hagsEnabled: true,
  })
}

function loadProfileIntoForm(p: HardwareProfile) {
  mode.value = 'edit'
  editingId.value = p.id
  let primary = '3840x2160@144Hz HDR'
  let secondary = ''
  let hdrEnabled = false
  let vrrMode = 'Adaptive Sync'
  try {
    const mon = JSON.parse(p.monitorConfigJson) as {
      primary?: string
      secondary?: string
      hdrEnabled?: boolean
      vrrMode?: string
    }
    if (mon.primary) primary = mon.primary
    if (mon.secondary) secondary = mon.secondary
    if (typeof mon.hdrEnabled === 'boolean') hdrEnabled = mon.hdrEnabled
    if (mon.vrrMode) vrrMode = mon.vrrMode
  } catch {
    // Keep defaults
  }

  Object.assign(form, {
    label: p.label,
    driverVersion: p.driverVersion,
    vbios: p.vbios ?? '',
    ambientTempC: p.ambientTempC != null ? String(p.ambientTempC) : '',
    notes: p.notes ?? '',
    gpuCatalogId: p.gpuCatalogId ?? '',
    gpuVendor: p.gpuVendor,
    gpuName: p.gpuName,
    gpuArchitecture: p.gpuArchitecture ?? '',
    vramMb: String(p.vramMb),
    gpuMemoryType: p.gpuMemoryType ?? '',
    gpuMemoryBusBit: p.gpuMemoryBusBit != null ? String(p.gpuMemoryBusBit) : '',
    gpuMemoryBandwidthGbps: p.gpuMemoryBandwidthGbps != null ? String(p.gpuMemoryBandwidthGbps) : '',
    gpuPcieInterface: p.gpuPcieInterface ?? '',
    gpuTdpW: p.gpuTdpW != null ? String(p.gpuTdpW) : '',
    gpuFp8Native: p.gpuFp8Native,
    cpuCatalogId: p.cpuCatalogId ?? '',
    cpuVendor: p.cpuVendor ?? '',
    cpuName: p.cpuName,
    cpuArchitecture: p.cpuArchitecture ?? '',
    cpuSocket: p.cpuSocket ?? '',
    cpuCores: p.cpuCores != null ? String(p.cpuCores) : '',
    cpuThreads: p.cpuThreads != null ? String(p.cpuThreads) : '',
    chipsetId: p.chipsetId ?? '',
    chipsetName: p.chipsetName ?? '',
    motherboardModel: p.motherboardModel ?? '',
    biosVersion: p.biosVersion ?? '',
    ramCatalogId: p.ramCatalogId ?? '',
    ramGb: String(p.ramGb),
    ramType: p.ramType ?? '',
    ramSpeedMts: p.ramSpeedMts != null ? String(p.ramSpeedMts) : '',
    ramTimings: p.ramTimings ?? '',
    ramChannels: p.ramChannels ?? 'Dual Channel (2 DIMMs)',
    ramEcc: p.ramEcc,
    storagePresetId: '',
    storageSpec: p.storageSpec ?? '',
    psuPresetId: '',
    psuSpec: p.psuSpec ?? '',
    primaryDisplay: primary,
    secondaryDisplay: secondary,
    hdrEnabled,
    vrrMode,
    osPresetId: '',
    osVersion: p.osVersion ?? '',
    powerPlan: p.powerPlan ?? '',
    coolingPresetId: '',
    chassisCooling: p.chassisCooling ?? '',
    rebarEnabled: p.rebarEnabled,
    hagsEnabled: p.hagsEnabled,
  })
}

function onSelectEditProfile(id: string) {
  if (!id) {
    resetToCreate()
    return
  }
  const target = store.profiles.find((p) => p.id === id)
  if (target) loadProfileIntoForm(target)
}

watch(
  () => store.profileBuilderDraft,
  (draft) => {
    if (!draft) return
    if (draft.mode === 'edit' && draft.editingProfileId) {
      const target = store.profiles.find((p) => p.id === draft.editingProfileId)
      if (target) loadProfileIntoForm(target)
    } else if (draft.mode === 'create') {
      if (mode.value === 'edit' || (!draft.gpuCatalogId && !draft.cpuCatalogId && !draft.chipsetId && !draft.ramCatalogId)) {
        resetToCreate()
      }
      if (draft.gpuCatalogId) applyGpuCatalog(draft.gpuCatalogId)
      if (draft.cpuCatalogId) applyCpuCatalog(draft.cpuCatalogId)
      if (draft.chipsetId) applyChipsetCatalog(draft.chipsetId)
      if (draft.ramCatalogId) applyMemoryCatalog(draft.ramCatalogId)
    }
    store.clearProfileBuilderDraft()
  },
  { immediate: true }
)

function parseOptInt(v: string): number | null {
  const n = Number(v.trim())
  return v.trim() !== '' && Number.isFinite(n) ? Math.round(n) : null
}

function parseOptFloat(v: string): number | null {
  const n = Number(v.trim())
  return v.trim() !== '' && Number.isFinite(n) ? n : null
}

function buildInput(): CreateProfileInput {
  return {
    label: form.label.trim(),
    gpuVendor: form.gpuVendor.trim() || 'Other',
    gpuName: form.gpuName.trim(),
    vramMb: Number(form.vramMb) || 16384,
    driverVersion: form.driverVersion.trim() || 'Unknown',
    vbios: form.vbios.trim() || null,
    cpuName: form.cpuName.trim() || 'Unspecified CPU',
    ramGb: Number(form.ramGb) || 32,
    rebarEnabled: form.rebarEnabled,
    hagsEnabled: form.hagsEnabled,
    monitorConfigJson: JSON.stringify({
      primary: form.primaryDisplay.trim() || '3840x2160@144Hz HDR',
      secondary: form.secondaryDisplay.trim() || undefined,
      hdrEnabled: form.hdrEnabled,
      vrrMode: form.vrrMode.trim() || 'Adaptive Sync',
    }),
    ambientTempC: parseOptFloat(form.ambientTempC),
    notes: form.notes.trim() || null,
    gpuCatalogId: form.gpuCatalogId || null,
    gpuArchitecture: form.gpuArchitecture.trim() || null,
    gpuMemoryType: form.gpuMemoryType.trim() || null,
    gpuMemoryBusBit: parseOptInt(form.gpuMemoryBusBit),
    gpuMemoryBandwidthGbps: parseOptFloat(form.gpuMemoryBandwidthGbps),
    gpuPcieInterface: form.gpuPcieInterface.trim() || null,
    gpuTdpW: parseOptInt(form.gpuTdpW),
    gpuFp8Native: form.gpuFp8Native,
    cpuCatalogId: form.cpuCatalogId || null,
    cpuVendor: form.cpuVendor.trim() || null,
    cpuArchitecture: form.cpuArchitecture.trim() || null,
    cpuSocket: form.cpuSocket.trim() || null,
    cpuCores: parseOptInt(form.cpuCores),
    cpuThreads: parseOptInt(form.cpuThreads),
    chipsetId: form.chipsetId || null,
    chipsetName: form.chipsetName.trim() || null,
    motherboardModel: form.motherboardModel.trim() || null,
    biosVersion: form.biosVersion.trim() || null,
    ramCatalogId: form.ramCatalogId || null,
    ramType: form.ramType.trim() || null,
    ramSpeedMts: parseOptInt(form.ramSpeedMts),
    ramTimings: form.ramTimings.trim() || null,
    ramChannels: form.ramChannels.trim() || null,
    ramEcc: form.ramEcc,
    storageSpec: form.storageSpec.trim() || null,
    psuSpec: form.psuSpec.trim() || null,
    osVersion: form.osVersion.trim() || null,
    powerPlan: form.powerPlan.trim() || null,
    chassisCooling: form.chassisCooling.trim() || null,
  }
}

async function handleSave() {
  if (!form.label.trim() || !form.gpuName.trim()) {
    toast.push({
      title: 'Missing required fields',
      description: 'Enter a profile label and GPU model name before saving.',
      variant: 'warning',
    })
    return
  }
  saving.value = true
  try {
    const payload = buildInput()
    if (mode.value === 'edit' && editingId.value) {
      const updated = await store.updateProfile(editingId.value, payload)
      toast.push({
        title: 'Hardware profile updated',
        description: `Saved full platform record for ${updated.label}.`,
        variant: 'success',
      })
    } else {
      const created = await store.createProfile(payload)
      loadProfileIntoForm(created)
      toast.push({
        title: 'Hardware profile created',
        description: `${created.label} saved to SQLite and set active.`,
        variant: 'success',
      })
    }
  } catch (err) {
    toast.push({
      title: 'Failed to save profile',
      description: err instanceof Error ? err.message : String(err),
      variant: 'error',
    })
  } finally {
    saving.value = false
  }
}

async function handleDelete() {
  if (!editingId.value) return
  deleting.value = true
  try {
    const label = form.label
    await store.deleteProfile(editingId.value)
    resetToCreate()
    toast.push({
      title: 'Profile deleted',
      description: `Removed '${label}' from hardware profiles.`,
      variant: 'info',
    })
  } catch (err) {
    toast.push({
      title: 'Delete blocked',
      description: err instanceof Error ? err.message : String(err),
      variant: 'warning',
    })
  } finally {
    deleting.value = false
  }
}
</script>

<template>
  <form class="gbs-stack" @submit.prevent="handleSave">
    <!-- Mode Selector & Save Bar -->
    <AyuCard variant="elevated" padding="md">
      <div class="gbs-builder-bar">
        <div class="gbs-builder-bar__left">
          <AyuBadge :tone="mode === 'edit' ? 'warning' : 'success'" variant="soft" mono>
            {{ mode === 'edit' ? 'EDITING EXISTING' : 'NEW PROFILE' }}
          </AyuBadge>
          <div class="gbs-builder-switcher">
            <AyuSelect
              :model-value="editingId ?? ''"
              :options="editProfileOptions"
              mode="native"
              @update:model-value="onSelectEditProfile"
            />
          </div>
        </div>
        <div class="gbs-actions">
          <AyuButton v-if="mode === 'edit'" type="button" variant="secondary" @click="resetToCreate">
            New Blank Profile
          </AyuButton>
          <AyuButton
            v-if="mode === 'edit'"
            type="button"
            variant="destructive"
            :loading="deleting"
            @click="handleDelete"
          >
            <AyuIcon name="trash" size="sm" />
            Delete
          </AyuButton>
          <AyuButton type="submit" variant="primary" :loading="saving">
            <AyuIcon name="check" size="sm" />
            {{ mode === 'edit' ? 'Save Changes' : 'Create Profile' }}
          </AyuButton>
        </div>
      </div>
    </AyuCard>

    <AyuCallout v-if="socketMismatchWarning" tone="warning" title="CPU / Chipset Socket Mismatch">
      {{ socketMismatchWarning }}
    </AyuCallout>

    <AyuCallout v-if="ramTypeMismatchWarning" tone="warning" title="Memory Type Compatibility Notice">
      {{ ramTypeMismatchWarning }}
    </AyuCallout>

    <!-- 1. Identity & Notes -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">1. Identity &amp; Test Conditions</h2>
        <span class="gbs-muted-sm">Label, driver stack, VBIOS, and ambient room temperature</span>
      </div>
      <div class="gbs-form-grid">
        <AyuInput v-model="form.label" label="Profile Label" placeholder="e.g. Rig C — RTX 5090 / 9950X3D" required />
        <AyuInput v-model="form.driverVersion" label="GPU Driver Version" placeholder="e.g. 572.60 / Adrenalin 25.3.1 / Mesa 24.3" mono />
        <AyuInput v-model="form.vbios" label="VBIOS / Firmware" placeholder="e.g. 95.03.44.00.89" mono />
        <AyuInput v-model="form.ambientTempC" label="Ambient Room Temp (°C)" inputmode="numeric" mono />
      </div>
      <div class="gbs-stack-sm">
        <label for="profile-notes" class="gbs-field-label">Test Notes &amp; Overclock / Power Limit Details</label>
        <textarea
          id="profile-notes"
          v-model="form.notes"
          class="gbs-textarea gbs-notes-area"
          placeholder="Document stock vs undervolt, fan curve, EXPO/XMP status, or swap deltas…"
        />
      </div>
    </AyuCard>

    <!-- 2. GPU -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">2. Graphics Processor (GPU)</h2>
        <AyuBadge tone="primary" variant="soft" mono>{{ catalog?.gpus.length ?? 0 }} CATALOGED</AyuBadge>
      </div>
      <div class="gbs-catalog-pick-row">
        <div class="gbs-filter-narrow">
          <AyuSelect v-model="gpuVendorFilter" label="Filter Vendor" :options="gpuVendorOptions" mode="native" />
        </div>
        <div class="gbs-filter-grow">
          <AyuSelect
            :model-value="form.gpuCatalogId"
            label="Pick GPU from Seeded Catalog (Auto-Fills Specs)"
            :options="gpuSelectOptions"
            mode="native"
            @update:model-value="applyGpuCatalog"
          />
        </div>
      </div>
      <div class="gbs-form-grid">
        <AyuInput v-model="form.gpuVendor" label="GPU Vendor" placeholder="NVIDIA / AMD / Intel / Apple" />
        <AyuInput v-model="form.gpuName" label="Exact GPU Model (AIB / SKU)" placeholder="e.g. Sapphire NITRO+ RX 9070 XT" required />
        <AyuInput v-model="form.gpuArchitecture" label="Architecture" placeholder="Blackwell / RDNA 4 / Battlemage / M4" />
        <AyuInput v-model="form.vramMb" label="VRAM (MiB)" inputmode="numeric" mono />
        <AyuInput v-model="form.gpuMemoryType" label="Memory Type" placeholder="GDDR7 / GDDR6X / HBM3e / Unified" mono />
        <AyuInput v-model="form.gpuMemoryBusBit" label="Bus Width (bit)" inputmode="numeric" mono />
        <AyuInput v-model="form.gpuMemoryBandwidthGbps" label="Memory Bandwidth (GB/s)" inputmode="numeric" mono />
        <AyuInput v-model="form.gpuPcieInterface" label="PCIe Interface" placeholder="PCIe 5.0 x16" mono />
        <AyuInput v-model="form.gpuTdpW" label="Rated TDP / TBP (W)" inputmode="numeric" mono />
      </div>
      <AyuSwitch v-model="form.gpuFp8Native" label="Native Hardware FP8 Compute Support" />
    </AyuCard>

    <!-- 3. CPU & Motherboard Chipset -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">3. Processor (CPU) &amp; Motherboard Chipset</h2>
        <AyuBadge tone="info" variant="soft" mono>{{ catalog?.cpus.length ?? 0 }} CPUs · {{ catalog?.chipsets.length ?? 0 }} CHIPSETS</AyuBadge>
      </div>
      <div class="gbs-catalog-pick-row">
        <div class="gbs-filter-narrow">
          <AyuSelect v-model="cpuVendorFilter" label="Filter CPU Vendor" :options="cpuVendorOptions" mode="native" />
        </div>
        <div class="gbs-filter-grow">
          <AyuSelect
            :model-value="form.cpuCatalogId"
            label="Pick CPU from Seeded Catalog"
            :options="cpuSelectOptions"
            mode="native"
            @update:model-value="applyCpuCatalog"
          />
        </div>
      </div>
      <div class="gbs-form-grid">
        <AyuInput v-model="form.cpuVendor" label="CPU Vendor" placeholder="AMD / Intel / Apple" />
        <AyuInput v-model="form.cpuName" label="CPU Model" placeholder="e.g. AMD Ryzen 7 9800X3D" />
        <AyuInput v-model="form.cpuArchitecture" label="CPU Architecture" placeholder="Zen 5 / Arrow Lake / Raptor Lake" />
        <AyuInput v-model="form.cpuSocket" label="Socket" placeholder="AM5 / LGA1851 / LGA1700 / sTR5" mono />
        <AyuInput v-model="form.cpuCores" label="Cores" inputmode="numeric" mono />
        <AyuInput v-model="form.cpuThreads" label="Threads" inputmode="numeric" mono />
      </div>
      <div class="gbs-catalog-pick-row">
        <div class="gbs-filter-grow">
          <AyuSelect
            :model-value="form.chipsetId"
            label="Pick Motherboard Chipset from Catalog"
            :options="chipsetSelectOptions"
            mode="native"
            @update:model-value="applyChipsetCatalog"
          />
        </div>
      </div>
      <div class="gbs-form-grid">
        <AyuInput v-model="form.chipsetName" label="Chipset" placeholder="e.g. AMD X870E / Intel Z890" />
        <AyuInput v-model="form.motherboardModel" label="Motherboard Model" placeholder="e.g. ASUS ProArt X870E-Creator WiFi" />
        <AyuInput v-model="form.biosVersion" label="BIOS / UEFI Revision" placeholder="e.g. 2604" mono />
      </div>
    </AyuCard>

    <!-- 4. System Memory (RAM) -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">4. System Memory (RAM)</h2>
        <AyuBadge tone="warning" variant="soft" mono>{{ catalog?.memoryKits.length ?? 0 }} MEMORY KITS</AyuBadge>
      </div>
      <div class="gbs-catalog-pick-row">
        <div class="gbs-filter-narrow">
          <AyuSelect v-model="ramTypeFilter" label="Filter Memory Type" :options="ramTypeOptions" mode="native" />
        </div>
        <div class="gbs-filter-grow">
          <AyuSelect
            :model-value="form.ramCatalogId"
            label="Pick Memory Kit / Speed Tier"
            :options="memorySelectOptions"
            mode="native"
            @update:model-value="applyMemoryCatalog"
          />
        </div>
      </div>
      <div class="gbs-form-grid">
        <AyuSelect v-model="form.ramGb" label="Total Capacity" :options="ramCapacityOptions" mode="native" />
        <AyuInput v-model="form.ramType" label="Memory Type" placeholder="DDR5 / CUDIMM / DDR4 / LPDDR5X" />
        <AyuInput v-model="form.ramSpeedMts" label="Speed (MT/s)" inputmode="numeric" mono />
        <AyuInput v-model="form.ramTimings" label="Primary Timings" placeholder="30-36-36-76" mono />
        <AyuSelect v-model="form.ramChannels" label="Channel Topology" :options="ramChannelOptions" mode="native" />
      </div>
      <AyuSwitch v-model="form.ramEcc" label="ECC / Registered Memory Enabled" />
    </AyuCard>

    <!-- 5. Platform, Power, Display & OS -->
    <AyuCard variant="elevated" padding="lg">
      <div class="gbs-card-head">
        <h2 class="gbs-section-title">5. Storage, Power, Displays, OS &amp; Firmware Flags</h2>
        <span class="gbs-muted-sm">Ensures reproducible A/B parity records</span>
      </div>
      <div class="gbs-form-grid">
        <AyuSelect
          :model-value="form.storagePresetId"
          label="Storage Preset"
          :options="storageOptions"
          mode="native"
          @update:model-value="applyStoragePreset"
        />
        <AyuInput v-model="form.storageSpec" label="Storage Spec" placeholder="e.g. PCIe 5.0 x4 NVMe SSD (2 TB)" />
        <AyuSelect
          :model-value="form.psuPresetId"
          label="PSU Preset"
          :options="psuOptions"
          mode="native"
          @update:model-value="applyPsuPreset"
        />
        <AyuInput v-model="form.psuSpec" label="PSU Spec" placeholder="e.g. ATX 3.1 1000W 80+ Platinum" />
        <AyuSelect
          :model-value="''"
          label="Primary Display Preset"
          :options="displayOptions"
          mode="native"
          @update:model-value="applyPrimaryDisplayPreset"
        />
        <AyuInput v-model="form.primaryDisplay" label="Primary Display Topology" mono />
        <AyuSelect
          :model-value="''"
          label="Secondary Display Preset"
          :options="displayOptions"
          mode="native"
          @update:model-value="applySecondaryDisplayPreset"
        />
        <AyuInput v-model="form.secondaryDisplay" label="Secondary Display Topology" placeholder="Optional" mono />
        <AyuInput v-model="form.vrrMode" label="VRR / Sync Mode" placeholder="FreeSync / G-Sync Compatible" />
        <AyuSelect
          :model-value="form.osPresetId"
          label="OS / Power Plan Preset"
          :options="osOptions"
          mode="native"
          @update:model-value="applyOsPreset"
        />
        <AyuInput v-model="form.osVersion" label="Operating System" placeholder="Windows 11 Pro 24H2 / Ubuntu 24.04" />
        <AyuInput v-model="form.powerPlan" label="Power Plan / Governor" placeholder="High Performance / performance" />
        <AyuSelect
          :model-value="form.coolingPresetId"
          label="Chassis / Cooling Preset"
          :options="coolingOptions"
          mode="native"
          @update:model-value="applyCoolingPreset"
        />
        <AyuInput v-model="form.chassisCooling" label="Chassis &amp; Cooling Spec" placeholder="Open Test Bench / 360mm AIO" />
      </div>
      <div class="gbs-toggle-row">
        <AyuSwitch v-model="form.rebarEnabled" label="Resizable BAR / Smart Access Memory (SAM)" />
        <AyuSwitch v-model="form.hagsEnabled" label="Hardware-Accelerated GPU Scheduling (HAGS)" />
        <AyuSwitch v-model="form.hdrEnabled" label="HDR Enabled on Primary Display" />
      </div>
    </AyuCard>

    <div class="gbs-actions gbs-save-footer">
      <AyuButton v-if="mode === 'edit'" type="button" variant="secondary" @click="resetToCreate">
        Reset to New Profile
      </AyuButton>
      <AyuButton type="submit" variant="primary" :loading="saving">
        <AyuIcon name="check" size="sm" />
        {{ mode === 'edit' ? 'Save Profile Changes' : 'Save New Profile & Activate' }}
      </AyuButton>
    </div>
  </form>
</template>

<style scoped>
.gbs-builder-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
}

.gbs-builder-bar__left {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
  min-width: 0;
  flex: 1 1 320px;
}

.gbs-builder-switcher {
  min-width: 240px;
  flex: 1 1 240px;
  max-width: 380px;
}

.gbs-catalog-pick-row {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: var(--space-3);
}

.gbs-filter-narrow {
  flex: 0 1 200px;
  min-width: 170px;
}

.gbs-filter-grow {
  flex: 1 1 320px;
  min-width: 260px;
}

.gbs-field-label {
  font-family: var(--font-label);
  font-size: var(--text-label-md);
  color: var(--text-strong);
}

.gbs-muted-sm {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}

.gbs-notes-area {
  min-height: 76px;
}

.gbs-toggle-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-4);
  padding-top: var(--space-2);
  border-top: var(--border-width-thin) solid var(--border-default);
}

.gbs-save-footer {
  justify-content: flex-end;
}
</style>
