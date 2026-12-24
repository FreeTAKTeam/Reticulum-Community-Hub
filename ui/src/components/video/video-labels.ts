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

export const deviceLabel = ({ device }: VideoStream): string =>
  device ? DEVICES[device]?.label ?? device : "";

export const deviceIcon = ({ device }: VideoStream): string => DEVICES[device ?? ""]?.icon ?? videoSvg;

/** "Ana · Yellow team", with whatever the hub knows. */
export const videoOperator = (stream: VideoStream): string => {
  const team = stream.teamColor?.replaceAll("_", " ").toLowerCase();
  return [
    stream.operatorName,
    team && `${team[0].toUpperCase()}${team.slice(1)} team`
  ].filter(Boolean).join(" · ");
};

export const bitrate = (kbps: number): string =>
  kbps < 1000 ? `${kbps} kbit/s` : `${(kbps / 1000).toFixed(1)} Mbit/s`;
