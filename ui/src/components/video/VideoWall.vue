<template>
  <section ref="wall" class="video-wall" aria-label="Video wall">
    <p v-if="error" class="wall-warning" role="status">
      The hub does not answer, so this list may be old: {{ error }}
    </p>
    <p v-else-if="overview?.serverError" class="wall-warning" role="status">
      The video server has a problem: {{ overview.serverError }}
    </p>

    <LoadingSkeleton v-if="!overview && !error" />
    <p v-else-if="overview && !overview.enabled" class="wall-empty">This hub has no video server.</p>
    <p v-else-if="overview && !overview.playback" class="wall-empty">
      Watching is off. Set RCH_VIDEO_WEBRTC_URL on the hub.
    </p>
    <template v-else-if="overview">
      <div class="wall-controls">
        <span role="status">{{ live.length }} live</span>
        <label>
          Videos per page
          <select v-model.number="pageSize">
            <option v-for="size in PAGE_SIZES" :key="size" :value="size">{{ size }}</option>
          </select>
        </label>
        <BaseButton v-if="canFillScreen" variant="secondary" size="sm" @click="toggleFullscreen">Full screen</BaseButton>
      </div>

      <div v-if="!resting && shown.length" class="wall-grid" :style="{ '--columns': columns }">
        <VideoTile
          v-for="stream in shown"
          :key="stream.streamId"
          :stream="stream"
          :enlarged="stream.streamId === enlargedId"
          @enlarge="enlargedId = enlargedId === stream.streamId ? '' : stream.streamId"
        />
      </div>
      <p v-else class="wall-empty">No video is live.</p>
      <BasePagination v-model:page="page" class="wall-pages" :page-size="pageSize" :total="live.length" />

      <div v-if="waiting.length" class="wall-waiting">
        <h3>Not sending now</h3>
        <ul>
          <li v-for="stream in waiting" :key="stream.streamId">
            <strong>{{ stream.name }}</strong> {{ videoSource(stream) }}
          </li>
        </ul>
      </div>
    </template>
  </section>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import BaseButton from "../BaseButton.vue";
import BasePagination from "../BasePagination.vue";
import LoadingSkeleton from "../LoadingSkeleton.vue";
import { useVideoWall } from "../../composables/useVideoWall";
import VideoTile from "./VideoTile.vue";
import { videoSource } from "./video-labels";

// Only the videos of the current page are fetched and decoded.
const PAGE_SIZES = [4, 9, 16];

const { overview, live, waiting, error, resting } = useVideoWall();
const wall = ref<HTMLElement | null>(null);
const pageSize = ref(9);
const page = ref(1);
const enlargedId = ref("");

const shown = computed(() => live.value.slice((page.value - 1) * pageSize.value, page.value * pageSize.value));
const columns = computed(() => Math.ceil(Math.sqrt(shown.value.length)));
watch([live, pageSize], () => {
  page.value = Math.min(page.value, Math.max(1, Math.ceil(live.value.length / pageSize.value)));
});

const canFillScreen = document.fullscreenEnabled === true;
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
