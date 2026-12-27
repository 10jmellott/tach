<script setup lang="ts">
import { provide } from 'vue'
import { ayuIconRenderer } from '@10jmellott/ayu-radix'
import AppShell from '@/components/AppShell.vue'
import TachIcon from '@/components/TachIcon.vue'
import { useBenchStore } from '@/composables/useBenchStore'
import DashboardView from '@/views/DashboardView.vue'
import HardwareCatalogView from '@/views/HardwareCatalogView.vue'
import SuiteBuilderView from '@/views/SuiteBuilderView.vue'
import RunMonitorView from '@/views/RunMonitorView.vue'
import CompareStudioView from '@/views/CompareStudioView.vue'
import HistoryView from '@/views/HistoryView.vue'
import SettingsView from '@/views/SettingsView.vue'

provide(ayuIconRenderer, TachIcon)

const store = useBenchStore()
</script>

<template>
  <AppShell>
    <DashboardView v-if="store.activeView === 'dashboard'" />
    <HardwareCatalogView v-else-if="store.activeView === 'catalog'" />
    <SuiteBuilderView v-else-if="store.activeView === 'suite'" />
    <RunMonitorView v-else-if="store.activeView === 'monitor'" />
    <CompareStudioView v-else-if="store.activeView === 'compare'" />
    <HistoryView v-else-if="store.activeView === 'history'" />
    <SettingsView v-else-if="store.activeView === 'settings'" />
  </AppShell>
</template>
