<template>
  <li class="control-row" :aria-label="stream.name">
    <span class="row-device" aria-hidden="true" v-html="deviceIcon(stream)"></span>
    <div class="row-names">
      <strong>{{ stream.name }}</strong>
      <span>{{ [deviceLabel(stream), videoOperator(stream), stream.fromPhone && "From REM"].filter(Boolean).join(" · ") }}</span>
    </div>
    <div class="row-state">
      <CosmicBadge :tone="look.tone">{{ look.word }}</CosmicBadge>
      <CosmicBadge v-if="stream.media?.recording" tone="warning">Recording</CosmicBadge>
      <span>{{ facts }}</span>
    </div>
    <div class="row-actions">
      <BaseButton
        variant="secondary" size="sm" :icon-left="stream.stopped ? 'play' : 'stop'" :loading="busy"
        @click="emit('toggle')"
      >
        {{ stream.stopped ? "Start" : "Stop" }}<span class="sr-only">{{ ` ${stream.name}` }}</span>
      </BaseButton>
      <BaseButton
        variant="danger" size="sm" icon-left="trash" icon-only :disabled="busy"
        :aria-label="`Remove ${stream.name}`" title="Remove" @click="emit('remove')"
      />
    </div>
  </li>
</template>

<script setup lang="ts">
import { computed } from "vue";
import BaseButton from "../BaseButton.vue";
import CosmicBadge from "../cosmic/CosmicBadge.vue";
import type { VideoStream } from "../../api/video";
import type { CosmicTone } from "../../types/cosmic-ui";
import { deviceIcon, deviceLabel, videoFacts, videoOperator } from "./video-labels";

const props = defineProps<{ stream: VideoStream; busy: boolean }>();
const emit = defineEmits<{ (event: "toggle"): void; (event: "remove"): void }>();

const look = computed((): { tone: CosmicTone; word: string } => {
  if (props.stream.stopped) { return { tone: "warning", word: "Stopped" }; }
  return props.stream.live ? { tone: "success", word: "Live" } : { tone: "neutral", word: "Not sending" };
});
const facts = computed(() => {
  if (props.stream.stopped) { return "The device is refused"; }
  if (!props.stream.live) { return "Waits for the device"; }
  const since = props.stream.startedAt
    ? `since ${new Date(props.stream.startedAt * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}` : "";
  return [since, videoFacts(props.stream)].filter(Boolean).join(" · ");
});
</script>

<style scoped src="./VideoControl.css"></style>
