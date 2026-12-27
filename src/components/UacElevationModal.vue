<script setup lang="ts">
import { ref } from 'vue'
import { AyuButton, AyuCallout, AyuDialog, useToast } from '@10jmellott/ayu-radix'
import { useBenchStore } from '@/composables/useBenchStore'
import { bridge } from '@/services/tauriBridge'

const store = useBenchStore()
const toast = useToast()
const busy = ref(false)

async function relaunchElevated() {
  if (busy.value) return
  busy.value = true
  try {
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

      <p class="gbs-uac-copy">
        {{ store.elevationStatus?.message }}
      </p>

      <div class="gbs-actions" style="justify-content: flex-end">
        <AyuButton variant="secondary" @click="store.uacModalOpen = false">
          Continue Unprivileged
        </AyuButton>
        <AyuButton variant="primary" :loading="busy" @click="relaunchElevated">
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
