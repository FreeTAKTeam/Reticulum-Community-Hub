<template>
  <article class="video-tile" :class="look.name" :aria-label="`Video ${stream.name}`">
    <div class="tile-body">
      <div class="tile-screen">
        <video
          ref="screen"
          autoplay
          muted
          playsinline
          :aria-label="`Live picture of ${stream.name}`"
          @dblclick="emit('maximize')"
        ></video>
        <div v-if="look.notice" class="tile-notice" role="status">
          <div class="tile-plate">
            <strong>{{ look.notice }}</strong>
            <span v-if="message">{{ message }}</span>
            <BaseButton v-if="state === 'unplayable'" variant="secondary" size="sm" @click="retry">Try again</BaseButton>
          </div>
        </div>
      </div>

      <div class="tile-bar">
        <span class="tile-device" aria-hidden="true" v-html="deviceIcon(stream)"></span>
        <div class="tile-names">
          <strong>{{ stream.name }}</strong>
          <span><span v-if="deviceLabel(stream)" class="tile-kind">{{ deviceLabel(stream) }}{{ videoOperator(stream) && " · " }}</span>{{ videoOperator(stream) }}</span>
        </div>
        <span v-if="facts" class="tile-facts">{{ facts }}</span>
        <CosmicBadge :tone="look.tone">{{ look.word }}</CosmicBadge>
        <BaseButton v-if="maximized" variant="secondary" size="sm" icon-left="minimize" @click="emit('maximize')">Back to all</BaseButton>
        <BaseButton
          v-else variant="ghost" size="sm" icon-left="maximize" icon-only
          aria-label="Maximize" title="Maximize" @click="emit('maximize')"
        />
      </div>
    </div>
  </article>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import BaseButton from "../BaseButton.vue";
import CosmicBadge from "../cosmic/CosmicBadge.vue";
import type { VideoStream } from "../../api/video";
import type { CosmicTone } from "../../types/cosmic-ui";
import { useVideoPlayback } from "../../composables/useVideoPlayback";
import { bitrate, deviceIcon, deviceLabel, videoOperator } from "./video-labels";

interface Look { name: string; tone: CosmicTone; word: string; notice: string }

const LOOKS = {
  live: { name: "live", tone: "success", word: "Live", notice: "" },
  connecting: { name: "connecting", tone: "info", word: "Connecting", notice: "Connecting" },
  frozen: { name: "frozen", tone: "warning", word: "Frozen", notice: "Picture is frozen" },
  unplayable: { name: "unplayable", tone: "danger", word: "Can't play", notice: "Can't play this video" }
} satisfies Record<string, Look>;
const LOST: Look = { name: "lost", tone: "warning", word: "No picture", notice: "Connecting again" };

const props = defineProps<{ stream: VideoStream; maximized: boolean }>();
const emit = defineEmits<{ (event: "maximize"): void }>();

// The wall keys each tile by its stream, so the ID never changes here.
const { media, state, message, quality, retry } = useVideoPlayback(props.stream.streamId);
const screen = ref<HTMLVideoElement | null>(null);
watch([screen, media], ([element, stream]) => { if (element) { element.srcObject = stream; } });

// Only a connection that was lost has a reason to tell.
const look = computed<Look>(() => state.value === "connecting" && message.value ? LOST : LOOKS[state.value]);
const facts = computed(() => {
  const { startedAt } = props.stream;
  const since = startedAt && new Date(startedAt * 1000)
    .toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const picture = quality.value;
  return [
    since && `Since ${since}`,
    picture && `${picture.width}×${picture.height} · ${picture.fps} fps · ${bitrate(picture.kbps)}`
  ].filter(Boolean).join(" · ");
});
</script>

<style scoped src="./VideoTile.css"></style>
