import { beforeEach, expect, it, vi } from "vitest";
import { get, post } from "./client";
import { startPlayback, videoOverview } from "./video";

vi.mock("./client", async (original) => ({
  ...await original<typeof import("./client")>(), get: vi.fn(), post: vi.fn(), del: vi.fn()
}));

beforeEach(() => { vi.resetAllMocks(); });

const stream = {
  streamId: "0102030405060708", name: "Drone 1", teamUid: "t", teamColor: "DARK_BLUE", device: "drone",
  operatorUid: "m", operatorName: "Ana", live: true, startedAt: 1798081951, revision: 3, stopped: false,
  media: { viewers: 2, bitrate: null, codec: "H264", width: 1280, height: 720, recording: false }
};

it("reads what the wall shows and leaves the rest", async () => {
  vi.mocked(get).mockResolvedValue({ enabled: true, playback: true, server: { reachable: false, error: "refused", version: "v1.23.0" }, maxStreams: 32, items: [stream, { ...stream, live: false, media: null, stopped: true }] });
  const read = {
    streamId: "0102030405060708", name: "Drone 1", teamColor: "DARK_BLUE", device: "drone",
    operatorName: "Ana", live: true, startedAt: 1798081951, stopped: false, fromPhone: false, media: stream.media
  };
  await expect(videoOverview()).resolves.toEqual({
    enabled: true, playback: true, serverError: "refused", serverVersion: "v1.23.0", maxStreams: 32,
    streams: [read, { ...read, live: false, media: null, stopped: true }]
  });
});

it("tells a hub without video from a broken answer", async () => {
  vi.mocked(get).mockRejectedValueOnce(Object.assign(new Error("Not Found"), { status: 404 }));
  await expect(videoOverview()).resolves.toMatchObject({ enabled: false, streams: [] });
  vi.mocked(get).mockRejectedValueOnce(Object.assign(new Error("broken"), { status: 500 }));
  await expect(videoOverview()).rejects.toThrow("broken");
  vi.mocked(get).mockResolvedValueOnce({ enabled: true, items: [{ ...stream, live: "yes" }] });
  await expect(videoOverview()).rejects.toThrow("Invalid video stream");
});

it("sends the offer to the hub and refuses an answer without a session", async () => {
  vi.mocked(post).mockResolvedValueOnce({ session: "s", answer: "a" });
  await expect(startPlayback("0102", "offer")).resolves.toEqual({ session: "s", answer: "a" });
  expect(post).toHaveBeenCalledWith("/Video/Streams/0102/Playback", { offer: "offer" });
  vi.mocked(post).mockResolvedValueOnce({ answer: "a" });
  await expect(startPlayback("0102", "offer")).rejects.toThrow("Invalid playback answer");
});
