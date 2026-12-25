import binocularsSvg from "@mdi/svg/svg/binoculars.svg?raw";
import cctvSvg from "@mdi/svg/svg/cctv.svg?raw";
import quadcopterSvg from "@mdi/svg/svg/quadcopter.svg?raw";
import videoSvg from "@mdi/svg/svg/video.svg?raw";
import weatherNightSvg from "@mdi/svg/svg/weather-night.svg?raw";
import type { VideoStream } from "../../api/video";

const DEVICES: Record<string, { label: string; icon: string }> = {
  drone: { label: "Drone", icon: quadcopterSvg },
  binox: { label: "Binoculars", icon: binocularsSvg },
  nightVision: { label: "Night vision", icon: weatherNightSvg },
  camera: { label: "Camera", icon: cctvSvg }
};

export const DEVICE_OPTIONS = Object.entries(DEVICES).map(([value, { label }]) => ({ value, label }));

export const deviceLabel = ({ device }: VideoStream): string =>
  device ? DEVICES[device]?.label ?? device : "";

export const deviceIcon = ({ device }: VideoStream): string => DEVICES[device ?? ""]?.icon ?? videoSvg;

export const teamLabel = (color: string): string => {
  const team = color.replaceAll("_", " ").toLowerCase();
  return `${team[0].toUpperCase()}${team.slice(1)} team`;
};

/** "Ana · Yellow team", with whatever the hub knows. */
export const videoOperator = ({ operatorName, teamColor }: VideoStream): string =>
  [operatorName, teamColor && teamLabel(teamColor)].filter(Boolean).join(" · ");

export const bitrate = (kbps: number): string =>
  kbps < 1000 ? `${kbps} kbit/s` : `${(kbps / 1000).toFixed(1)} Mbit/s`;

/** "1280 x 720 · H264 · 2.1 Mbit/s · 2 watching", with whatever the server measured. */
export const videoFacts = ({ media }: VideoStream): string => media ? [
  media.width && media.height && `${media.width} x ${media.height}`,
  media.codec,
  media.bitrate !== null && bitrate(Math.round(media.bitrate / 1000)),
  `${media.viewers} watching`
].filter(Boolean).join(" · ") : "";
