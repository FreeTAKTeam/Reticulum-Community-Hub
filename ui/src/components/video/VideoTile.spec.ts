import { afterEach, expect, it, vi } from "vitest";
import { createApp, nextTick, ref, shallowRef, type App } from "vue";
import type { VideoStream } from "../../api/video";
import type { PlaybackState, VideoQuality } from "../../composables/useVideoPlayback";
import VideoTile from "./VideoTile.vue";

const state = ref<PlaybackState>("connecting");
const message = ref("");
const quality = ref<VideoQuality | null>(null);
const retry = vi.fn();
vi.mock("../../composables/useVideoPlayback", () => ({
  useVideoPlayback: () => ({ media: shallowRef(null), state, message, quality, retry })
}));

const stream: VideoStream = {
  streamId: "1", name: "Binox north", teamColor: "DARK_BLUE", device: "binox", operatorName: "Lena", live: true, startedAt: 1,
  stopped: false, fromPhone: false, media: null
};
let app: App | undefined;
const mount = (maximized = false) => {
  app = createApp(VideoTile, { stream, maximized });
  const host = document.createElement("div");
  app.mount(host);
  return host;
};
const become = async (next: PlaybackState, reason = "") => {
  state.value = next; message.value = reason;
  await nextTick();
};
afterEach(() => { app?.unmount(); app = undefined; });

it("says in words what the picture does", async () => {
  await become("connecting");
  const host = mount();
  const badge = () => host.querySelector(".cui-badge")?.textContent?.trim();
  const notice = () => host.querySelector(".tile-notice")?.textContent?.trim();
  expect([badge(), notice()]).toEqual(["Connecting", "Connecting"]);
  quality.value = { width: 960, height: 540, fps: 30, kbps: 800 };
  await become("live");
  expect([badge(), notice()]).toEqual(["Live", undefined]);
  expect(host.textContent).toContain("960×540 · 30 fps · 800 kbit/s");
  await become("frozen");
  expect([badge(), notice()]).toEqual(["Frozen", "Picture is frozen"]);
  await become("connecting", "Connection lost");
  expect([badge(), notice()]).toEqual(["No picture", "Connecting againConnection lost"]);
  await become("unplayable", "No codec");
  expect(badge()).toBe("Can't play");
  host.querySelector<HTMLButtonElement>(".tile-notice button")?.click();
  expect(retry).toHaveBeenCalledOnce();
});

it("names the device, the operator and the way back", async () => {
  await become("live");
  expect(mount().querySelector(".tile-names")?.textContent).toBe("Binox northBinoculars · Lena · Dark blue team");
  app?.unmount();
  expect(mount(true).querySelector(".tile-bar button")?.textContent).toContain("Back to all");
});
