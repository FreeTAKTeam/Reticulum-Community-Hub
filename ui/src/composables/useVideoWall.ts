import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { videoOverview, type VideoOverview } from "../api/video";
import { useConnectionStore } from "../stores/connection";

const POLL_MS = 3000;
const HIDDEN_MS = 30000;

/** Follows which streams are live, and rests while nobody sees the page. */
export const useVideoWall = () => {
  const connection = useConnectionStore();
  const overview = ref<VideoOverview | null>(null);
  const error = ref("");
  const resting = ref(false);
  let request: AbortController | undefined;
  let pollTimer: number | undefined;
  let hiddenTimer: number | undefined;

  const stop = () => {
    window.clearTimeout(pollTimer);
    request?.abort();
  };

  const poll = async () => {
    stop();
    const own = new AbortController();
    request = own;
    try {
      const next = await videoOverview(own.signal);
      if (own.signal.aborted) { return; }
      overview.value = next;
      error.value = "";
      // Whoever turns video on asks again.
      if (!next.enabled) { return; }
    } catch (failure) {
      if (own.signal.aborted) { return; }
      // The videos don't come through the hub, so they go on without it.
      error.value = failure instanceof Error && failure.message ? failure.message : "The hub does not answer.";
    }
    pollTimer = window.setTimeout(poll, POLL_MS);
  };

  const onVisibility = () => {
    window.clearTimeout(hiddenTimer);
    if (document.hidden) {
      hiddenTimer = window.setTimeout(() => { resting.value = true; stop(); }, HIDDEN_MS);
    } else if (resting.value) {
      resting.value = false;
      void poll();
    }
  };

  watch(() => connection.requestIdentity, () => {
    overview.value = null;
    error.value = "";
    if (!resting.value) { void poll(); }
  });
  onMounted(() => {
    document.addEventListener("visibilitychange", onVisibility);
    void poll();
  });
  onBeforeUnmount(() => {
    document.removeEventListener("visibilitychange", onVisibility);
    window.clearTimeout(hiddenTimer);
    stop();
  });

  const live = computed(() => overview.value?.streams.filter((stream) => stream.live) ?? []);
  const waiting = computed(() => overview.value?.streams.filter((stream) => !stream.live) ?? []);
  return { overview, live, waiting, error, resting, refresh: poll };
};
