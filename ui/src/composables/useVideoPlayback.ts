import { onBeforeUnmount, onMounted, ref, shallowRef } from "vue";
import type { ApiError } from "../api/client";
import { startPlayback, stopPlayback } from "../api/video";
import { useConnectionStore } from "../stores/connection";

/** `frozen` means the last picture is old, so it must not pass for a live one. */
export type PlaybackState = "connecting" | "live" | "frozen" | "unplayable";
export interface VideoQuality { width: number; height: number; fps: number; kbps: number }

interface Attempt { peer: RTCPeerConnection; identity: string; session?: string }
interface Sample { at: number; frames: number; bytes: number; width: number; height: number }

const CHECK_MS = 2000;
const FROZEN_CHECKS = 2;
const LOST_CHECKS = 3;
/** The first picture can take as long as the sender's pause between key frames. */
const FIRST_PICTURE_CHECKS = 6;
const GATHERING_MS = 2000;
const MAX_RETRY_MS = 15000;

/** The offer must hold every address of this browser: none can follow later. */
const addressesGathered = (peer: RTCPeerConnection): Promise<void> => new Promise((resolve) => {
  const done = () => {
    window.clearTimeout(timer);
    peer.removeEventListener("icegatheringstatechange", check);
    resolve();
  };
  const check = () => { if (peer.iceGatheringState === "complete") { done(); } };
  const timer = window.setTimeout(done, GATHERING_MS);
  peer.addEventListener("icegatheringstatechange", check);
  check();
});

const sampleOf = async (peer: RTCPeerConnection): Promise<Sample | undefined> => {
  let sample: Sample | undefined;
  (await peer.getStats()).forEach((entry) => {
    if (entry.type === "inbound-rtp" && entry.kind === "video") {
      sample = {
        at: entry.timestamp, frames: entry.framesDecoded ?? 0, bytes: entry.bytesReceived ?? 0,
        width: entry.frameWidth ?? 0, height: entry.frameHeight ?? 0
      };
    }
  });
  return sample;
};

/** Plays one stream while its component is mounted, and reconnects after a loss. */
export const useVideoPlayback = (streamId: string) => {
  const connection = useConnectionStore();
  const media = shallowRef<MediaStream | null>(null);
  const state = ref<PlaybackState>("connecting");
  const message = ref("");
  const quality = ref<VideoQuality | null>(null);
  let current: Attempt | undefined;
  let last: Sample | undefined;
  let idleChecks = 0;
  let losses = 0;
  let retryTimer: number | undefined;
  let checkTimer: number | undefined;

  const release = (attempt: Attempt) => {
    attempt.peer.close();
    const { session } = attempt;
    attempt.session = undefined;
    // The video server ends an abandoned session by itself, only later.
    if (session && attempt.identity === connection.requestIdentity) {
      stopPlayback(streamId, session).catch((error) => console.warn("Unable to end a playback", error));
    }
  };

  const disconnect = () => {
    window.clearTimeout(retryTimer);
    window.clearInterval(checkTimer);
    const attempt = current;
    current = undefined;
    last = undefined;
    media.value = null;
    quality.value = null;
    if (attempt) { release(attempt); }
  };

  const lose = (reason: string, again = true) => {
    disconnect();
    message.value = reason;
    state.value = again ? "connecting" : "unplayable";
    if (again) {
      retryTimer = window.setTimeout(connect, Math.min(1000 * 2 ** losses, MAX_RETRY_MS));
      losses += 1;
    }
  };

  const check = async (attempt: Attempt) => {
    const sample = await sampleOf(attempt.peer);
    if (attempt !== current) { return; }
    if (sample && sample.frames > (last?.frames ?? 0)) {
      const seconds = last ? (sample.at - last.at) / 1000 : 0;
      quality.value = last && seconds > 0 ? {
        width: sample.width, height: sample.height,
        fps: Math.round((sample.frames - last.frames) / seconds),
        kbps: Math.round((sample.bytes - last.bytes) * 8 / 1000 / seconds)
      } : null;
      last = sample;
      idleChecks = 0;
      losses = 0;
      message.value = "";
      state.value = "live";
      return;
    }
    idleChecks += 1;
    if (idleChecks >= (last ? LOST_CHECKS : FIRST_PICTURE_CHECKS)) { lose("No picture arrives"); }
    else if (state.value === "live" && idleChecks >= FROZEN_CHECKS) { state.value = "frozen"; }
  };

  const connect = async () => {
    disconnect();
    if (typeof RTCPeerConnection === "undefined") { lose("This browser can't play live video", false); return; }
    state.value = "connecting";
    idleChecks = 0;
    const peer = new RTCPeerConnection();
    const attempt: Attempt = { peer, identity: connection.requestIdentity };
    current = attempt;
    peer.addTransceiver("video", { direction: "recvonly" });
    peer.ontrack = ({ track, streams }) => {
      if (attempt === current) { media.value = streams[0] ?? new MediaStream([track]); }
    };
    peer.onconnectionstatechange = () => {
      if (attempt === current && peer.connectionState === "failed") { lose("Connection lost"); }
    };
    try {
      await peer.setLocalDescription(await peer.createOffer());
      await addressesGathered(peer);
      if (attempt !== current) { return; }
      const { session, answer } = await startPlayback(streamId, peer.localDescription?.sdp ?? "");
      attempt.session = session;
      if (attempt !== current) { release(attempt); return; }
      await peer.setRemoteDescription({ type: "answer", sdp: answer });
      if (attempt !== current) { return; }
      checkTimer = window.setInterval(() => {
        check(attempt).catch((error) => console.warn("Unable to check a playback", error));
      }, CHECK_MS);
    } catch (failure) {
      if (attempt !== current) { return; }
      const error = failure as ApiError;
      if (error.status === 409) { lose("Waiting for the sender"); }
      else { lose(error.message || "Unable to connect", error.status !== 422); }
    }
  };

  const retry = () => { losses = 0; void connect(); };

  onMounted(connect);
  onBeforeUnmount(disconnect);
  return { media, state, message, quality, retry };
};
