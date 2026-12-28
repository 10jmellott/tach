import { computed, ref, watch } from 'vue'

const KEY = 'tach.electricityRatePerKwh'

/** Electricity price in $/kWh, shared app-wide and persisted locally. */
const rateStr = ref(localStorage.getItem(KEY) ?? '0.15')
watch(rateStr, (v) => localStorage.setItem(KEY, v))
const rate = computed(() => Math.max(0, Number(rateStr.value) || 0))

export function useElectricityRate() {
  return { rateStr, rate }
}
