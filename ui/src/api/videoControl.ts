import { del, get, post, put, request } from "./client";
import { endpoints } from "./endpoints";
import { record } from "./video";

export interface NewVideo {
  name: string;
  teamUid: string;
  device: string | null;
  operatorUid: string | null;
}

/** What a device needs to send. The hub shows the key only once. */
export interface PublishAccess {
  /** The whole address, key included; null when the hub has no publish address. */
  url: string | null;
  path: string;
  user: string;
  key: string;
}

export interface VideoServerSettings {
  apiUrl: string;
  webrtcUrl: string;
  publishUrl: string;
}

export interface VideoServer {
  settings: VideoServerSettings;
  /** Set by environment variables on the hub's machine, so not from here. */
  fixed: string[];
  canSave: boolean;
}

export interface VideoServerTest {
  /** Null when no MediaMTX can be used at the address. */
  version: string | null;
  problems: string[];
}

const invalid = () => new Error("Invalid video answer returned by the hub.");
const string = (value: unknown): string => typeof value === "string" ? value : "";
const strings = (value: unknown): string[] => {
  if (!Array.isArray(value)) { throw invalid(); }
  return value.filter((item): item is string => typeof item === "string");
};
const streamPath = (streamId: string) => `${endpoints.videoStreams}/${encodeURIComponent(streamId)}`;

export const addVideo = async (video: NewVideo): Promise<PublishAccess> => {
  const response = await post<unknown>(endpoints.videoStreams, video);
  const publish = record(response) ? response.publish : null;
  if (!record(publish) || typeof publish.key !== "string") { throw invalid(); }
  return {
    url: string(publish.url) || null, path: string(publish.path), user: string(publish.user), key: publish.key
  };
};

export const removeVideo = (streamId: string): Promise<void> => del<void>(streamPath(streamId));
/** Ends the video at once, and refuses its device. */
export const stopVideo = (streamId: string): Promise<void> => post<void>(`${streamPath(streamId)}/Stop`);
/** Lets the device send again; the video starts when it does. */
export const startVideo = (streamId: string): Promise<void> => post<void>(`${streamPath(streamId)}/Start`);

const decodeServer = (response: unknown): VideoServer => {
  if (!record(response) || !record(response.settings)) { throw invalid(); }
  const { apiUrl, webrtcUrl, publishUrl } = response.settings;
  return {
    settings: { apiUrl: string(apiUrl), webrtcUrl: string(webrtcUrl), publishUrl: string(publishUrl) },
    fixed: strings(response.fixed),
    canSave: response.canSave === true
  };
};

export const videoServer = async (): Promise<VideoServer> => decodeServer(await get<unknown>(endpoints.videoServer));

export const saveVideoServer = async (settings: VideoServerSettings): Promise<VideoServer> =>
  decodeServer(await put<unknown>(endpoints.videoServer, settings));

export const testVideoServer = async (settings: VideoServerSettings): Promise<VideoServerTest> => {
  const response = await post<unknown>(`${endpoints.videoServer}/Test`, settings);
  if (!record(response)) { throw invalid(); }
  return { version: string(response.version) || null, problems: strings(response.problems) };
};

/** Lets one person start a video from a phone. */
const SEND_RIGHT = { operation: "mission.video.publish", scope_type: "global" };

/** Whom an operator gave the right: a team member, or an identity. */
export interface VideoSender {
  type: string;
  id: string;
}

const grant = ({ type, id }: VideoSender) => ({ ...SEND_RIGHT, subject_type: type, subject_id: id });

export const videoSenders = async (): Promise<VideoSender[]> => {
  const response = await get<unknown>(`${endpoints.r3aktRightsGrants}?${new URLSearchParams(SEND_RIGHT)}`);
  if (!Array.isArray(response)) { throw invalid(); }
  return response.filter(record).filter(({ granted }) => granted === true)
    .map(({ subject_type, subject_id }) => ({ type: string(subject_type), id: string(subject_id) }));
};
export const allowVideoSender = async (sender: VideoSender): Promise<void> => {
  await put<unknown>(endpoints.r3aktRightsGrants, grant(sender));
};
/** Ends the videos that the person sends. */
export const withdrawVideoSender = async (sender: VideoSender): Promise<void> => {
  await request<unknown>(endpoints.r3aktRightsGrants, { method: "DELETE", body: grant(sender) });
};
