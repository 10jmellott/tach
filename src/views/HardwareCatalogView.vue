<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  AyuBadge,
  AyuButton,
  AyuCard,
  AyuIcon,
  AyuInput,
  AyuSelect,
  AyuSwitch,
  AyuTable,
  AyuTabs,
} from '@10jmellott/ayu-radix'
import type { TableColumn } from '@10jmellott/ayu-radix/components/Table.vue'
import type { TabItem } from '@10jmellott/ayu-radix/components/Tabs.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import ProfileBuilderForm from '@/components/ProfileBuilderForm.vue'

const store = useBenchStore()

const gpuSearch = ref('')
const gpuVendor = ref('all')
const gpuFp8Only = ref(false)

const cpuSearch = ref('')
const cpuVendor = ref('all')
const cpuSocket = ref('all')

const chipsetSearch = ref('')
const chipsetVendor = ref('all')
const chipsetSocket = ref('all')

const memSearch = ref('')
const memType = ref('all')
const memEccOnly = ref(false)

const tabs = computed<TabItem[]>(() => [
  { id: 'builder', label: 'Profile Builder', icon: 'edit' },
  { id: 'gpus', label: `GPUs (${store.catalog?.gpus.length ?? 0})`, icon: 'desktop' },
  { id: 'cpus', label: `CPUs (${store.catalog?.cpus.length ?? 0})`, icon: 'code' },
  { id: 'chipsets', label: `Chipsets (${store.catalog?.chipsets.length ?? 0})`, icon: 'layers' },
  { id: 'memory', label: `Memory Kits (${store.catalog?.memoryKits.length ?? 0})`, icon: 'grid' },
  { id: 'platform', label: 'Platform Presets', icon: 'settings' },
])

function vendorTone(vendor: string) {
  const v = vendor.toUpperCase()
  if (v === 'NVIDIA') return 'success'
  if (v === 'AMD') return 'warning'
  if (v === 'INTEL') return 'info'
  if (v === 'APPLE') return 'primary'
  return 'neutral'
}

// ---------- GPUs ----------
const gpuVendorOptions = computed(() => [
  { value: 'all', label: 'All Vendors' },
  ...Array.from(new Set((store.catalog?.gpus ?? []).map((g) => g.vendor)))
    .sort()
    .map((v) => ({ value: v, label: v })),
])

const gpuCols: TableColumn[] = [
  { key: 'vendor', label: 'Vendor' },
  { key: 'modelName', label: 'Model' },
  { key: 'architecture', label: 'Arch' },
  { key: 'vram', label: 'VRAM', mono: true },
  { key: 'memSpec', label: 'Memory / Bus', mono: true },
  { key: 'bandwidth', label: 'BW (GB/s)', mono: true },
  { key: 'pcie', label: 'PCIe', mono: true },
  { key: 'tdp', label: 'TDP', mono: true },
  { key: 'fp8', label: 'FP8' },
  { key: 'action', label: '' },
]

const filteredGpus = computed(() => {
  const q = gpuSearch.value.trim().toLowerCase()
  return (store.catalog?.gpus ?? [])
    .filter((g) => {
      if (gpuVendor.value !== 'all' && g.vendor !== gpuVendor.value) return false
      if (gpuFp8Only.value && !g.fp8Native) return false
      if (q) {
        return (
          g.modelName.toLowerCase().includes(q) ||
          g.architecture.toLowerCase().includes(q) ||
          g.family.toLowerCase().includes(q) ||
          g.memoryType.toLowerCase().includes(q)
        )
      }
      return true
    })
    .map((g) => ({
      id: g.id,
      vendor: g.vendor,
      modelName: g.modelName,
      architecture: g.architecture,
      vram: `${Math.round(g.vramMb / 1024)} GB`,
      memSpec: `${g.memoryType} · ${g.memoryBusBit}-bit`,
      bandwidth: `${g.memoryBandwidthGbps.toFixed(0)}`,
      pcie: g.pcieInterface,
      tdp: `${g.tdpW} W`,
      fp8: g.fp8Native ? 'Native' : 'Fallback',
      fp8Native: g.fp8Native,
      action: 'Build Profile',
    }))
})

// ---------- CPUs ----------
const cpuVendorOptions = computed(() => [
  { value: 'all', label: 'All Vendors' },
  ...Array.from(new Set((store.catalog?.cpus ?? []).map((c) => c.vendor)))
    .sort()
    .map((v) => ({ value: v, label: v })),
])

const cpuSocketOptions = computed(() => [
  { value: 'all', label: 'All Sockets' },
  ...Array.from(new Set((store.catalog?.cpus ?? []).map((c) => c.socket)))
    .sort()
    .map((s) => ({ value: s, label: s })),
])

const cpuCols: TableColumn[] = [
  { key: 'vendor', label: 'Vendor' },
  { key: 'modelName', label: 'CPU Model' },
  { key: 'architecture', label: 'Arch' },
  { key: 'socket', label: 'Socket', mono: true },
  { key: 'cores', label: 'Cores/Thr', mono: true },
  { key: 'clocks', label: 'Base/Boost', mono: true },
  { key: 'cache', label: 'L3 Cache', mono: true },
  { key: 'memory', label: 'Memory' },
  { key: 'tdp', label: 'TDP', mono: true },
  { key: 'action', label: '' },
]

const filteredCpus = computed(() => {
  const q = cpuSearch.value.trim().toLowerCase()
  return (store.catalog?.cpus ?? [])
    .filter((c) => {
      if (cpuVendor.value !== 'all' && c.vendor !== cpuVendor.value) return false
      if (cpuSocket.value !== 'all' && c.socket !== cpuSocket.value) return false
      if (q) {
        return (
          c.modelName.toLowerCase().includes(q) ||
          c.architecture.toLowerCase().includes(q) ||
          c.socket.toLowerCase().includes(q) ||
          c.family.toLowerCase().includes(q)
        )
      }
      return true
    })
    .map((c) => ({
      id: c.id,
      vendor: c.vendor,
      modelName: c.modelName,
      architecture: c.architecture,
      socket: c.socket,
      cores: `${c.cores}C / ${c.threads}T`,
      clocks: `${c.baseClockGhz.toFixed(1)}–${c.boostClockGhz.toFixed(1)} GHz`,
      cache: `${c.l3CacheMb} MB`,
      memory: c.supportedMemory,
      tdp: `${c.tdpW} W`,
      action: 'Use CPU',
    }))
})

// ---------- Chipsets ----------
const chipsetVendorOptions = computed(() => [
  { value: 'all', label: 'All Vendors' },
  ...Array.from(new Set((store.catalog?.chipsets ?? []).map((c) => c.vendor)))
    .sort()
    .map((v) => ({ value: v, label: v })),
])

const chipsetSocketOptions = computed(() => [
  { value: 'all', label: 'All Sockets' },
  ...Array.from(new Set((store.catalog?.chipsets ?? []).map((c) => c.socket)))
    .sort()
    .map((s) => ({ value: s, label: s })),
])

const chipsetCols: TableColumn[] = [
  { key: 'vendor', label: 'Vendor' },
  { key: 'name', label: 'Chipset' },
  { key: 'socket', label: 'Socket', mono: true },
  { key: 'pcieGpu', label: 'GPU PCIe', mono: true },
  { key: 'pcieNvme', label: 'NVMe PCIe', mono: true },
  { key: 'memoryTypes', label: 'Memory Types' },
  { key: 'channels', label: 'Max Ch.', mono: true },
  { key: 'rebar', label: 'ReBAR' },
  { key: 'action', label: '' },
]

const filteredChipsets = computed(() => {
  const q = chipsetSearch.value.trim().toLowerCase()
  return (store.catalog?.chipsets ?? [])
    .filter((ch) => {
      if (chipsetVendor.value !== 'all' && ch.vendor !== chipsetVendor.value) return false
      if (chipsetSocket.value !== 'all' && ch.socket !== chipsetSocket.value) return false
      if (q) {
        return (
          ch.name.toLowerCase().includes(q) ||
          ch.socket.toLowerCase().includes(q) ||
          ch.notes.toLowerCase().includes(q)
        )
      }
      return true
    })
    .map((ch) => ({
      id: ch.id,
      vendor: ch.vendor,
      name: ch.name,
      socket: ch.socket,
      pcieGpu: ch.pcieGpuGen,
      pcieNvme: ch.pcieNvmeGen,
      memoryTypes: ch.memoryTypes.join(', '),
      channels: `${ch.maxMemoryChannels}ch`,
      rebar: ch.supportsRebar ? 'Yes' : 'No',
      action: 'Use Chipset',
    }))
})

// ---------- Memory Kits ----------
const memTypeOptions = computed(() => [
  { value: 'all', label: 'All Memory Types' },
  ...Array.from(new Set((store.catalog?.memoryKits ?? []).map((m) => m.memType)))
    .sort()
    .map((t) => ({ value: t, label: t })),
])

const memCols: TableColumn[] = [
  { key: 'label', label: 'Kit / Speed Tier' },
  { key: 'memType', label: 'Type', mono: true },
  { key: 'speed', label: 'Speed', mono: true },
  { key: 'timings', label: 'Timings', mono: true },
  { key: 'bw', label: 'Dual-Ch BW', mono: true },
  { key: 'formFactor', label: 'Form Factor' },
  { key: 'ecc', label: 'ECC' },
  { key: 'standard', label: 'Profile' },
  { key: 'action', label: '' },
]

const filteredMemory = computed(() => {
  const q = memSearch.value.trim().toLowerCase()
  return (store.catalog?.memoryKits ?? [])
    .filter((m) => {
      if (memType.value !== 'all' && m.memType !== memType.value) return false
      if (memEccOnly.value && !m.ecc) return false
      if (q) {
        return (
          m.label.toLowerCase().includes(q) ||
          m.memType.toLowerCase().includes(q) ||
          m.formFactor.toLowerCase().includes(q) ||
          m.profileStandard.toLowerCase().includes(q)
        )
      }
      return true
    })
    .map((m) => ({
      id: m.id,
      label: m.label,
      memType: m.memType,
      speed: `${m.speedMts} MT/s`,
      timings: m.timings,
      bw: `${m.bandwidthGbpsDual.toFixed(1)} GB/s`,
      formFactor: m.formFactor,
      ecc: m.ecc ? 'ECC' : 'Non-ECC',
      isEcc: m.ecc,
      standard: m.profileStandard,
      action: 'Use Kit',
    }))
})

const gpuVendorSummary = computed(() => {
  const counts: Record<string, number> = {}
  for (const g of store.catalog?.gpus ?? []) counts[g.vendor] = (counts[g.vendor] ?? 0) + 1
  return Object.entries(counts)
    .sort()
    .map(([v, n]) => `${v} ${n}`)
    .join(' · ')
})

const cpuVendorSummary = computed(() => {
  const counts: Record<string, number> = {}
  for (const c of store.catalog?.cpus ?? []) counts[c.vendor] = (counts[c.vendor] ?? 0) + 1
  return Object.entries(counts)
    .sort()
    .map(([v, n]) => `${v} ${n}`)
    .join(' · ')
})
</script>

<template>
  <section class="gbs-stack">
    <div class="gbs-page-head">
      <div class="gbs-page-title-group">
        <h1 class="gbs-page-title">Hardware Catalog &amp; Profile Builder</h1>
        <p class="gbs-page-subtitle">
          Comprehensive local catalog (v{{ store.catalog?.version ?? '1.0.0' }}) for GPUs, CPUs, motherboard chipsets, memory kits, and full platform test records.
        </p>
      </div>
      <div class="gbs-actions">
        <AyuButton variant="secondary" @click="store.setActiveView('dashboard')">
          <AyuIcon name="dashboard" size="sm" />
          Back to Dashboard
        </AyuButton>
        <AyuButton variant="primary" @click="store.openProfileBuilder({ mode: 'create', editingProfileId: null })">
          <AyuIcon name="edit" size="sm" />
          New Blank Profile
        </AyuButton>
      </div>
    </div>

    <!-- 4 Catalog Summary KPIs -->
    <div class="gbs-grid-4">
      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>Seeded GPUs</span>
            <AyuBadge tone="success" variant="soft" mono>4 VENDORS</AyuBadge>
          </div>
          <div class="gbs-kpi-value">{{ store.catalog?.gpus.length ?? 0 }}</div>
          <div class="gbs-kpi-meta"><span>{{ gpuVendorSummary || 'Loading…' }}</span></div>
        </div>
      </AyuCard>

      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>Seeded CPUs</span>
            <AyuBadge tone="info" variant="soft" mono>DESKTOP / WS</AyuBadge>
          </div>
          <div class="gbs-kpi-value">{{ store.catalog?.cpus.length ?? 0 }}</div>
          <div class="gbs-kpi-meta"><span>{{ cpuVendorSummary || 'Loading…' }}</span></div>
        </div>
      </AyuCard>

      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>Motherboard Chipsets</span>
            <AyuBadge tone="primary" variant="soft" mono>PCIe 3–5</AyuBadge>
          </div>
          <div class="gbs-kpi-value">{{ store.catalog?.chipsets.length ?? 0 }}</div>
          <div class="gbs-kpi-meta"><span>AM4 · AM5 · LGA1700 · LGA1851 · sTR5</span></div>
        </div>
      </AyuCard>

      <AyuCard variant="elevated" padding="md">
        <div class="gbs-kpi-card">
          <div class="gbs-kpi-label">
            <span>Memory Speed Tiers</span>
            <AyuBadge tone="warning" variant="soft" mono>DDR4–LPDDR5X</AyuBadge>
          </div>
          <div class="gbs-kpi-value">{{ store.catalog?.memoryKits.length ?? 0 }}</div>
          <div class="gbs-kpi-meta"><span>CUDIMM · RDIMM ECC · Unified</span></div>
        </div>
      </AyuCard>
    </div>

    <AyuTabs v-model="store.catalogTab" :tabs="tabs" aria-label="Hardware catalog sections">
      <template #builder>
        <ProfileBuilderForm />
      </template>

      <template #gpus>
        <div class="gbs-stack">
          <AyuCard variant="elevated" padding="md">
            <div class="gbs-filter-bar">
              <div class="gbs-filter-search">
                <AyuInput v-model="gpuSearch" icon="search" placeholder="Search GPU model, architecture, memory…" />
              </div>
              <div class="gbs-filter-select">
                <AyuSelect v-model="gpuVendor" :options="gpuVendorOptions" mode="native" />
              </div>
              <AyuSwitch v-model="gpuFp8Only" label="Native FP8 Only" />
              <AyuBadge tone="neutral" variant="soft" mono>{{ filteredGpus.length }} SHOWN</AyuBadge>
            </div>
          </AyuCard>
          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-table-region" tabindex="0" role="region" aria-label="GPU catalog table">
              <AyuTable :columns="gpuCols" :rows="filteredGpus" compact striped>
                <template #cell-vendor="{ value }">
                  <AyuBadge :tone="vendorTone(String(value))" variant="soft" dot>{{ value }}</AyuBadge>
                </template>
                <template #cell-fp8="{ row, value }">
                  <AyuBadge :tone="row.fp8Native ? 'success' : 'neutral'" variant="soft" mono>{{ value }}</AyuBadge>
                </template>
                <template #cell-action="{ row }">
                  <AyuButton
                    size="sm"
                    variant="soft"
                    @click="store.openProfileBuilder({ mode: 'create', editingProfileId: null, gpuCatalogId: row.id })"
                  >
                    Build Profile
                  </AyuButton>
                </template>
              </AyuTable>
            </div>
          </AyuCard>
        </div>
      </template>

      <template #cpus>
        <div class="gbs-stack">
          <AyuCard variant="elevated" padding="md">
            <div class="gbs-filter-bar">
              <div class="gbs-filter-search">
                <AyuInput v-model="cpuSearch" icon="search" placeholder="Search CPU model, architecture, socket…" />
              </div>
              <div class="gbs-filter-select">
                <AyuSelect v-model="cpuVendor" :options="cpuVendorOptions" mode="native" />
              </div>
              <div class="gbs-filter-select">
                <AyuSelect v-model="cpuSocket" :options="cpuSocketOptions" mode="native" />
              </div>
              <AyuBadge tone="neutral" variant="soft" mono>{{ filteredCpus.length }} SHOWN</AyuBadge>
            </div>
          </AyuCard>
          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-table-region" tabindex="0" role="region" aria-label="CPU catalog table">
              <AyuTable :columns="cpuCols" :rows="filteredCpus" compact striped>
                <template #cell-vendor="{ value }">
                  <AyuBadge :tone="vendorTone(String(value))" variant="soft" dot>{{ value }}</AyuBadge>
                </template>
                <template #cell-action="{ row }">
                  <AyuButton
                    size="sm"
                    variant="soft"
                    @click="store.openProfileBuilder({ mode: 'create', editingProfileId: null, cpuCatalogId: row.id })"
                  >
                    Build Profile
                  </AyuButton>
                </template>
              </AyuTable>
            </div>
          </AyuCard>
        </div>
      </template>

      <template #chipsets>
        <div class="gbs-stack">
          <AyuCard variant="elevated" padding="md">
            <div class="gbs-filter-bar">
              <div class="gbs-filter-search">
                <AyuInput v-model="chipsetSearch" icon="search" placeholder="Search chipset name, socket, notes…" />
              </div>
              <div class="gbs-filter-select">
                <AyuSelect v-model="chipsetVendor" :options="chipsetVendorOptions" mode="native" />
              </div>
              <div class="gbs-filter-select">
                <AyuSelect v-model="chipsetSocket" :options="chipsetSocketOptions" mode="native" />
              </div>
              <AyuBadge tone="neutral" variant="soft" mono>{{ filteredChipsets.length }} SHOWN</AyuBadge>
            </div>
          </AyuCard>
          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-table-region" tabindex="0" role="region" aria-label="Chipset catalog table">
              <AyuTable :columns="chipsetCols" :rows="filteredChipsets" compact striped>
                <template #cell-vendor="{ value }">
                  <AyuBadge :tone="vendorTone(String(value))" variant="soft" dot>{{ value }}</AyuBadge>
                </template>
                <template #cell-action="{ row }">
                  <AyuButton
                    size="sm"
                    variant="soft"
                    @click="store.openProfileBuilder({ mode: 'create', editingProfileId: null, chipsetId: row.id })"
                  >
                    Use Chipset
                  </AyuButton>
                </template>
              </AyuTable>
            </div>
          </AyuCard>
        </div>
      </template>

      <template #memory>
        <div class="gbs-stack">
          <AyuCard variant="elevated" padding="md">
            <div class="gbs-filter-bar">
              <div class="gbs-filter-search">
                <AyuInput v-model="memSearch" icon="search" placeholder="Search DDR5, CUDIMM, ECC, timings…" />
              </div>
              <div class="gbs-filter-select">
                <AyuSelect v-model="memType" :options="memTypeOptions" mode="native" />
              </div>
              <AyuSwitch v-model="memEccOnly" label="ECC Only" />
              <AyuBadge tone="neutral" variant="soft" mono>{{ filteredMemory.length }} SHOWN</AyuBadge>
            </div>
          </AyuCard>
          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-table-region" tabindex="0" role="region" aria-label="Memory kits catalog table">
              <AyuTable :columns="memCols" :rows="filteredMemory" compact striped>
                <template #cell-ecc="{ row, value }">
                  <AyuBadge :tone="row.isEcc ? 'info' : 'neutral'" variant="soft" mono>{{ value }}</AyuBadge>
                </template>
                <template #cell-action="{ row }">
                  <AyuButton
                    size="sm"
                    variant="soft"
                    @click="store.openProfileBuilder({ mode: 'create', editingProfileId: null, ramCatalogId: row.id })"
                  >
                    Use Kit
                  </AyuButton>
                </template>
              </AyuTable>
            </div>
          </AyuCard>
        </div>
      </template>

      <template #platform>
        <div class="gbs-grid-2">
          <AyuCard variant="elevated" padding="lg">
            <h2 class="gbs-section-title">Storage Presets</h2>
            <div class="gbs-preset-list">
              <div v-for="o in store.catalog?.platformOptions.storage ?? []" :key="o.id" class="gbs-preset-item">
                <strong>{{ o.label }}</strong>
                <span class="gbs-muted-sm">{{ o.spec }}</span>
              </div>
            </div>
          </AyuCard>

          <AyuCard variant="elevated" padding="lg">
            <h2 class="gbs-section-title">Power Supplies (PSU)</h2>
            <div class="gbs-preset-list">
              <div v-for="o in store.catalog?.platformOptions.psus ?? []" :key="o.id" class="gbs-preset-item">
                <strong>{{ o.label }}</strong>
                <span class="gbs-muted-sm">{{ o.spec }}</span>
              </div>
            </div>
          </AyuCard>

          <AyuCard variant="elevated" padding="lg">
            <h2 class="gbs-section-title">Display Topologies</h2>
            <div class="gbs-preset-list">
              <div v-for="o in store.catalog?.platformOptions.displays ?? []" :key="o.id" class="gbs-preset-item">
                <strong>{{ o.label }}</strong>
                <span class="gbs-muted-sm">{{ o.spec }}</span>
              </div>
            </div>
          </AyuCard>

          <AyuCard variant="elevated" padding="lg">
            <h2 class="gbs-section-title">OS &amp; Power Plans</h2>
            <div class="gbs-preset-list">
              <div v-for="o in store.catalog?.platformOptions.osConfigs ?? []" :key="o.id" class="gbs-preset-item">
                <strong>{{ o.label }}</strong>
                <span class="gbs-muted-sm">{{ o.spec }}</span>
              </div>
            </div>
          </AyuCard>

          <AyuCard variant="elevated" padding="lg">
            <h2 class="gbs-section-title">Chassis &amp; Cooling Options</h2>
            <div class="gbs-preset-list">
              <div v-for="o in store.catalog?.platformOptions.coolingOptions ?? []" :key="o.id" class="gbs-preset-item">
                <strong>{{ o.label }}</strong>
                <span class="gbs-muted-sm">{{ o.spec }}</span>
              </div>
            </div>
          </AyuCard>

          <AyuCard variant="elevated" padding="lg">
            <div class="gbs-stack">
              <h2 class="gbs-section-title">RAM Capacities &amp; Channels</h2>
              <div class="gbs-actions">
                <AyuBadge
                  v-for="cap in store.catalog?.platformOptions.ramCapacitiesGb ?? []"
                  :key="cap"
                  tone="primary"
                  variant="soft"
                  mono
                >
                  {{ cap }} GB
                </AyuBadge>
              </div>
              <div class="gbs-preset-list">
                <div v-for="ch in store.catalog?.platformOptions.ramChannelConfigs ?? []" :key="ch" class="gbs-preset-item">
                  <span>{{ ch }}</span>
                </div>
              </div>
            </div>
          </AyuCard>
        </div>
      </template>
    </AyuTabs>
  </section>
</template>

<style scoped>
.gbs-filter-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.gbs-filter-search {
  flex: 1 1 240px;
  min-width: 220px;
}

.gbs-filter-select {
  flex: 0 1 190px;
  min-width: 150px;
}

.gbs-preset-list {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.gbs-preset-item {
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-panel);
  background-color: var(--bg-panel);
  border: var(--border-width-thin) solid var(--border-default);
  font-size: var(--text-body-sm);
}

.gbs-muted-sm {
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}
</style>
