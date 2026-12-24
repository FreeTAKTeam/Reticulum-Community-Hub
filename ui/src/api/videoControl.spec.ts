import { beforeEach, expect, it, vi } from "vitest";
import { del, get, post, put } from "./client";
import { addVideo, removeVideo, saveVideoServer, startVideo, stopVideo, testVideoServer, videoServer } from "./videoControl";

vi.mock("./client", () => ({ get: vi.fn(), post: vi.fn(), put: vi.fn(), del: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); });

const settings = { apiUrl: "http://127.0.0.1:9997", webrtcUrl: "", publishUrl: "" };

it("calls the hub for each change of a video", async () => {
  await stopVideo("01");
  await startVideo("01");
  await removeVideo("01");
  expect(vi.mocked(post).mock.calls).toEqual([["/Video/Streams/01/Stop"], ["/Video/Streams/01/Start"]]);
  expect(del).toHaveBeenCalledWith("/Video/Streams/01");
});

it("needs the key in the answer for a new video", async () => {
  const video = { name: "Drone 1", teamUid: "t", device: null, operatorUid: null };
  vi.mocked(post).mockResolvedValueOnce({ streamId: "01", publish: { path: "r3v-01", user: "rch", key: "k", url: null } });
  await expect(addVideo(video)).resolves.toEqual({ url: null, path: "r3v-01", user: "rch", key: "k" });
  vi.mocked(post).mockResolvedValueOnce({ streamId: "01" });
  await expect(addVideo(video)).rejects.toThrow("Invalid video answer");
});

it("reads, saves and tests the server", async () => {
  const answer = { settings: { apiUrl: settings.apiUrl, webrtcUrl: null, publishUrl: null }, fixed: ["apiUrl"], canSave: true };
  vi.mocked(get).mockResolvedValueOnce(answer);
  await expect(videoServer()).resolves.toEqual({ settings, fixed: ["apiUrl"], canSave: true });
  vi.mocked(put).mockResolvedValueOnce(answer);
  await saveVideoServer(settings);
  expect(put).toHaveBeenCalledWith("/Video/Server", settings);
  vi.mocked(post).mockResolvedValueOnce({ version: null, problems: ["MediaMTX does not answer."] });
  await expect(testVideoServer(settings)).resolves.toEqual({ version: null, problems: ["MediaMTX does not answer."] });
  vi.mocked(get).mockResolvedValueOnce({ detail: "x" });
  await expect(videoServer()).rejects.toThrow("Invalid video answer");
});
