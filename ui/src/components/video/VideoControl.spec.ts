import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createApp, type App } from "vue";
import { createPinia, setActivePinia } from "pinia";
import { get } from "../../api/client";
import { videoOverview, type VideoStream } from "../../api/video";
import * as control from "../../api/videoControl";
import VideoControl from "./VideoControl.vue";

vi.mock("../../api/client", () => ({ get: vi.fn() }));
vi.mock("../../api/video", () => ({ videoOverview: vi.fn() }));
vi.mock("../../api/videoControl", () => ({
  addVideo: vi.fn(), removeVideo: vi.fn(), startVideo: vi.fn(), stopVideo: vi.fn(),
  videoServer: vi.fn(), saveVideoServer: vi.fn(), testVideoServer: vi.fn(),
  revokedVideoSenders: vi.fn(), allowVideoSender: vi.fn(), revokeVideoSender: vi.fn()
}));

const media = { viewers: 2, bitrate: 2_100_000, codec: "H264", width: 1280, height: 720, recording: false };
const stream = (id: number, rest: Partial<VideoStream> = {}): VideoStream => ({
  streamId: `id-${id}`, name: `Drone ${id}`, teamColor: "YELLOW", device: "drone", operatorName: "Ana",
  live: true, startedAt: 1798081951, stopped: false, fromPhone: false, media, ...rest
});
const idle = { live: false, media: null, startedAt: null };
const settings = { apiUrl: "http://127.0.0.1:9997", webrtcUrl: "http://127.0.0.1:8889", publishUrl: "" };

let app: App | undefined;
let host: HTMLDivElement;
const settle = () => vi.advanceTimersByTimeAsync(0);
const show = (streams: VideoStream[], rest = {}) => vi.mocked(videoOverview).mockResolvedValue({
  enabled: true, playback: true, serverError: "", serverVersion: "v1.23.0", maxStreams: 32, streams, ...rest
});
const mount = async () => {
  app = createApp(VideoControl).use(createPinia());
  app.mount(host);
  await settle();
};
/** Modals stand outside the page's own element. */
const button = (name: string) => {
  const found = [...document.querySelectorAll("button")]
    .find((element) => [element.getAttribute("aria-label"), element.textContent?.trim()].includes(name));
  if (!found) { throw new Error(`No button ${name}`); }
  return found;
};
const press = async (name: string) => { button(name).click(); await settle(); };
const fill = async (id: string, value: string) => {
  const field = document.getElementById(id) as HTMLInputElement;
  field.value = value;
  field.dispatchEvent(new Event(field.tagName === "SELECT" ? "change" : "input"));
  await settle();
};
const row = (name: string) => host.querySelector(`li[aria-label="${name}"]`)?.textContent ?? "";

beforeEach(() => {
  vi.useFakeTimers();
  vi.resetAllMocks();
  localStorage.clear();
  setActivePinia(createPinia());
  vi.mocked(control.videoServer).mockResolvedValue({ settings, fixed: [], canSave: true });
  vi.mocked(control.revokedVideoSenders).mockResolvedValue([]);
  vi.mocked(get).mockResolvedValue([]);
  host = document.createElement("div");
  document.body.appendChild(host);
});
afterEach(() => { app?.unmount(); app = undefined; host.remove(); vi.useRealTimers(); });

it("counts what is live and says what each video does", async () => {
  show([stream(1), stream(2, { media: { ...media, viewers: 1, recording: true } }), stream(3, idle), stream(4, { ...idle, stopped: true })]);
  await mount();
  const figures = [...host.querySelectorAll("dd")].map((figure) => figure.textContent);
  expect(figures).toEqual(["2 of 4", "3", "4.2 Mbit/s", "MediaMTX v1.23.0"]);
  expect(row("Drone 1")).toContain("1280 x 720 · H264 · 2.1 Mbit/s · 2 watching");
  expect(row("Drone 1")).not.toContain("Recording");
  expect(row("Drone 2")).toContain("Recording");
  expect(row("Drone 3")).toContain("Not sending");
  expect(row("Drone 4")).toContain("Stopped");
});

it("stops a video and starts it again", async () => {
  show([stream(1)]);
  await mount();
  show([stream(1, { ...idle, stopped: true })]);
  await press("Stop Drone 1");
  expect(control.stopVideo).toHaveBeenCalledWith("id-1");
  // The answer shows without a wait for the next look.
  expect(row("Drone 1")).toContain("The device is refused");
  show([stream(1, idle)]);
  await press("Start Drone 1");
  expect(control.startVideo).toHaveBeenCalledWith("id-1");
  expect(row("Drone 1")).toContain("Waits for the device");
});

it("removes a video only after a second yes", async () => {
  show([stream(1)]);
  await mount();
  await press("Remove Drone 1");
  await press("Keep");
  expect(control.removeVideo).not.toHaveBeenCalled();
  await press("Remove Drone 1");
  await press("Remove");
  expect(control.removeVideo).toHaveBeenCalledWith("id-1");
  expect(document.querySelector("[role=dialog]")).toBeNull();
});

it("adds a video and shows its address once", async () => {
  show([]);
  vi.mocked(get).mockImplementation(async (path) => path.endsWith("teams")
    ? [{ uid: "team-red", color: "RED" }, { uid: "team-blue", color: "DARK_BLUE" }]
    : [{ uid: "member", callsign: "Ana" }]);
  vi.mocked(control.addVideo).mockRejectedValueOnce(new Error("the name is too long"))
    .mockResolvedValueOnce({ url: "rtmp://host/r3v-1?user=rch&pass=k", path: "r3v-1", user: "rch", key: "k" });
  await mount();
  await press("Add video");
  const add = async () => {
    document.querySelector<HTMLFormElement>("[role=dialog] form")?.dispatchEvent(new Event("submit"));
    await settle();
  };
  await fill("video-name", " Drone 1 ");
  await fill("video-team", "team-blue");
  await fill("video-operator", "member");
  await add();
  expect(control.addVideo).toHaveBeenCalledWith({ name: "Drone 1", teamUid: "team-blue", device: null, operatorUid: "member" });
  expect(document.querySelector("[role=dialog]")?.textContent).toContain("the name is too long");
  await add();
  expect((document.getElementById("video-access-url") as HTMLInputElement).value).toContain("pass=k");
  await press("Done");
  expect(document.getElementById("video-access-url")).toBeNull();
});

it("sets up the first server without a reload", async () => {
  vi.mocked(control.videoServer).mockResolvedValue({
    settings: { apiUrl: "", webrtcUrl: "", publishUrl: "rtmp://host" }, fixed: ["publishUrl"], canSave: true
  });
  show([], { enabled: false, serverVersion: null });
  await mount();
  expect(host.textContent).toContain("Not set up");
  expect(button("Save").disabled).toBe(true);
  expect((document.getElementById("video-publishUrl") as HTMLInputElement).disabled).toBe(true);

  await fill("video-apiUrl", "http://127.0.0.1:9997");
  vi.mocked(control.testVideoServer).mockResolvedValueOnce({ version: "v1.23.0", problems: ["RTMP is off in MediaMTX."] })
    .mockResolvedValueOnce({ version: "v1.23.0", problems: [] });
  await press("Test");
  expect(host.textContent).toContain("RTMP is off in MediaMTX.");
  await press("Test");
  expect(host.textContent).toContain("MediaMTX v1.23.0 answers");
  expect(control.saveVideoServer).not.toHaveBeenCalled();

  vi.mocked(control.saveVideoServer).mockResolvedValue({ settings, fixed: [], canSave: true });
  show([]);
  host.querySelector("form")?.dispatchEvent(new Event("submit"));
  await settle();
  expect(host.textContent).toContain("No videos yet");
});

it("warns before a new server address ends live videos", async () => {
  show([stream(1)], { serverError: "MediaMTX does not answer." });
  await mount();
  expect(host.textContent).toContain("MediaMTX does not answer.");
  expect(host.textContent).not.toContain("ends the live videos");
  await fill("video-apiUrl", "https://video.example.org");
  expect(host.textContent).toContain("ends the live videos");
});

it("revokes a person or one device, and allows them again", async () => {
  vi.mocked(get).mockImplementation(async (path) => path.endsWith("teams")
    ? [{ uid: "team", color: "YELLOW" }]
    : [
      { uid: "ana", callsign: "Ana", team_uid: "team", rns_identity: "aaaaaaaa11", client_identities: ["aaaaaaaa11", "bbbbbbbb22"] },
      { uid: "ben", display_name: "Ben", rns_identity: "cccccccc33", client_identities: ["cccccccc33"] }
    ]);
  const drone = { type: "identity", id: "bbbbbbbb22" };
  const offered = () => [...document.querySelectorAll("#video-sender option")].map((option) => option.textContent?.trim());
  show([]);
  await mount();
  const panel = () => host.querySelector("[aria-label='Videos from REM']")?.textContent ?? "";
  expect(panel()).toContain("Nobody is revoked");
  expect(button("Revoke").disabled).toBe(true);
  expect(offered()).toEqual([
    "Choose a person or device", "Ana · Yellow team", "Ana · Yellow team · device aaaaaaaa",
    "Ana · Yellow team · device bbbbbbbb", "Ben"
  ]);

  vi.mocked(control.revokedVideoSenders).mockResolvedValue([drone]);
  await fill("video-sender", "identity-bbbbbbbb22");
  await press("Revoke");
  expect(control.revokeVideoSender).toHaveBeenCalledWith(drone);
  expect(offered()).not.toContain("Ana · Yellow team · device bbbbbbbb");

  const again = "Allow again for Ana · Yellow team · device bbbbbbbb";
  vi.mocked(control.allowVideoSender).mockRejectedValueOnce(new Error("The hub is locked."));
  await press(again);
  expect(panel()).toContain("The hub is locked.");
  vi.mocked(control.revokedVideoSenders).mockResolvedValue([]);
  await press(again);
  expect(control.allowVideoSender).toHaveBeenLastCalledWith(drone);
  expect(panel()).toContain("Nobody is revoked");
});

it("says how to keep out a phone whose video is removed", async () => {
  show([stream(1, { fromPhone: true })]);
  await mount();
  expect(row("Drone 1")).toContain("From REM");
  await press("Remove Drone 1");
  expect(document.querySelector("[role=dialog]")?.textContent).toContain("The phone can start a new video.");
});
