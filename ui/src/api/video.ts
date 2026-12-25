import { del, get, isMissingRouteError, post } from "./client";
import { endpoints } from "./endpoints";

/** What the video server measures; a live stream has it a moment later. */
export interface VideoMedia {
  viewers: number;
  /** Bits per second; null until it is measured. */
  bitrate: number | null;
  codec: string | null;
  width: number | null;
  height: number | null;
  recording: boolean;
}

export interface VideoStream {
  streamId: string;
  name: string;
  teamColor: string | null;
  device: string | null;
  operatorName: string | null;
  live: boolean;
  /** Unix seconds. */
  startedAt: number | null;
  /** The operator closed it: its device is refused. */
  stopped: boolean;
  /** Its operator started it from a phone, over LXMF. */
  fromPhone: boolean;
  media: VideoMedia | null;
}

export interface VideoOverview {
  /** False when this hub has no video server, or is too old for one. */
  enabled: boolean;
  /** False when videos can't be watched through this hub. */
  playback: boolean;
  /** Why the video server does not work; empty when it does. */
  serverError: string;
  /** Null until the server has answered. */
  serverVersion: string | null;
  /** How many videos the hub accepts. */
  maxStreams: number;
  streams: VideoStream[];
}

export const record = (value: unknown): value is Record<string, unknown> =>
  Boolean(value) && typeof value === "object" && !Array.isArray(value);
const text = (value: unknown): string | null => typeof value === "string" && value.trim() ? value : null;

const count = (value: unknown): number | null => typeof value === "number" && Number.isFinite(value) ? value : null;

const decodeMedia = (value: unknown): VideoMedia | null => record(value) ? {
  viewers: count(value.viewers) ?? 0,
  bitrate: count(value.bitrate),
  codec: text(value.codec),
  width: count(value.width),
  height: count(value.height),
  recording: value.recording === true
} : null;

const decodeStream = (value: unknown): VideoStream => {
  if (!record(value) || typeof value.streamId !== "string" || typeof value.name !== "string" || typeof value.live !== "boolean") {
    throw new Error("Invalid video stream returned by the hub.");
  }
  return {
    streamId: value.streamId,
    name: value.name,
    teamColor: text(value.teamColor),
    device: text(value.device),
    operatorName: text(value.operatorName),
    live: value.live,
    startedAt: count(value.startedAt),
    stopped: value.stopped === true,
    fromPhone: value.fromPhone === true,
    media: decodeMedia(value.media)
  };
};

export const videoOverview = async (signal?: AbortSignal): Promise<VideoOverview> => {
  let response: unknown;
  try {
    response = await get<unknown>(endpoints.videoStreams, { signal, retries: 0 });
  } catch (error) {
    // The shared UI also serves Python 2.9, which has no video.
    if (isMissingRouteError(error)) {
      return { enabled: false, playback: false, serverError: "", serverVersion: null, maxStreams: 0, streams: [] };
    }
    throw error;
  }
  if (!record(response) || typeof response.enabled !== "boolean" || !Array.isArray(response.items)) {
    throw new Error("Invalid video list returned by the hub.");
  }
  const server = record(response.server) ? response.server : {};
  return {
    enabled: response.enabled,
    playback: response.playback === true,
    serverError: server.reachable === false ? text(server.error) ?? "The video server does not answer." : "",
    serverVersion: text(server.version),
    maxStreams: count(response.maxStreams) ?? 0,
    streams: response.items.map(decodeStream)
  };
};

const playbackPath = (streamId: string) => `${endpoints.videoStreams}/${encodeURIComponent(streamId)}/Playback`;

/** Hands the browser's WebRTC offer to the video server, through the hub. */
export const startPlayback = async (streamId: string, offer: string): Promise<{ session: string; answer: string }> => {
  const response = await post<unknown>(playbackPath(streamId), { offer });
  if (!record(response) || typeof response.session !== "string" || typeof response.answer !== "string") {
    throw new Error("Invalid playback answer returned by the hub.");
  }
  return { session: response.session, answer: response.answer };
};

export const stopPlayback = (streamId: string, session: string): Promise<void> =>
  del<void>(`${playbackPath(streamId)}/${encodeURIComponent(session)}`);
