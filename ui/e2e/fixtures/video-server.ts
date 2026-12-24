import { spawn, type ChildProcess } from "node:child_process";
import { mkdtemp, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Page } from "@playwright/test";

const API = "http://127.0.0.1:9997/v3";
const WEBRTC = "http://127.0.0.1:8889";
const CONFIG = `
authInternalUsers:
  - user: any
    permissions: [{action: publish}, {action: read}, {action: api}]
api: yes
apiAddress: 127.0.0.1:9997
webrtc: yes
webrtcAddress: 127.0.0.1:8889
rtmp: no
rtsp: no
hls: no
srt: no
moq: no
paths: {all_others: {}}
`;

export type Scene = "drone" | "binox" | "nightVision";

const exchange = async (path: string, offer: string): Promise<Response> => {
  for (let attempt = 0; ; attempt += 1) {
    const response = await fetch(`${WEBRTC}/${path}`, { method: "POST", headers: { "Content-Type": "application/sdp" }, body: offer });
    // A path refuses a new sender for a moment after the old one left.
    if (response.status < 500 || attempt === 20) { return response; }
    await new Promise((resolve) => { setTimeout(resolve, 250); });
  }
};

/** A real MediaMTX. The page under test sends to it too, with drawn pictures. */
export class VideoServer {
  private process?: ChildProcess;

  async start(binary: string) {
    const directory = await mkdtemp(join(tmpdir(), "mediamtx-"));
    const config = join(directory, "mediamtx.yml");
    await writeFile(config, CONFIG);
    this.process = spawn(binary, [config], { cwd: directory, stdio: "inherit" });
    for (let attempt = 0; attempt < 100; attempt += 1) {
      if (await this.live().then(() => true, () => false)) { return; }
      await new Promise((resolve) => { setTimeout(resolve, 100); });
    }
    throw new Error("MediaMTX did not start");
  }

  stop() { this.process?.kill(); }

  /** The paths that can be watched now. */
  async live(): Promise<Set<string>> {
    const response = await fetch(`${API}/paths/list`);
    const { items } = await response.json() as { items: { name: string; ready: boolean }[] };
    return new Set(items.filter((path) => path.ready).map((path) => path.name));
  }

  /** What the hub does for a playback. */
  play(path: string, offer: string) { return exchange(`${path}/whep`, offer); }
  end(path: string, session: string) { return fetch(`${WEBRTC}/${path}/whep/${session}`, { method: "DELETE" }); }

  async send(page: Page, path: string, scene: Scene) {
    const offer = await page.evaluate(draw, { path, scene });
    const response = await exchange(`${path}/whip`, offer);
    const answer = await response.text();
    if (response.status !== 201) { throw new Error(`MediaMTX refused ${path}: ${answer}`); }
    await page.evaluate(async ({ path, answer }) => {
      await (Reflect.get(window, `sender-${path}`) as RTCPeerConnection).setRemoteDescription({ type: "answer", sdp: answer });
    }, { path, answer });
  }

  /** The sender goes without a word, as with a lost radio link. */
  drop(page: Page, path: string) {
    return page.evaluate((path) => { (Reflect.get(window, `sender-${path}`) as RTCPeerConnection).close(); }, path);
  }
}

/** Runs in the page. Returns an H.264 offer, which is what the drone app sends. */
const draw = async ({ path, scene }: { path: string; scene: Scene }) => {
  const canvas = document.createElement("canvas");
  canvas.width = 960; canvas.height = 540;
  const context = canvas.getContext("2d");
  if (!context) { throw new Error("No canvas"); }
  const [sky, hills, mark] = {
    drone: ["#7d9a62", "#4d6b3c", "#e8e2cf"], binox: ["#20242c", "#4a505c", "#fff3d6"], nightVision: ["#04260d", "#0c5a22", "#a9ffb8"]
  }[scene];
  let step = Number(path) * 157;
  const paint = () => {
    step += 1;
    context.fillStyle = sky; context.fillRect(0, 0, 960, 540);
    context.fillStyle = hills;
    for (let hill = 0; hill < 8; hill += 1) {
      context.beginPath();
      context.ellipse(((hill * 170 + step) % 1300) - 170, 500 - hill % 3 * 70, 180, 90 + hill * 9, 0, 0, Math.PI * 2);
      context.fill();
    }
    context.fillStyle = mark; context.fillRect(470 + Math.sin(step / 20) * 120, 310, 20, 44);
    context.strokeStyle = mark; context.strokeRect(405, 225, 150, 150);
  };
  paint();
  window.setInterval(paint, 66);
  const peer = new RTCPeerConnection();
  const stream = canvas.captureStream(15);
  const { sender } = peer.addTransceiver(stream.getVideoTracks()[0], { direction: "sendonly", streams: [stream] });
  const codecs = RTCRtpSender.getCapabilities("video")?.codecs.filter((codec) => codec.mimeType === "video/H264") ?? [];
  if (!codecs.length) { throw new Error("This browser can't send H.264"); }
  peer.getTransceivers()[0].setCodecPreferences(codecs);
  await peer.setLocalDescription(await peer.createOffer());
  const parameters = sender.getParameters();
  parameters.encodings.forEach((encoding) => { encoding.maxBitrate = 800_000; });
  await sender.setParameters(parameters);
  while (peer.iceGatheringState !== "complete") { await new Promise((resolve) => { setTimeout(resolve, 50); }); }
  Reflect.set(window, `sender-${path}`, peer);
  return peer.localDescription?.sdp ?? "";
};
