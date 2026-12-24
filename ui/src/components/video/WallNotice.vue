<template>
  <div class="wall-empty">
    <span aria-hidden="true" v-html="videoOffSvg"></span>
    <strong>{{ title }}</strong>
    <span><slot /></span>
  </div>
</template>

<script setup lang="ts">
import videoOffSvg from "@mdi/svg/svg/video-off-outline.svg?raw";

defineProps<{ title: string }>();
</script>

<style scoped>
.wall-empty {
  display: grid;
  justify-items: center;
  gap: var(--cui-space-3);
  padding: var(--cui-space-10) var(--cui-space-5);
  border: var(--cui-stroke) dashed var(--cui-color-border);
  text-align: center;
}

.wall-empty :deep(svg) {
  width: 3rem;
  height: 3rem;
  color: var(--cui-color-tone-neutral);
  fill: currentColor;
}

.wall-empty strong {
  font-size: var(--cui-text-lg);
  font-weight: 600;
  letter-spacing: var(--cui-track-wide);
  text-transform: uppercase;
}

.wall-empty span {
  color: var(--cui-color-text-muted);
  font-size: var(--cui-text-md);
}
</style>
