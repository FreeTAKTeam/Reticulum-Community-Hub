import { del, get, isMissingRouteError, post } from "./client";
import { endpoints } from "./endpoints";

export interface VideoStream {
  streamId: string;
  name: string;
  teamColor: string | null;
  device: string | null;
  operatorName: string | null;
  live: boolean;
  /** Unix seconds. */
  startedAt: number | null;
}

export interface VideoOverview {
  /** False when this hub has no video server, or is too old for one. */
  enabled: boolean;
  /** False when videos can't be watched through this hub. */
  playback: boolean;
  /** Why the video server does not work; empty when it does. */
  serverError: string;
  streams: VideoStream[];
}

const record = (value: unknown): value is Record<string, unknown> =>
  Boolean(value) && typeof value === "object" && !Array.isArray(value);
const text = (value: unknown): string | null => typeof value === "string" && value.trim() ? value : null;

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
    startedAt: typeof value.startedAt === "number" ? value.startedAt : null
  };
};

export const videoOverview = async (signal?: AbortSignal): Promise<VideoOverview> => {
  let response: unknown;
  try {
    response = await get<unknown>(endpoints.videoStreams, { signal, retries: 0 });
  } catch (error) {
    // The shared UI also serves Python 2.9, which has no video.
    if (isMissingRouteError(error)) { return { enabled: false, playback: false, serverError: "", streams: [] }; }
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
