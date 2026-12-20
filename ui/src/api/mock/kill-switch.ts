import type { MockState } from "./fixtures";
import { nowIso } from "./helpers";

const clampPercent = (value: number) => Math.max(0, Math.min(100, Math.round(value)));
const BYTE_TOTAL = 2_730_000_000_000;

export const buildKillSwitchManifest = (mockState: MockState, progressPercent: number) => {
  const missionRecordTotal =
    mockState.r3aktMissions.length +
    mockState.r3aktMissionChanges.length +
    mockState.r3aktLogEntries.length +
    mockState.r3aktTeams.length +
    mockState.r3aktTeamMembers.length +
    mockState.r3aktAssets.length +
    mockState.r3aktAssignments.length +
    mockState.r3aktDomainEvents.length +
    mockState.checklists.length +
    mockState.checklistTemplates.length;

  const totals = [
    {
      id: "database-tables",
      label: "Database tables",
      short: "DB",
      total:
        mockState.topics.length +
        mockState.subscribers.length +
        mockState.clients.length +
        mockState.identities.length +
        mockState.events.length +
        42,
      unit: "records",
      weight: 1
    },
    {
      id: "mission-records",
      label: "Mission records",
      short: "MR",
      total: Math.max(1, missionRecordTotal),
      unit: "records",
      weight: 0.92
    },
    {
      id: "files-documents",
      label: "Files and documents",
      short: "FD",
      total: Math.max(1, mockState.files.length + mockState.images.length),
      unit: "objects",
      weight: 0.78
    },
    {
      id: "telemetry-data",
      label: "Telemetry data",
      short: "TL",
      total: BYTE_TOTAL,
      unit: "bytes",
      weight: 0.64
    },
    {
      id: "auth-session-data",
      label: "Auth/session data",
      short: "AU",
      total: Math.max(1, mockState.identities.length + mockState.clients.length),
      unit: "tokens",
      weight: 0.5
    }
  ] as const;

  return totals.map((target) => {
    const targetPercent = clampPercent(progressPercent * target.weight);
    return {
      ...target,
      erased: Math.round(target.total * (targetPercent / 100)),
      state: targetPercent >= 100 ? "erased" : progressPercent > 0 ? "erasing" : "queued"
    };
  });
};

export const refreshKillSwitchProgress = (mockState: MockState): void => {
  if (mockState.killSwitch.state !== "deleting" || !mockState.killSwitch.purge_started_at) {
    return;
  }
  const elapsedMs = Date.now() - new Date(mockState.killSwitch.purge_started_at).getTime();
  const nextProgress = clampPercent((elapsedMs / 26000) * 100);
  mockState.killSwitch.progress_percent = nextProgress;
  if (nextProgress >= 100) {
    mockState.killSwitch.state = "completed";
    mockState.killSwitch.message = "Simulated purge completed.";
  } else {
    mockState.killSwitch.message = "Simulated purge in progress.";
  }
};

export const buildKillSwitchStatusPayload = (mockState: MockState) => {
  refreshKillSwitchProgress(mockState);
  return {
    ...mockState.killSwitch,
    targets: buildKillSwitchManifest(mockState, mockState.killSwitch.progress_percent),
    updated_at: nowIso()
  };
};
