<script setup lang="ts">
import { ref } from 'vue'
import { AyuButton, AyuCallout, AyuDialog, useToast } from '@10jmellott/ayu-radix'
import { useBenchStore } from '@/composables/useBenchStore'
import { bridge } from '@/services/tauriBridge'

const store = useBenchStore()
const toast = useToast()
const busy = ref(false)

async function relaunchElevated(saveFirst = false) {
  if (busy.value) return
  busy.value = true
  try {
    if (saveFirst && store.settingsDirty) {
      const saved = await store.savePendingSettings()
      if (!saved) {
        busy.value = false
        return
      }
    }
    const result = await bridge.requestAdminRelaunch()
    if (result.exiting) {
      toast.push({
        title: 'Relaunching as Administrator',
        description: result.message,
        variant: 'info',
      })
    } else {
      busy.value = false
      store.uacModalOpen = false
      toast.push({
        title: 'Elevated instance started',
        description: result.message,
        variant: 'info',
      })
    }
  } catch (err) {
    busy.value = false
    toast.push({
      title: 'Elevation unavailable',
      description: err instanceof Error ? err.message : String(err),
      variant: 'warning',
    })
  }
}
</script>

<template>
  <AyuDialog
    v-model="store.uacModalOpen"
    variant="alert"
    title="Administrator Privileges Recommended"
    description="Kernel GPU sensors and PresentMon ETW trace capture require elevation on Windows 11."
  >
    <div class="gbs-stack">
      <AyuCallout tone="warning" title="Unprivileged Mode Limitations">
        Without Windows UAC elevation, <strong>LibreHardwareMonitorLib</strong> (Core/Hotspot/VRM sensors)
        and <strong>Intel PresentMon</strong> ETW swap-chain capture cannot attach to kernel providers.
        LLM streaming and ComfyUI REST/WebSocket modules continue working normally.
      </AyuCallout>

      <AyuCallout v-if="store.settingsDirty" tone="warning" title="Unsaved Settings Changes">
        You have unsaved edits in Settings. Save them before relaunching so they are not lost if Tach exits.
      </AyuCallout>

      <p class="gbs-uac-copy">
        {{ store.elevationStatus?.message }}
      </p>

      <div class="gbs-actions" style="justify-content: flex-end">
        <AyuButton variant="secondary" :disabled="busy" @click="store.uacModalOpen = false">
          Continue Unprivileged
        </AyuButton>
        <template v-if="store.settingsDirty">
          <AyuButton variant="secondary" :disabled="busy" @click="relaunchElevated(false)">
            Relaunch Without Saving
          </AyuButton>
          <AyuButton variant="primary" :loading="busy" @click="relaunchElevated(true)">
            Save &amp; Relaunch
          </AyuButton>
        </template>
        <AyuButton v-else variant="primary" :loading="busy" @click="relaunchElevated(false)">
          Relaunch as Administrator
        </AyuButton>
      </div>
    </div>
  </AyuDialog>
</template>

<style scoped>
.gbs-uac-copy {
  margin: 0;
  color: var(--text-primary);
  font-size: var(--text-body-md);
}
</style>
