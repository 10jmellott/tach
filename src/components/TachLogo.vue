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
  <img
    class="tach-logo"
    src="/favicon.png"
    :width="size"
    :height="size"
    alt=""
    aria-hidden="true"
  />
</template>

<style scoped>
.tach-logo {
  display: block;
  flex-shrink: 0;
  border-radius: var(--radius-2);
  object-fit: contain;
}
</style>
