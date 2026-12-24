import type { VideoStream } from "../../api/video";

const DEVICES: Record<string, string> = {
  drone: "Drone",
  binox: "Binoculars",
  nightVision: "Night vision",
  camera: "Camera"
};

/** "Binoculars · Ana · Yellow team", with whatever the hub knows. */
export const videoSource = (stream: VideoStream): string => {
  const team = stream.teamColor?.replaceAll("_", " ").toLowerCase();
  return [
    stream.device && (DEVICES[stream.device] ?? stream.device),
    stream.operatorName,
    team && `${team[0].toUpperCase()}${team.slice(1)} team`
  ].filter(Boolean).join(" · ");
};

export const bitrate = (kbps: number): string =>
  kbps < 1000 ? `${kbps} kbit/s` : `${(kbps / 1000).toFixed(1)} Mbit/s`;
