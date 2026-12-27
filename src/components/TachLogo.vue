<script setup lang="ts">
withDefaults(
  defineProps<{
    size?: number
  }>(),
  {
    size: 18,
  }
)
</script>

<template>
  <svg
    class="tach-logo"
    :width="size"
    :height="size"
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
  >
    <path
      d="M5.2 17.8A9 9 0 1 1 18.8 17.8"
      stroke="currentColor"
      stroke-width="1.8"
      stroke-linecap="round"
    />
    <line x1="6.4" y1="12" x2="8.1" y2="12" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
    <line x1="12" y1="6.4" x2="12" y2="8.1" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
    <line x1="17.6" y1="12" x2="15.9" y2="12" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
    <line
      x1="12"
      y1="13"
      x2="16.4"
      y2="8.6"
      stroke="var(--accent-primary)"
      stroke-width="2"
      stroke-linecap="round"
    />
    <circle cx="12" cy="13" r="1.7" fill="currentColor" />
  </svg>
</template>

<style scoped>
.tach-logo {
  display: block;
  flex-shrink: 0;
  color: var(--text-strong);
}
</style>
