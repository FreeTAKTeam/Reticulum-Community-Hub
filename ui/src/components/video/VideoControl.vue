<template>
  <section class="video-control" aria-label="Video control">
    <LoadingSkeleton v-if="!overview && !error" />
    <p v-if="error" class="control-warning" role="status">
      The hub does not answer, so this may be old: {{ error }}
    </p>

    <template v-if="overview">
      <dl class="control-figures">
        <div>
          <dt>Live now</dt>
          <dd role="status">{{ live.length }}<small> of {{ overview.streams.length }}</small></dd>
        </div>
        <div>
          <dt>Watching</dt>
          <dd>{{ watching }}</dd>
        </div>
        <div>
          <dt>Coming in</dt>
          <dd>{{ incoming }}</dd>
        </div>
        <div>
          <dt>Video server</dt>
          <dd><CosmicBadge role="status" :tone="server.tone">{{ server.word }}</CosmicBadge></dd>
        </div>
      </dl>
      <p v-if="overview.serverError" class="control-warning" role="status">{{ overview.serverError }}</p>

      <div class="control-columns">
        <section v-if="overview.enabled" aria-label="Videos">
          <header class="control-header">
            <h3>Videos</h3>
            <BaseButton icon-left="plus" size="sm" :disabled="full" @click="adding = true">Add video</BaseButton>
          </header>
          <p class="control-help">
            Stop ends a video at once and refuses its device. Start lets the device in again;
            the picture comes back when the device sends.
          </p>
          <p v-if="full" class="control-help">The hub holds {{ overview.maxStreams }} videos. Remove one to add another.</p>
          <ul v-if="overview.streams.length" class="control-list">
            <VideoControlRow
              v-for="stream in overview.streams"
              :key="stream.streamId"
              :stream="stream"
              :busy="busy === stream.streamId"
              @toggle="toggle(stream)"
              @remove="removing = stream"
            />
          </ul>
          <WallNotice v-else title="No videos yet">Add one for each drone, binoculars or camera.</WallNotice>
        </section>

        <div class="control-side">
          <VideoServerForm :live-count="live.length" @saved="refresh" />
          <VideoSenders v-if="overview.enabled" />
        </div>
      </div>
    </template>

    <AddVideoModal v-if="adding" @added="refresh" @close="adding = false" />

    <BaseModal :open="removing !== null" :title="`Remove ${removing?.name}?`" size="sm" @close="removing = null">
      <p class="control-question">
        {{ removing?.live ? "The video ends now. " : "" }}The device's address and key stop working for good.
        {{ removing?.fromPhone
          ? "The phone can start a new video. To keep it out, use Stop, or revoke the person under Videos from REM."
          : "To use it again, add it as a new video." }}
      </p>
      <template #footer>
        <div class="control-actions">
          <BaseButton variant="danger" icon-left="trash" :loading="busy !== ''" @click="remove">Remove</BaseButton>
          <BaseButton variant="secondary" @click="removing = null">Keep</BaseButton>
        </div>
      </template>
    </BaseModal>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import BaseButton from "../BaseButton.vue";
import BaseModal from "../BaseModal.vue";
import LoadingSkeleton from "../LoadingSkeleton.vue";
import CosmicBadge from "../cosmic/CosmicBadge.vue";
import type { VideoStream } from "../../api/video";
import { removeVideo, startVideo, stopVideo } from "../../api/videoControl";
import { useVideoWall } from "../../composables/useVideoWall";
import { useToastStore } from "../../stores/toasts";
import type { CosmicTone } from "../../types/cosmic-ui";
import AddVideoModal from "./AddVideoModal.vue";
import VideoControlRow from "./VideoControlRow.vue";
import VideoSenders from "./VideoSenders.vue";
import VideoServerForm from "./VideoServerForm.vue";
import WallNotice from "./WallNotice.vue";
import { bitrate } from "./video-labels";

const toasts = useToastStore();
const { overview, live, error, refresh } = useVideoWall();
const adding = ref(false);
const removing = ref<VideoStream | null>(null);
/** The stream whose change is on its way. */
const busy = ref("");

const sum = (value: (stream: VideoStream) => number) => live.value.reduce((total, stream) => total + value(stream), 0);
const watching = computed(() => sum(({ media }) => media?.viewers ?? 0));
const incoming = computed(() => bitrate(Math.round(sum(({ media }) => media?.bitrate ?? 0) / 1000)));
const full = computed(() => Boolean(overview.value?.maxStreams) &&
  (overview.value?.streams.length ?? 0) >= (overview.value?.maxStreams ?? 0));
const server = computed((): { tone: CosmicTone; word: string } => {
  if (!overview.value?.enabled) { return { tone: "neutral", word: "Not set up" }; }
  if (overview.value.serverError) { return { tone: "danger", word: "Problem" }; }
  return { tone: "success", word: overview.value.serverVersion ? `MediaMTX ${overview.value.serverVersion}` : "Connected" };
});

const change = async (stream: VideoStream, action: (streamId: string) => Promise<void>, done: string) => {
  busy.value = stream.streamId;
  try {
    await action(stream.streamId);
    toasts.push(done, "success");
  } catch (failure) {
    toasts.push(failure instanceof Error ? failure.message : "The hub refused.", "danger");
  }
  await refresh();
  busy.value = "";
};
const toggle = (stream: VideoStream) => stream.stopped
  ? change(stream, startVideo, `${stream.name} may send again`)
  : change(stream, stopVideo, `${stream.name} is stopped`);
const remove = async () => {
  if (!removing.value) { return; }
  await change(removing.value, removeVideo, `${removing.value.name} is removed`);
  removing.value = null;
};
</script>

<style scoped src="./VideoControl.css"></style>
