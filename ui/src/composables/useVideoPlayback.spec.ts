import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createApp, defineComponent, h, type App } from "vue";
import { createPinia, setActivePinia } from "pinia";
import { startPlayback, stopPlayback } from "../api/video";
import { useVideoPlayback } from "./useVideoPlayback";

vi.mock("../api/video", () => ({ startPlayback: vi.fn(), stopPlayback: vi.fn() }));

/** Only what the player touches. It decodes `frames` more frames before each check. */
class FakePeer extends EventTarget {
  static all: FakePeer[] = [];
  iceGatheringState = "complete";
  connectionState = "new";
  localDescription: { sdp: string } | null = null;
  ontrack: ((event: unknown) => void) | null = null;
  onconnectionstatechange: (() => void) | null = null;
  close = vi.fn();
  addTransceiver = vi.fn();
  frames = 60;
  private decoded = 0;
  private at = 0;
  constructor() { super(); FakePeer.all.push(this); }
  async createOffer() { return { type: "offer", sdp: "offer" }; }
  async setLocalDescription(description: { sdp: string }) { this.localDescription = description; }
  async setRemoteDescription() { this.ontrack?.({ track: {}, streams: ["stream"] }); }
  async getStats() {
    this.decoded += this.frames;
    this.at += 2000;
    return new Map([["video", {
      type: "inbound-rtp", kind: "video", timestamp: this.at, framesDecoded: this.decoded,
      bytesReceived: this.decoded * 2500, frameWidth: 1280, frameHeight: 720
    }]]);
  }
}

let app: App | undefined;
let player: ReturnType<typeof useVideoPlayback>;
const pass = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const mount = async () => {
  app = createApp(defineComponent({ setup() { player = useVideoPlayback("0102"); return () => h("div"); } }));
  app.mount(document.createElement("div"));
  await pass(0);
};
const failure = (status: number, message: string) => Object.assign(new Error(message), { status });

beforeEach(() => {
  vi.useFakeTimers();
  vi.resetAllMocks();
  localStorage.clear();
  setActivePinia(createPinia());
  FakePeer.all = [];
  vi.stubGlobal("RTCPeerConnection", FakePeer);
  vi.mocked(startPlayback).mockResolvedValue({ session: "session", answer: "answer" });
  vi.mocked(stopPlayback).mockResolvedValue();
});
afterEach(() => { app?.unmount(); app = undefined; vi.unstubAllGlobals(); vi.useRealTimers(); });

it("shows a video as live only while new pictures arrive", async () => {
  await mount();
  expect(startPlayback).toHaveBeenCalledWith("0102", "offer");
  expect(player.media.value).toBe("stream");
  expect(player.state.value).toBe("connecting");
  await pass(4000);
  expect(player.state.value).toBe("live");
  expect(player.quality.value).toEqual({ width: 1280, height: 720, fps: 30, kbps: 600 });

  FakePeer.all[0].frames = 0;
  await pass(4000);
  expect(player.state.value).toBe("frozen");
  FakePeer.all[0].frames = 60;
  await pass(2000);
  expect(player.state.value).toBe("live");

  // A longer silence starts a new connection and ends the old one.
  FakePeer.all[0].frames = 0;
  await pass(6000);
  expect(player.state.value).toBe("connecting");
  expect(FakePeer.all[0].close).toHaveBeenCalled();
  expect(stopPlayback).toHaveBeenCalledWith("0102", "session");
  await pass(1000);
  expect(FakePeer.all).toHaveLength(2);
});

it("gives the first picture more time than a lost one", async () => {
  await mount();
  FakePeer.all[0].frames = 0;
  await pass(10000);
  expect(FakePeer.all).toHaveLength(1);
  await pass(3000);
  expect(player.message.value).toBe("No picture arrives");
  expect(FakePeer.all).toHaveLength(2);
});

it("waits longer after each refusal, and gives up on a video it can't play", async () => {
  vi.mocked(startPlayback).mockRejectedValue(failure(409, "not live"));
  await mount();
  expect(player.message.value).toBe("Waiting for the sender");
  await pass(1000);
  expect(startPlayback).toHaveBeenCalledTimes(2);
  await pass(1000);
  expect(startPlayback).toHaveBeenCalledTimes(2);
  vi.mocked(startPlayback).mockRejectedValue(failure(422, "codec"));
  await pass(1000);
  expect(startPlayback).toHaveBeenCalledTimes(3);
  expect(player.state.value).toBe("unplayable");
  await pass(60000);
  expect(startPlayback).toHaveBeenCalledTimes(3);
  player.retry();
  await pass(0);
  expect(startPlayback).toHaveBeenCalledTimes(4);
});

it("reconnects when the connection fails", async () => {
  await mount();
  FakePeer.all[0].connectionState = "failed";
  FakePeer.all[0].onconnectionstatechange?.();
  expect(player.message.value).toBe("Connection lost");
  await pass(1000);
  expect(FakePeer.all).toHaveLength(2);
});

it("ends a playback that the hub grants after the tile is gone", async () => {
  let grant!: (value: { session: string; answer: string }) => void;
  vi.mocked(startPlayback).mockReturnValue(new Promise((resolve) => { grant = resolve; }));
  await mount();
  app?.unmount(); app = undefined;
  expect(FakePeer.all[0].close).toHaveBeenCalled();
  expect(stopPlayback).not.toHaveBeenCalled();
  grant({ session: "late", answer: "answer" });
  await pass(0);
  expect(stopPlayback).toHaveBeenCalledWith("0102", "late");
  expect(vi.getTimerCount()).toBe(0);
});

it("says so when the browser has no WebRTC", async () => {
  vi.stubGlobal("RTCPeerConnection", undefined);
  await mount();
  expect(player.state.value).toBe("unplayable");
});
