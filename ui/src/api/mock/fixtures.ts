import { nowIso } from "./helpers";

export const createInitialMockState = () => ({
  setup: {
    setupRequired: true,
    hubName: "",
    remotePassword: "",
    killSwitchPin: "",
    reticulumIdentityHash: "9d0b5f62a1c349f7b8d24e6c01a3f5ab",
    reticulumIdentityCreated: true,
    completedAt: null as string | null
  },
  authorizationRequired: false,
  topics: [
    { TopicID: "topic-1", TopicName: "Weather", TopicPath: "environment/weather", TopicDescription: "Sensor feed" },
    { TopicID: "topic-2", TopicName: "Logistics", TopicPath: "ops/logistics", TopicDescription: "Supply status" }
  ],
  subscribers: [
    { SubscriberID: "sub-1", Destination: "deadbeef01", TopicID: "topic-1", RejectTests: 0, Metadata: {} }
  ],
  clients: [
    { identity: "deadbeef01", last_seen: nowIso(), metadata: { display_name: "Field Team Alpha" } },
    { identity: "deadbeef02", last_seen: nowIso(), metadata: { display_name: "Field Team Beta" } }
  ],
  identities: [
    {
      Identity: "deadbeef01",
      Status: "Active",
      LastSeen: nowIso(),
      Metadata: { display_name: "Field Team Alpha" },
      IsBanned: false,
      IsBlackholed: false
    },
    {
      Identity: "deadbeef02",
      Status: "Active",
      LastSeen: nowIso(),
      Metadata: { display_name: "Field Team Beta" },
      IsBanned: false,
      IsBlackholed: false
    }
  ],
  files: [
    {
      FileID: 1,
      Name: "report.txt",
      MediaType: "text/plain",
      Category: "file",
      TopicID: "topic-2",
      Size: 1240,
      CreatedAt: nowIso()
    }
  ],
  images: [
    {
      FileID: 2,
      Name: "snapshot.svg",
      MediaType: "image/svg+xml",
      Category: "image",
      TopicID: "topic-1",
      Size: 2048,
      CreatedAt: nowIso()
    }
  ],
  chatMessages: [
    {
      MessageID: "msg-1",
      Direction: "inbound",
      Scope: "dm",
      State: "delivered",
      Content: "Signal check from the field.",
      Source: "deadbeef01",
      Destination: null,
      TopicID: null,
      Attachments: [],
      CreatedAt: nowIso(),
      UpdatedAt: nowIso()
    }
  ],
  telemetry: [
    {
      id: "t-1",
      identity_id: "deadbeef01",
      display_name: "Field Team Alpha",
      topic_id: "topic-1",
      created_at: nowIso(),
      location: { lat: 37.7749, lon: -122.4194, alt: 12 },
      data: { temperature_c: 22.4 }
    }
  ],
  markers: [
    {
      object_destination_hash: "marker-obj-1",
      origin_rch: "origin-1",
      type: "fire",
      symbol: "fire",
      name: "fire+demo",
      category: "napsg",
      position: { lat: 37.777, lon: -122.42 },
      time: nowIso(),
      stale_at: new Date(Date.now() + 24 * 60 * 60 * 1000).toISOString(),
      created_at: nowIso(),
      updated_at: nowIso(),
      notes: "Initial mock marker"
    }
  ],
  zones: [
    {
      zone_id: "zone-1",
      name: "Ops Corridor",
      points: [
        { lat: 37.78, lon: -122.45 },
        { lat: 37.81, lon: -122.43 },
        { lat: 37.79, lon: -122.4 }
      ],
      created_at: nowIso(),
      updated_at: nowIso()
    }
  ],
  events: [
    {
      id: "evt-1",
      created_at: nowIso(),
      message: "Hub started",
      level: "info",
      category: "system"
    }
  ],
  r3aktMissions: [
    {
      uid: "mission-1",
      mission_name: "Canadian Resistance",
      description: "Mock mission workspace for UI verification.",
      topic_id: "topic-1",
      mission_status: "ACTIVE",
      zones: ["zone-1"]
    }
  ],
  r3aktMissionChanges: [] as Record<string, unknown>[],
  r3aktLogEntries: [] as Record<string, unknown>[],
  r3aktTeams: [
    {
      uid: "team-1",
      mission_uid: "mission-1",
      team_name: "ELIOPOLI",
      team_description: "People that live here"
    }
  ],
  r3aktTeamMembers: [
    {
      uid: "member-1",
      team_uid: "team-1",
      rns_identity: "member-1-rns",
      display_name: "Silke",
      callsign: "Silke",
      role: "TEAM_MEMBER",
      client_identities: ["web"]
    },
    {
      uid: "member-2",
      team_uid: "team-1",
      rns_identity: "member-2-rns",
      display_name: "Corvo Columba Pixel",
      callsign: "Corvo Columba Pixel",
      role: "TEAM_MEMBER",
      client_identities: ["api"]
    }
  ],
  r3aktAssets: [] as Record<string, unknown>[],
  r3aktAssignments: [] as Record<string, unknown>[],
  r3aktDomainEvents: [] as Record<string, unknown>[],
  r3aktSkills: [
    { skill_uid: "skill-1", name: "Medic" },
    { skill_uid: "skill-2", name: "Signals" }
  ],
  r3aktTeamMemberSkills: [
    { team_member_rns_identity: "member-1-rns", skill_uid: "skill-1", level: 2 },
    { team_member_rns_identity: "member-2-rns", skill_uid: "skill-2", level: 1 }
  ],
  r3aktTaskSkillRequirements: [] as Record<string, unknown>[],
  emergencyActionMessages: [
    {
      callsign: "Silke",
      subjectType: "member",
      subjectId: "member-1",
      teamId: "team-1",
      reportedAt: nowIso(),
      overallStatus: "Yellow",
      securityStatus: "Yellow",
      capabilityStatus: "Unknown",
      preparednessStatus: "Yellow",
      medicalStatus: "Green",
      mobilityStatus: "Green",
      commsStatus: "Green"
    },
    {
      callsign: "Corvo Columba Pixel",
      subjectType: "member",
      subjectId: "member-2",
      teamId: "team-1",
      reportedAt: nowIso(),
      overallStatus: "Green",
      securityStatus: "Green",
      capabilityStatus: "Green",
      preparednessStatus: "Green",
      medicalStatus: "Green",
      mobilityStatus: "Green",
      commsStatus: "Green"
    }
  ],
  checklists: [] as Record<string, unknown>[],
  checklistTemplates: [] as Record<string, unknown>[],
  configText: "[core]\napp_name=RCH UI\n",
  reticulumConfigText:
    "[reticulum]\n" +
    "enable_transport = yes\n" +
    "share_instance = yes\n" +
    "\n" +
    "[logging]\n" +
    "loglevel = 4\n" +
    "\n" +
    "[interfaces]\n" +
    "[[UDP test]]\n" +
    "type = UDPInterface\n" +
    "interface_enabled = true\n" +
    "listen_ip = 0.0.0.0\n" +
    "listen_port = 4242\n" +
    "forward_ip = 255.255.255.255\n" +
    "forward_port = 4242\n",
  reticulumCapabilities: {
    runtime_active: true,
    os: "windows",
    identity_hash_hex_length: 20,
    supported_interface_types: [
      "AutoInterface",
      "TCPClientInterface",
      "TCPServerInterface",
      "UDPInterface",
      "I2PInterface",
      "SerialInterface",
      "KISSInterface",
      "AX25KISSInterface",
      "PipeInterface",
      "RNodeInterface",
      "RNodeMultiInterface"
    ],
    unsupported_interface_types: ["BackboneInterface", "RNodeIPInterface"],
    discoverable_interface_types: ["AutoInterface", "BackboneInterface", "TCPServerInterface", "UDPInterface"],
    autoconnect_interface_types: ["TCPClientInterface", "UDPInterface"],
    rns_version: "1.1.3"
  },
  reticulumDiscovery: {
    runtime_active: true,
    should_autoconnect: true,
    max_autoconnected_interfaces: 3,
    required_discovery_value: 14,
    interface_discovery_sources: [],
    refreshed_at: nowIso(),
    discovered_interfaces: [
      {
        discovery_hash: "d1c0very1",
        status: "available",
        status_code: 1,
        type: "TCPClientInterface",
        name: "Northern Relay",
        transport: "tcp",
        transport_id: "north-relay",
        network_id: "field-net",
        hops: 2,
        value: 15,
        received: nowIso(),
        last_heard: nowIso(),
        heard_count: 4,
        reachable_on: "10.1.40.8",
        port: 4242,
        config_entry: {
          name: "Northern Relay",
          type: "TCPClientInterface",
          interface_enabled: "yes",
          target_host: "10.1.40.8",
          target_port: "4242"
        }
      }
    ]
  },
  killSwitch: {
    state: "idle",
    arm_a: false,
    arm_b: false,
    pin_enrolled: false,
    pin_created_at: null as string | null,
    initial_pin: null as string | null,
    authorized_at: null as string | null,
    purge_started_at: null as string | null,
    progress_percent: 0,
    message: "Awaiting dual arm."
  }
});

export type MockState = ReturnType<typeof createInitialMockState>;

export const mockMarkerSymbols = [
  { id: "marker", set: "mdi", mdi: "map-marker", description: "Marker", category: "general" },
  { id: "vehicle", set: "mdi", mdi: "car", description: "Vehicle", category: "mobility" },
  { id: "drone", set: "mdi", mdi: "drone", description: "Drone", category: "mobility" },
  { id: "animal", set: "mdi", mdi: "paw", description: "Animal", category: "wildlife" },
  { id: "sensor", set: "mdi", mdi: "radar", description: "Sensor", category: "equipment" },
  { id: "radio", set: "mdi", mdi: "radio", description: "Radio", category: "equipment" },
  { id: "antenna", set: "mdi", mdi: "antenna", description: "Antenna", category: "equipment" },
  { id: "camera", set: "mdi", mdi: "camera", description: "Camera", category: "equipment" },
  { id: "fire", set: "mdi", mdi: "fire", description: "Fire", category: "incident" },
  { id: "flood", set: "mdi", mdi: "home-flood", description: "Flood", category: "incident" },
  { id: "person", set: "mdi", mdi: "account", description: "Person", category: "people" },
  { id: "group", set: "mdi", mdi: "account-group", description: "Group / Community", category: "people" },
  { id: "infrastructure", set: "mdi", mdi: "office-building", description: "Infrastructure", category: "infrastructure" },
  { id: "medic", set: "mdi", mdi: "hospital", description: "Medic", category: "medical" },
  { id: "alert", set: "mdi", mdi: "alert", description: "Alert", category: "incident" },
  { id: "task", set: "mdi", mdi: "clipboard-check", description: "Task", category: "task" }
];
