<template>
  <article class="video-tile" :class="state" :aria-label="`Video ${stream.name}`">
    <video
      ref="screen"
      autoplay
      muted
      playsinline
      :aria-label="`Live picture of ${stream.name}`"
      @dblclick="emit('maximize')"
    ></video>

    <header class="tile-bar">
      <div class="tile-names">
        <strong>{{ stream.name }}</strong>
        <span>{{ videoSource(stream) }}</span>
      </div>
      <button type="button" class="tile-button" @click="emit('maximize')">
        {{ maximized ? "Back to all" : "Maximize" }}
      </button>
    </header>

    <div v-if="state !== 'live'" class="tile-notice" role="status">
      <strong>{{ notice }}</strong>
      <span v-if="message">{{ message }}</span>
      <button v-if="state === 'unplayable'" type="button" class="tile-button" @click="retry">Try again</button>
    </div>

    <footer class="tile-bar">
      <span class="tile-state"><i aria-hidden="true"></i>{{ state === "live" ? "Live" : "No picture" }}</span>
      <span v-if="stream.startedAt">Since {{ since }}</span>
      <span v-if="quality" class="tile-quality">
        {{ quality.width }}×{{ quality.height }} · {{ quality.fps }} fps · {{ bitrate(quality.kbps) }}
      </span>
    </footer>
  </article>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import type { VideoStream } from "../../api/video";
import { useVideoPlayback } from "../../composables/useVideoPlayback";
import { bitrate, videoSource } from "./video-labels";

const props = defineProps<{ stream: VideoStream; maximized: boolean }>();
const emit = defineEmits<{ (event: "maximize"): void }>();

// The wall keys each tile by its stream, so the ID never changes here.
const { media, state, message, quality, retry } = useVideoPlayback(props.stream.streamId);
const screen = ref<HTMLVideoElement | null>(null);
watch([screen, media], ([element, stream]) => { if (element) { element.srcObject = stream; } });

const notice = computed(() => ({
  connecting: "Connecting…",
  frozen: "Picture is frozen",
  unplayable: "Can't play this video",
  live: ""
})[state.value]);
const since = computed(() => new Date((props.stream.startedAt ?? 0) * 1000)
  .toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }));
</script>

<style scoped src="./VideoTile.css"></style>
