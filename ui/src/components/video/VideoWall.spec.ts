import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createApp, defineComponent, h, onBeforeUnmount, type App } from "vue";
import { createPinia, setActivePinia } from "pinia";
import { videoOverview, type VideoStream } from "../../api/video";
import VideoWall from "./VideoWall.vue";

const tiles = vi.hoisted(() => ({ opened: [] as string[], closed: [] as string[] }));
vi.mock("../../api/video", () => ({ videoOverview: vi.fn() }));
vi.mock("./VideoTile.vue", () => ({ default: defineComponent({
  props: { stream: { type: Object, required: true }, maximized: Boolean },
  emits: ["maximize"],
  setup(props, { emit }) {
    const { name } = props.stream as VideoStream;
    tiles.opened.push(name);
    onBeforeUnmount(() => { tiles.closed.push(name); });
    return () => h("article", { onClick: () => emit("maximize") }, name);
  }
}) }));

const stream = (id: number, live = true): VideoStream => ({
  streamId: `id-${id}`, name: `Video ${id}`, teamColor: "YELLOW", device: "binox", operatorName: "Ana", live, startedAt: 1,
  stopped: false, fromPhone: false, media: null
});
const answer = (streams: VideoStream[], rest = {}) =>
  ({ enabled: true, playback: true, serverError: "", serverVersion: "v1.23.0", maxStreams: 32, streams, ...rest });

let app: App | undefined;
let host: HTMLDivElement;
const pass = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const mount = async () => {
  app = createApp(VideoWall).use(createPinia());
  app.mount(host);
  await pass(0);
};
const shown = () => [...host.querySelectorAll("article")]
  .filter((tile) => tile.style.display !== "none").map((tile) => tile.textContent);
const click = async (index: number) => { host.querySelectorAll("article")[index].click(); await pass(0); };
const setHidden = (hidden: boolean) => {
  vi.spyOn(document, "hidden", "get").mockReturnValue(hidden);
  document.dispatchEvent(new Event("visibilitychange"));
};

beforeEach(() => {
  vi.useFakeTimers();
  vi.mocked(videoOverview).mockReset();
  localStorage.clear();
  setActivePinia(createPinia());
  tiles.opened = []; tiles.closed = [];
  host = document.createElement("div");
  document.body.appendChild(host);
});
afterEach(() => { app?.unmount(); app = undefined; host.remove(); vi.restoreAllMocks(); vi.useRealTimers(); });

it("follows streams that start and end without touching the others", async () => {
  vi.mocked(videoOverview).mockResolvedValue(answer([stream(1), stream(2), stream(3, false)]));
  await mount();
  expect(shown()).toEqual(["Video 1", "Video 2"]);
  expect(host.textContent).toContain("2 live");
  expect(host.querySelector(".wall-waiting")?.textContent).toContain("Video 3 · Ana");

  vi.mocked(videoOverview).mockResolvedValue(answer([stream(1, false), stream(2), stream(3)]));
  await pass(3000);
  expect(shown()).toEqual(["Video 2", "Video 3"]);
  expect(tiles).toEqual({ opened: ["Video 1", "Video 2", "Video 3"], closed: ["Video 1"] });
});

it("plays only the videos of one page", async () => {
  vi.mocked(videoOverview).mockResolvedValue(answer(Array.from({ length: 11 }, (_, i) => stream(i))));
  await mount();
  expect(shown()).toHaveLength(9);
  [...host.querySelectorAll("button")].find((button) => button.textContent?.includes("Next"))?.click();
  await pass(0);
  expect(shown()).toEqual(["Video 9", "Video 10"]);

  // The page goes away together with its last video.
  vi.mocked(videoOverview).mockResolvedValue(answer([stream(1)]));
  await pass(3000);
  expect(shown()).toEqual(["Video 1"]);
});

it("maximizes one video and keeps the others connected behind it", async () => {
  vi.mocked(videoOverview).mockResolvedValue(answer([stream(1), stream(2), stream(3)]));
  await mount();
  await click(1);
  expect(shown()).toEqual(["Video 2"]);
  await pass(6000);
  await click(1);
  expect(shown()).toEqual(["Video 1", "Video 2", "Video 3"]);
  await click(0);
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
  await pass(0);
  expect(shown()).toHaveLength(3);
  expect(tiles).toEqual({ opened: ["Video 1", "Video 2", "Video 3"], closed: [] });
});

it("returns to all videos when the maximized one ends", async () => {
  vi.mocked(videoOverview).mockResolvedValue(answer([stream(1), stream(2)]));
  await mount();
  await click(0);
  vi.mocked(videoOverview).mockResolvedValue(answer([stream(1, false), stream(2)]));
  await pass(3000);
  expect(shown()).toEqual(["Video 2"]);
  expect(host.textContent).toContain("Video 1 ended");
  expect(tiles.closed).toEqual(["Video 1"]);
});

it("follows the maximized video to another page", async () => {
  vi.mocked(videoOverview).mockResolvedValue(answer(Array.from({ length: 10 }, (_, i) => stream(i))));
  await mount();
  [...host.querySelectorAll("button")].find((button) => button.textContent?.includes("Next"))?.click();
  await pass(0);
  await click(0);
  vi.mocked(videoOverview).mockResolvedValue(answer(Array.from({ length: 9 }, (_, i) => stream(i + 1))));
  await pass(3000);
  expect(shown()).toEqual(["Video 9"]);
  expect(tiles.opened.filter((name) => name === "Video 9")).toHaveLength(1);
});

it("keeps the videos when the hub stops answering", async () => {
  vi.mocked(videoOverview).mockResolvedValue(answer([stream(1)]));
  await mount();
  vi.mocked(videoOverview).mockRejectedValue(new Error("Failed to fetch"));
  await pass(3000);
  expect(shown()).toEqual(["Video 1"]);
  expect(host.textContent).toContain("Failed to fetch");
});

it("rests 30 seconds after the page is hidden and returns with it", async () => {
  vi.mocked(videoOverview).mockResolvedValue(answer([stream(1)]));
  await mount();
  setHidden(true);
  await pass(29000);
  expect(shown()).toEqual(["Video 1"]);
  await pass(1000);
  expect(shown()).toEqual([]);
  const calls = vi.mocked(videoOverview).mock.calls.length;
  await pass(60000);
  expect(videoOverview).toHaveBeenCalledTimes(calls);
  setHidden(false);
  await pass(0);
  expect(shown()).toEqual(["Video 1"]);
});

it("says why nothing can be watched, and stops asking a hub without video", async () => {
  vi.mocked(videoOverview).mockResolvedValue(answer([], { enabled: false, playback: false }));
  await mount();
  expect(host.textContent).toContain("No video server");
  await pass(60000);
  expect(videoOverview).toHaveBeenCalledTimes(1);
  app?.unmount();
  vi.mocked(videoOverview).mockResolvedValue(answer([], { playback: false, serverError: "refused" }));
  await mount();
  expect(host.textContent).toContain("Watching is off");
  expect(host.textContent).toContain("refused");
});
