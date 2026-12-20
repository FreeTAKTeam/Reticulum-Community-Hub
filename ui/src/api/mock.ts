import { createInitialMockState, mockMarkerSymbols } from "./mock/fixtures";
import { jsonResponse, nowIso, parseBody, textResponse } from "./mock/helpers";
import { buildKillSwitchStatusPayload } from "./mock/kill-switch";

const mockState = createInitialMockState();

let topicCounter = 3;
let subscriberCounter = 2;
let chatMessageCounter = 2;
let attachmentCounter = 3;
let markerCounter = 2;
let zoneCounter = 2;

const killSwitchStatusPayload = () => buildKillSwitchStatusPayload(mockState);

export const mockFetch = async (path: string, options: { method?: string; body?: unknown }) => {
  const method = (options.method ?? "GET").toUpperCase();
  const url = new URL(path, "http://localhost");
  const pathname = url.pathname;

  if (pathname === "/api/r3akt/setup/status" && method === "GET") {
    return jsonResponse({
      setup_required: mockState.setup.setupRequired,
      pin_enrolled: mockState.killSwitch.pin_enrolled,
      pin_created_at: mockState.killSwitch.pin_created_at,
      hub_name: mockState.setup.hubName || null,
      remote_password_configured: mockState.setup.remotePassword.length > 0,
      remote_password_created_at: mockState.setup.completedAt,
      config_path: "mock://rch.ini",
      reticulum_config_path: "mock://reticulum/config",
      reticulum_identity_hash: mockState.setup.reticulumIdentityHash,
      reticulum_identity_path: "mock://reticulum/identity",
      reticulum_identity_created: mockState.setup.reticulumIdentityCreated
    });
  }

  if (pathname === "/api/r3akt/setup/complete" && method === "POST") {
    const body = (await parseBody(options.body)) as Record<string, unknown> | undefined;
    const hubName = typeof body?.hub_name === "string" ? body.hub_name.trim() : "";
    const remotePassword =
      typeof body?.remote_password === "string" ? body.remote_password.trim() : "";
    const killSwitchPin =
      typeof body?.kill_switch_pin === "string" ? body.kill_switch_pin.trim() : "";
    if (!hubName) {
      return jsonResponse({ detail: "Hub name is required" }, 400);
    }
    if (Array.from(remotePassword).length < 8) {
      return jsonResponse({ detail: "Remote access password must contain at least eight characters" }, 400);
    }
    if (!/^\d{6}$/.test(killSwitchPin)) {
      return jsonResponse({ detail: "Kill switch PIN must contain exactly six digits" }, 400);
    }
    mockState.setup.setupRequired = false;
    mockState.setup.hubName = hubName;
    mockState.setup.remotePassword = remotePassword;
    mockState.setup.killSwitchPin = killSwitchPin;
    mockState.setup.completedAt = nowIso();
    mockState.configText = `[hub]\nname = ${hubName}\n`;
    if (typeof body?.reticulum_config_text === "string" && body.reticulum_config_text.trim()) {
      mockState.reticulumConfigText = body.reticulum_config_text;
    }
    mockState.killSwitch.pin_enrolled = true;
    mockState.killSwitch.pin_created_at = mockState.setup.completedAt;
    mockState.killSwitch.initial_pin = null;
    mockState.killSwitch.message = "Kill switch PIN enrolled by first-run setup.";
    return jsonResponse({
      setup_required: false,
      pin_enrolled: true,
      pin_created_at: mockState.killSwitch.pin_created_at,
      hub_name: mockState.setup.hubName,
      remote_password_configured: true,
      remote_password_created_at: mockState.setup.completedAt,
      config_path: "mock://rch.ini",
      reticulum_config_path: "mock://reticulum/config",
      reticulum_identity_hash: mockState.setup.reticulumIdentityHash,
      reticulum_identity_path: "mock://reticulum/identity",
      reticulum_identity_created: mockState.setup.reticulumIdentityCreated
    });
  }

  if (pathname === "/Status") {
    return jsonResponse({
      uptime_seconds: 4521,
      clients: mockState.clients.length,
      topics: mockState.topics.length,
      subscribers: mockState.subscribers.length,
      files: mockState.files.length,
      images: mockState.images.length,
      telemetry: {
        ingest_count: mockState.telemetry.length,
        last_ingest_at: mockState.telemetry[0]?.created_at ?? null
      }
    });
  }

  if (pathname === "/Control/Status") {
    return jsonResponse({
      status: "running",
      pid: 4321,
      host: "127.0.0.1",
      port: 8000,
      uptime_seconds: 4521
    });
  }

  if (pathname === "/Control/Start" && method === "POST") {
    return jsonResponse({
      status: "running",
      pid: 4321,
      host: "127.0.0.1",
      port: 8000,
      uptime_seconds: 1
    });
  }

  if (pathname === "/Control/Stop" && method === "POST") {
    return jsonResponse({ status: "stopping" });
  }

  if (pathname === "/Control/Announce" && method === "POST") {
    return jsonResponse({ status: "announce sent" });
  }

  if (pathname === "/Control/Sync" && method === "POST") {
    return jsonResponse({
      status: "sync_requested",
      propagation_node: "mock-node",
      fetch_result: {
        remote: "mock-node",
        result: {
          available_count: 0,
          fetched_count: 0,
          imported_count: 0
        }
      }
    });
  }

  if (pathname === "/api/r3akt/settings/authorization" && method === "GET") {
    return jsonResponse({ authorization_required: mockState.authorizationRequired });
  }

  if (pathname === "/api/r3akt/settings/authorization" && method === "PUT") {
    const body = (await parseBody(options.body)) as Record<string, unknown> | undefined;
    if (typeof body?.authorization_required !== "boolean") {
      return jsonResponse({ detail: "'authorization_required' must be provided as a boolean" }, 400);
    }
    mockState.authorizationRequired = body.authorization_required;
    return jsonResponse({ authorization_required: mockState.authorizationRequired });
  }

  if (pathname === "/api/r3akt/kill-switch/status" && method === "GET") {
    return jsonResponse(killSwitchStatusPayload());
  }

  if (pathname === "/api/r3akt/kill-switch/arm" && method === "POST") {
    if (!mockState.killSwitch.pin_enrolled) {
      return jsonResponse({ detail: "First-run setup must configure the kill switch PIN" }, 409);
    }
    const body = (await parseBody(options.body)) as Record<string, unknown> | undefined;
    mockState.killSwitch.arm_a = body?.arm_a === true;
    mockState.killSwitch.arm_b = body?.arm_b === true;
    if (mockState.killSwitch.state !== "deleting" && mockState.killSwitch.state !== "completed") {
      mockState.killSwitch.authorized_at = null;
      mockState.killSwitch.purge_started_at = null;
      mockState.killSwitch.progress_percent = 0;
      mockState.killSwitch.state =
        mockState.killSwitch.arm_a && mockState.killSwitch.arm_b ? "armed" : "idle";
      mockState.killSwitch.message =
        mockState.killSwitch.state === "armed" ? "Dual arm confirmed. Awaiting PIN." : "Awaiting dual arm.";
    }
    return jsonResponse(killSwitchStatusPayload());
  }

  if (pathname === "/api/r3akt/kill-switch/authorize" && method === "POST") {
    if (!mockState.killSwitch.pin_enrolled) {
      return jsonResponse({ detail: "First-run setup must configure the kill switch PIN" }, 409);
    }
    const body = (await parseBody(options.body)) as Record<string, unknown> | undefined;
    const pin = typeof body?.pin === "string" ? body.pin.trim() : "";
    if (!mockState.killSwitch.arm_a || !mockState.killSwitch.arm_b) {
      return jsonResponse({ detail: "Both kill-switch arms must be active before PIN authorization." }, 409);
    }
    if (!/^\d{6}$/.test(pin)) {
      return jsonResponse({ detail: "PIN must contain six digits." }, 400);
    }
    if (pin !== mockState.setup.killSwitchPin) {
      return jsonResponse({ detail: "Kill switch PIN rejected" }, 401);
    }
    if (mockState.killSwitch.state !== "deleting" && mockState.killSwitch.state !== "completed") {
      mockState.killSwitch.state = "authorized";
      mockState.killSwitch.authorized_at = nowIso();
      mockState.killSwitch.initial_pin = null;
      mockState.killSwitch.message = "PIN accepted by simulated core.";
    }
    return jsonResponse(killSwitchStatusPayload());
  }

  if (pathname === "/api/r3akt/kill-switch/purge" && method === "POST") {
    if (!mockState.killSwitch.pin_enrolled) {
      return jsonResponse({ detail: "First-run setup must configure the kill switch PIN" }, 409);
    }
    if (mockState.killSwitch.state !== "authorized") {
      return jsonResponse({ detail: "Kill switch must be authorized before purge can start." }, 409);
    }
    mockState.killSwitch.state = "deleting";
    mockState.killSwitch.purge_started_at = nowIso();
    mockState.killSwitch.progress_percent = 1;
    mockState.killSwitch.message = "Simulated purge in progress.";
    return jsonResponse(killSwitchStatusPayload());
  }

  if (pathname === "/Events") {
    return jsonResponse(mockState.events);
  }

  if (pathname === "/Topic") {
    if (method === "GET") {
      return jsonResponse(mockState.topics);
    }
    if (method === "POST") {
      const body = (await parseBody(options.body)) as any;
      const topic = {
        TopicID: body?.TopicID ?? `topic-${topicCounter++}`,
        TopicName: body?.TopicName ?? "New Topic",
        TopicPath: body?.TopicPath ?? `custom/${topicCounter}`,
        TopicDescription: body?.TopicDescription ?? ""
      };
      mockState.topics.push(topic);
      return jsonResponse(topic);
    }
    if (method === "PATCH") {
      const body = (await parseBody(options.body)) as any;
      const target = mockState.topics.find((item) => item.TopicID === body?.TopicID);
      if (!target) {
        return jsonResponse({ detail: "Topic not found" }, 404);
      }
      Object.assign(target, body ?? {});
      return jsonResponse(target);
    }
    if (method === "DELETE") {
      const id = url.searchParams.get("id");
      mockState.topics = mockState.topics.filter((topic) => topic.TopicID !== id);
      return jsonResponse({ deleted: true });
    }
  }

  if (pathname === "/Subscriber") {
    if (method === "GET") {
      return jsonResponse(mockState.subscribers);
    }
    if (method === "PATCH") {
      const body = (await parseBody(options.body)) as any;
      const target = mockState.subscribers.find((item) => item.SubscriberID === body?.SubscriberID);
      if (!target) {
        return jsonResponse({ detail: "Subscriber not found" }, 404);
      }
      Object.assign(target, body ?? {});
      return jsonResponse(target);
    }
    if (method === "DELETE") {
      const id = url.searchParams.get("id");
      mockState.subscribers = mockState.subscribers.filter((sub) => sub.SubscriberID !== id);
      return jsonResponse({ deleted: true });
    }
  }

  if (pathname === "/Subscriber/Add" && method === "POST") {
    const body = (await parseBody(options.body)) as any;
    const subscriber = {
      SubscriberID: body?.SubscriberID ?? `sub-${subscriberCounter++}`,
      Destination: body?.Destination ?? "deadbeef01",
      TopicID: body?.TopicID ?? "topic-1",
      RejectTests: body?.RejectTests ?? 0,
      Metadata: body?.Metadata ?? {}
    };
    mockState.subscribers.push(subscriber);
    return jsonResponse(subscriber);
  }

  if (pathname === "/File") {
    return jsonResponse(mockState.files);
  }

  const fileDetailMatch = pathname.match(/^\/File\/(\d+)$/);
  if (fileDetailMatch) {
    const id = Number(fileDetailMatch[1]);
    const target = mockState.files.find((entry) => entry.FileID === id);
    if (!target) {
      return jsonResponse({ detail: "File not found" }, 404);
    }
    if (method === "PATCH") {
      const body = (await parseBody(options.body)) as any;
      target.TopicID = typeof body?.TopicID === "string" && body.TopicID.trim() ? body.TopicID.trim() : null;
    }
    if (method === "DELETE") {
      mockState.files = mockState.files.filter((entry) => entry.FileID !== id);
    }
    return jsonResponse(target);
  }

  if (pathname === "/Image") {
    return jsonResponse(mockState.images);
  }

  const imageDetailMatch = pathname.match(/^\/Image\/(\d+)$/);
  if (imageDetailMatch) {
    const id = Number(imageDetailMatch[1]);
    const target = mockState.images.find((entry) => entry.FileID === id);
    if (!target) {
      return jsonResponse({ detail: "Image not found" }, 404);
    }
    if (method === "PATCH") {
      const body = (await parseBody(options.body)) as any;
      target.TopicID = typeof body?.TopicID === "string" && body.TopicID.trim() ? body.TopicID.trim() : null;
    }
    if (method === "DELETE") {
      mockState.images = mockState.images.filter((entry) => entry.FileID !== id);
    }
    return jsonResponse(target);
  }

  if (pathname === "/Status/Cpu") {
    const now = Date.now();
    return jsonResponse({
      interval_seconds: 5,
      capacity: 120,
      samples: Array.from({ length: 120 }, (_, index) => ({
        ts_ms: now - (119 - index) * 5000,
        system_percent: 18 + 12 * Math.sin(index / 9) + (index % 17 === 0 ? 40 : 0),
        process_percent: 3 + 2 * Math.sin(index / 5)
      }))
    });
  }

  if (pathname === "/Chat/Traffic") {
    const range = url.searchParams.get("range") ?? "24h";
    const shape = range === "1h" ? { count: 60, ms: 60_000 } : range === "7d" ? { count: 168, ms: 3_600_000 } : { count: 96, ms: 900_000 };
    const end = (Math.floor(Date.now() / shape.ms) + 1) * shape.ms;
    const start = end - shape.count * shape.ms;
    const buckets = Array.from({ length: shape.count }, (_, index) => {
      const received = Math.round(6 + 5 * Math.sin(index / 6) + (index % 7));
      const sent = received * 2 + (index % 5);
      return { start_ts_ms: start + index * shape.ms, received, sent, failed: index % 11 === 0 ? 2 : 0 };
    });
    const totals = buckets.reduce(
      (sum, bucket) => ({ received: sum.received + bucket.received, sent: sum.sent + bucket.sent, failed: sum.failed + bucket.failed }),
      { received: 0, sent: 0, failed: 0 }
    );
    return jsonResponse({ range, bucket_seconds: shape.ms / 1000, start_ts_ms: start, end_ts_ms: end, totals, buckets });
  }

  if (pathname === "/Chat/Messages") {
    return jsonResponse(mockState.chatMessages);
  }

  if (pathname === "/Chat/Message" && method === "POST") {
    const body = (await parseBody(options.body)) as any;
    const message = {
      MessageID: `msg-${chatMessageCounter++}`,
      Direction: "outbound",
      Scope: body?.Scope ?? "broadcast",
      State: "sent",
      Content: body?.Content ?? "",
      Source: "hub",
      Destination: body?.Destination ?? null,
      TopicID: body?.TopicID ?? null,
      Attachments: [],
      CreatedAt: nowIso(),
      UpdatedAt: nowIso()
    };
    mockState.chatMessages.push(message);
    return jsonResponse(message);
  }

  if (pathname === "/Chat/Attachment" && method === "POST") {
    const form = options.body instanceof FormData ? options.body : null;
    const category = form?.get("category") === "image" ? "image" : "file";
    const uploaded = form?.get("file");
    const file = uploaded instanceof File ? uploaded : null;
    const topicEntry = form?.get("topic_id");
    const topicId = typeof topicEntry === "string" ? topicEntry.trim() : "";
    const attachment = {
      FileID: attachmentCounter++,
      Name: file?.name ?? "mock-upload.bin",
      MediaType: file?.type || (category === "image" ? "image/png" : "application/octet-stream"),
      Size: file?.size ?? 2048,
      Category: category,
      TopicID: topicId,
      CreatedAt: nowIso()
    };
    if (category === "image") {
      mockState.images = [attachment, ...mockState.images];
    } else {
      mockState.files = [attachment, ...mockState.files];
    }
    return jsonResponse(attachment);
  }

  const fileRawMatch = pathname.match(/^\/File\/(\d+)\/raw$/);
  if (fileRawMatch) {
    const content = "Mock file content from RTH.";
    return textResponse(content, 200, "text/plain");
  }

  const imageRawMatch = pathname.match(/^\/Image\/(\d+)\/raw$/);
  if (imageRawMatch) {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><rect width="320" height="180" fill="#0b1120"/><text x="20" y="90" fill="#38bdf8" font-size="20">Mock Image</text></svg>`;
    return textResponse(svg, 200, "image/svg+xml");
  }

  if (pathname === "/Config") {
    if (method === "GET") {
      return textResponse(mockState.configText);
    }
    if (method === "PUT") {
      const body = await parseBody(options.body);
      mockState.configText = typeof body === "string" ? body : mockState.configText;
      return jsonResponse({ applied: true });
    }
  }

  if (pathname === "/Reticulum/Config") {
    if (method === "GET") {
      return textResponse(mockState.reticulumConfigText);
    }
    if (method === "PUT") {
      const body = await parseBody(options.body);
      mockState.reticulumConfigText = typeof body === "string" ? body : mockState.reticulumConfigText;
      return jsonResponse({ applied: true });
    }
  }

  if (pathname === "/Reticulum/Interfaces/Capabilities") {
    return jsonResponse(mockState.reticulumCapabilities);
  }

  if (pathname === "/Reticulum/Discovery") {
    return jsonResponse({
      ...mockState.reticulumDiscovery,
      refreshed_at: nowIso()
    });
  }

  if (pathname === "/Config/Validate" && method === "POST") {
    return jsonResponse({ valid: true });
  }

  if (pathname === "/Config/Rollback" && method === "POST") {
    return jsonResponse({ rolled_back: true });
  }

  if (pathname === "/Reticulum/Config/Validate" && method === "POST") {
    return jsonResponse({ valid: true });
  }

  if (pathname === "/Reticulum/Config/Rollback" && method === "POST") {
    return jsonResponse({ rolled_back: true });
  }

  if (pathname === "/Help") {
    return textResponse("# Commands\n\n- Help\n- Examples\n");
  }

  if (pathname === "/Examples") {
    return textResponse("# Examples\n\n{ \"Command\": \"ListTopic\" }\n");
  }

  if (pathname === "/Command/DumpRouting") {
    return jsonResponse({ routes: ["deadbeef01", "deadbeef02"] });
  }

  if (pathname === "/Client") {
    return jsonResponse(mockState.clients);
  }

  const clientActionMatch = pathname.match(/^\/Client\/(.+?)\/(Ban|Unban|Blackhole)$/);
  if (clientActionMatch && method === "POST") {
    const identity = clientActionMatch[1];
    const action = clientActionMatch[2];
    const target = mockState.identities.find((entry) => entry.Identity === identity);
    if (!target) {
      return jsonResponse({ detail: "Identity not found" }, 404);
    }
    if (action === "Ban") {
      target.IsBanned = true;
    }
    if (action === "Unban") {
      target.IsBanned = false;
      target.IsBlackholed = false;
    }
    if (action === "Blackhole") {
      target.IsBlackholed = true;
    }
    return jsonResponse(target);
  }

  if (pathname === "/Identities") {
    const page = Number(url.searchParams.get("page") || 1);
    const size = Number(url.searchParams.get("per_page") || 50);
    const identity = url.searchParams.get("identity")?.trim().toLowerCase();
    const search = url.searchParams.get("search")?.trim().toLowerCase() ?? "";
    const type = url.searchParams.get("client_type") ?? "all";
    const entries = mockState.identities.filter((entry) => (!identity || entry.Identity.toLowerCase() === identity) &&
      (!search || `${entry.Identity} ${entry.Metadata.display_name}`.toLowerCase().includes(search)) &&
      (type === "all" || type === "generic_lxmf"));
    return jsonResponse({ items: entries.slice((page - 1) * size, page * size), total: entries.length, page,
      per_page: size, total_pages: Math.ceil(entries.length / size), has_next: page < Math.ceil(entries.length / size) });
  }

  if (pathname === "/Telemetry") {
    return jsonResponse({ entries: mockState.telemetry });
  }

  if (pathname === "/checklists") {
    return jsonResponse({ checklists: mockState.checklists });
  }

  if (pathname === "/checklists/templates") {
    return jsonResponse({ templates: mockState.checklistTemplates });
  }

  if (pathname === "/api/r3akt/missions") {
    return jsonResponse(mockState.r3aktMissions);
  }

  if (pathname === "/api/r3akt/mission-changes") {
    return jsonResponse(mockState.r3aktMissionChanges);
  }

  if (pathname === "/api/r3akt/log-entries") {
    return jsonResponse(mockState.r3aktLogEntries);
  }

  if (pathname === "/api/r3akt/teams") {
    return jsonResponse(mockState.r3aktTeams);
  }

  if (pathname === "/api/r3akt/team-members") {
    return jsonResponse(mockState.r3aktTeamMembers);
  }

  if (pathname === "/api/r3akt/assets") {
    return jsonResponse(mockState.r3aktAssets);
  }

  if (pathname === "/api/r3akt/assignments") {
    return jsonResponse(mockState.r3aktAssignments);
  }

  if (pathname === "/api/r3akt/events") {
    return jsonResponse(mockState.r3aktDomainEvents);
  }

  if (pathname === "/api/r3akt/skills") {
    return jsonResponse(mockState.r3aktSkills);
  }

  if (pathname === "/api/r3akt/team-member-skills") {
    return jsonResponse(mockState.r3aktTeamMemberSkills);
  }

  if (pathname === "/api/r3akt/task-skill-requirements") {
    return jsonResponse(mockState.r3aktTaskSkillRequirements);
  }

  if (pathname === "/api/EmergencyActionMessage") {
    if (method === "GET") {
      return jsonResponse(mockState.emergencyActionMessages);
    }
    if (method === "POST") {
      const body = (await parseBody(options.body)) as Record<string, unknown>;
      const subjectId =
        typeof body?.subjectId === "string"
          ? body.subjectId.trim()
          : typeof body?.team_member_uid === "string"
            ? body.team_member_uid.trim()
            : "";
      const callsign = typeof body?.callsign === "string" ? body.callsign.trim() : "";
      if (!subjectId || !callsign) {
        return jsonResponse({ detail: "team_member_uid/subjectId and callsign are required" }, 400);
      }
      const nextRecord = {
        subjectType: "member",
        subjectId,
        callsign,
        teamId:
          typeof body?.teamId === "string"
            ? body.teamId.trim()
            : typeof body?.team_uid === "string"
              ? body.team_uid.trim()
              : "",
        reportedAt:
          typeof body?.reportedAt === "string"
            ? body.reportedAt
            : typeof body?.reported_at === "string"
              ? body.reported_at
              : nowIso(),
        overallStatus: typeof body?.overallStatus === "string" ? body.overallStatus : "Unknown",
        securityStatus: typeof body?.securityStatus === "string" ? body.securityStatus : "Unknown",
        capabilityStatus:
          typeof body?.capabilityStatus === "string"
            ? body.capabilityStatus
            : typeof body?.capability_status === "string"
              ? body.capability_status
            : typeof body?.securityCapability === "string"
              ? body.securityCapability
              : "Unknown",
        preparednessStatus:
          typeof body?.preparednessStatus === "string" ? body.preparednessStatus : "Unknown",
        medicalStatus: typeof body?.medicalStatus === "string" ? body.medicalStatus : "Unknown",
        mobilityStatus: typeof body?.mobilityStatus === "string" ? body.mobilityStatus : "Unknown",
        commsStatus: typeof body?.commsStatus === "string" ? body.commsStatus : "Unknown"
      };
      const existingIndex = mockState.emergencyActionMessages.findIndex((entry) => entry.subjectId === subjectId);
      if (existingIndex >= 0) {
        mockState.emergencyActionMessages.splice(existingIndex, 1, nextRecord);
      } else {
        mockState.emergencyActionMessages.push(nextRecord);
      }
      return jsonResponse(nextRecord);
    }
  }

  if (pathname === "/api/markers") {
    if (method === "GET") {
      return jsonResponse(mockState.markers);
    }
    if (method === "POST") {
      const body = (await parseBody(options.body)) as any;
      const objectHash = `marker-obj-${markerCounter++}`;
      const now = nowIso();
      const marker = {
        object_destination_hash: objectHash,
        origin_rch: "origin-1",
        type: body?.type ?? body?.symbol ?? "marker",
        symbol: body?.symbol ?? body?.type ?? "marker",
        name: body?.name ?? `marker-${markerCounter}`,
        category: body?.category ?? body?.symbol ?? "marker",
        position: { lat: body?.lat ?? 0, lon: body?.lon ?? 0 },
        time: now,
        stale_at: new Date(Date.now() + 24 * 60 * 60 * 1000).toISOString(),
        created_at: now,
        updated_at: now,
        notes: body?.notes ?? null
      };
      mockState.markers.push(marker);
      return jsonResponse(
        { object_destination_hash: marker.object_destination_hash, created_at: marker.created_at },
        201
      );
    }
  }

  if (pathname === "/api/zones") {
    if (method === "GET") {
      return jsonResponse(mockState.zones);
    }
    if (method === "POST") {
      const body = (await parseBody(options.body)) as any;
      const now = nowIso();
      const zone = {
        zone_id: `zone-${zoneCounter++}`,
        name: typeof body?.name === "string" ? body.name.trim() : "",
        points: Array.isArray(body?.points) ? body.points : [],
        created_at: now,
        updated_at: now
      };
      if (!zone.name) {
        return jsonResponse({ detail: "Zone name is required" }, 400);
      }
      if (zone.points.length < 3) {
        return jsonResponse({ detail: "Zone must contain at least 3 points" }, 400);
      }
      mockState.zones.push(zone);
      return jsonResponse({ zone_id: zone.zone_id, created_at: zone.created_at }, 201);
    }
  }

  const zoneMatch = pathname.match(/^\/api\/zones\/(.+?)$/);
  if (zoneMatch && method === "PATCH") {
    const zoneId = zoneMatch[1];
    const body = (await parseBody(options.body)) as any;
    const target = mockState.zones.find((entry) => entry.zone_id === zoneId);
    if (!target) {
      return jsonResponse({ detail: "Zone not found" }, 404);
    }
    if (typeof body?.name === "string") {
      const nextName = body.name.trim();
      if (!nextName) {
        return jsonResponse({ detail: "Zone name is required" }, 400);
      }
      target.name = nextName;
    }
    if (Array.isArray(body?.points)) {
      if (body.points.length < 3) {
        return jsonResponse({ detail: "Zone must contain at least 3 points" }, 400);
      }
      target.points = body.points;
    }
    target.updated_at = nowIso();
    return jsonResponse({ status: "ok", updated_at: target.updated_at });
  }

  if (zoneMatch && method === "DELETE") {
    const zoneId = zoneMatch[1];
    const index = mockState.zones.findIndex((entry) => entry.zone_id === zoneId);
    if (index < 0) {
      return jsonResponse({ detail: "Zone not found" }, 404);
    }
    const [removed] = mockState.zones.splice(index, 1);
    return jsonResponse({ status: "ok", deleted_at: removed.updated_at ?? nowIso() });
  }

  if (pathname === "/api/markers/symbols") {
    return jsonResponse(mockMarkerSymbols);
  }

  const markerPositionMatch = pathname.match(/^\/api\/markers\/(.+?)\/position$/);
  if (markerPositionMatch && method === "PATCH") {
    const markerId = markerPositionMatch[1];
    const body = (await parseBody(options.body)) as any;
    const target = mockState.markers.find((entry) => entry.object_destination_hash === markerId);
    if (!target) {
      return jsonResponse({ detail: "Marker not found" }, 404);
    }
    target.position = { lat: body?.lat ?? target.position.lat, lon: body?.lon ?? target.position.lon };
    target.time = nowIso();
    target.stale_at = new Date(Date.now() + 24 * 60 * 60 * 1000).toISOString();
    target.updated_at = nowIso();
    return jsonResponse({ status: "ok", updated_at: target.updated_at });
  }

  const markerUpdateMatch = pathname.match(/^\/api\/markers\/(.+?)$/);
  if (markerUpdateMatch && method === "DELETE") {
    const markerId = markerUpdateMatch[1];
    const index = mockState.markers.findIndex((entry) => entry.object_destination_hash === markerId);
    if (index < 0) {
      return jsonResponse({ detail: "Marker not found" }, 404);
    }
    const [removed] = mockState.markers.splice(index, 1);
    return jsonResponse({ status: "ok", deleted_at: removed.updated_at ?? nowIso() });
  }
  if (markerUpdateMatch && method === "PATCH") {
    const markerId = markerUpdateMatch[1];
    const body = (await parseBody(options.body)) as any;
    const target = mockState.markers.find((entry) => entry.object_destination_hash === markerId);
    if (!target) {
      return jsonResponse({ detail: "Marker not found" }, 404);
    }
    const nextName = typeof body?.name === "string" ? body.name.trim() : "";
    if (!nextName) {
      return jsonResponse({ detail: "Marker name is required" }, 400);
    }
    target.name = nextName;
    target.time = nowIso();
    target.stale_at = new Date(Date.now() + 24 * 60 * 60 * 1000).toISOString();
    target.updated_at = nowIso();
    return jsonResponse({ status: "ok", updated_at: target.updated_at });
  }

  if (pathname === "/api/v1/app/info") {
    return jsonResponse({
      name: "RCH UI",
      version: "1.35.1",
      description: "Mock hub",
      identity_directory: { supported: true, page_size: 50, recent_hours: 24, lookup_max_entries: 500, lookup_concurrency: 4 },
      rns_version: "0.9.0",
      lxmf_version: "0.7.0",
      storage_paths: {
        storage: "C:/rth/storage",
        files: "C:/rth/storage/files",
        images: "C:/rth/storage/images"
      }
    });
  }

  return jsonResponse({ detail: "Mock route not found" }, 404);
};

export const mockTelemetryEntry = () => ({
  id: `t-${Math.floor(Math.random() * 10000)}`,
  identity_id: "deadbeef01",
  display_name: "Field Team Alpha",
  topic_id: "topic-1",
  created_at: nowIso(),
  location: {
    lat: 37.7749 + Math.random() * 0.01,
    lon: -122.4194 + Math.random() * 0.01,
    alt: 10 + Math.random() * 5
  },
  data: { temperature_c: 22 + Math.random() * 2 }
});

export const mockSystemEvent = () => ({
  id: `evt-${Math.floor(Math.random() * 10000)}`,
  created_at: nowIso(),
  message: "Heartbeat received",
  level: "info",
  category: "system"
});

export const mockStatusPayload = () => ({
  uptime_seconds: 4521 + Math.floor(Math.random() * 100),
  clients: mockState.clients.length,
  topics: mockState.topics.length,
  subscribers: mockState.subscribers.length,
  files: mockState.files.length,
  images: mockState.images.length,
  telemetry: {
    ingest_count: mockState.telemetry.length,
    last_ingest_at: mockState.telemetry[0]?.created_at ?? null
  }
});
