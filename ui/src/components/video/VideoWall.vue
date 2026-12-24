<template>
  <section ref="wall" class="video-wall" aria-label="Video wall" @fullscreenchange="onFullScreen">
    <header class="wall-header">
      <div class="wall-heading"><slot /></div>
      <template v-if="overview?.enabled && overview.playback">
        <CosmicBadge role="status" :tone="live.length ? 'success' : 'neutral'">{{ live.length }} live</CosmicBadge>
        <CosmicBadge v-if="ended" role="status" tone="warning">{{ ended }} ended</CosmicBadge>
        <BaseButton v-if="canFillScreen" variant="secondary" size="sm" icon-left="fullscreen" @click="toggleFullscreen">
          {{ fillsScreen ? "Leave full screen" : "Full screen" }}
        </BaseButton>
      </template>
    </header>

    <p v-if="error" class="wall-warning" role="status">
      The hub does not answer, so this list may be old: {{ error }}
    </p>
    <p v-else-if="overview?.serverError" class="wall-warning" role="status">
      The video server has a problem: {{ overview.serverError }}
    </p>

    <LoadingSkeleton v-if="!overview && !error" />
    <WallNotice v-else-if="overview && !overview.enabled" title="No video server">
      Connect a MediaMTX server under Video control.
    </WallNotice>
    <WallNotice v-else-if="overview && !overview.playback" title="Watching is off">
      Enter the server's WebRTC address under Video control.
    </WallNotice>
    <template v-else-if="overview">
      <div v-if="!resting && shown.length" ref="stage">
        <div class="wall-grid" :style="tileSize">
          <VideoTile
            v-for="stream in shown"
            v-show="!maximized || stream.streamId === maximized.streamId"
            :key="stream.streamId"
            :stream="stream"
            :maximized="stream.streamId === maximized?.streamId"
            @maximize="maximized = maximized ? null : stream"
          />
        </div>
      </div>
      <WallNotice v-else title="No video is live">A video shows here as soon as a device starts to send.</WallNotice>
      <footer v-if="!maximized" ref="below" class="wall-footer">
        <BasePagination v-model:page="page" class="wall-pages" :page-size="PAGE_SIZE" :total="live.length" />
        <div v-if="waiting.length" class="wall-waiting">
          <h3>Not sending now</h3>
          <ul>
            <li v-for="stream in waiting" :key="stream.streamId" class="cui-chip">
              {{ stream.name }}<template v-if="stream.operatorName"> · {{ stream.operatorName }}</template
              ><template v-if="stream.stopped"> · stopped</template>
            </li>
          </ul>
        </div>
      </footer>
    </template>
  </section>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import BaseButton from "../BaseButton.vue";
import BasePagination from "../BasePagination.vue";
import LoadingSkeleton from "../LoadingSkeleton.vue";
import CosmicBadge from "../cosmic/CosmicBadge.vue";
import type { VideoStream } from "../../api/video";
import { useTileSize } from "../../composables/useTileSize";
import { useVideoWall } from "../../composables/useVideoWall";
import VideoTile from "./VideoTile.vue";
import WallNotice from "./WallNotice.vue";

// Only the videos of the current page are fetched and decoded.
const PAGE_SIZE = 9;

const { overview, live, waiting, error, resting } = useVideoWall();
const wall = ref<HTMLElement | null>(null);
const stage = ref<HTMLElement | null>(null);
const below = ref<HTMLElement | null>(null);
const page = ref(1);
/** The others stay connected behind it, so that the way back takes no time. */
const maximized = ref<VideoStream | null>(null);
/** The name of the video that ended while it was maximized. */
const ended = ref("");

const shown = computed(() => live.value.slice((page.value - 1) * PAGE_SIZE, page.value * PAGE_SIZE));
const tileSize = useTileSize({ wall, stage, below }, computed(() => maximized.value ? 1 : shown.value.length));
watch(live, (streams) => {
  const id = maximized.value?.streamId;
  const index = streams.findIndex((stream) => stream.streamId === id);
  if (index >= 0) {
    page.value = Math.floor(index / PAGE_SIZE) + 1;
    return;
  }
  if (maximized.value) {
    ended.value = maximized.value.name;
    maximized.value = null;
  }
  page.value = Math.min(page.value, Math.max(1, Math.ceil(streams.length / PAGE_SIZE)));
});

// In full screen the browser keeps the first Escape for itself.
const onKey = (event: KeyboardEvent) => {
  if (event.key === "Escape" && !document.fullscreenElement) { maximized.value = null; }
};
watch(maximized, (stream) => {
  document.removeEventListener("keydown", onKey);
  if (stream) {
    ended.value = "";
    document.addEventListener("keydown", onKey);
    wall.value?.scrollIntoView?.({ block: "nearest" });
  }
}, { flush: "post" });
onBeforeUnmount(() => document.removeEventListener("keydown", onKey));

const canFillScreen = document.fullscreenEnabled === true;
const fillsScreen = ref(false);
const onFullScreen = () => { fillsScreen.value = document.fullscreenElement === wall.value; };
const toggleFullscreen = async () => {
  try {
    if (document.fullscreenElement) { await document.exitFullscreen(); }
    else { await wall.value?.requestFullscreen(); }
  } catch (failure) {
    console.warn("Unable to change to full screen", failure);
  }
};
</script>

<style scoped src="./VideoWall.css"></style>
