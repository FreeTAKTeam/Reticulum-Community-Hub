<template>
  <form class="control-form cui-panel" aria-label="Videos from REM" @submit.prevent="revoke">
    <h3>Videos from REM</h3>
    <p class="control-help">
      Everyone in a team may start a video from their device. Revoke that for a person or for one of their devices,
      and their video ends within seconds.
    </p>
    <ul v-if="revoked.length">
      <li v-for="sender in revoked" :key="key(sender)" class="control-sender">
        <span>{{ name(sender) }}</span>
        <BaseButton variant="secondary" size="sm" icon-left="undo" :disabled="busy" @click="allow(sender)">
          Allow again<span class="sr-only">{{ ` for ${name(sender)}` }}</span>
        </BaseButton>
      </li>
    </ul>
    <p v-else-if="loaded">Nobody is revoked.</p>
    <BaseSelect id="video-sender" v-model="chosen" label="Person or device" :options="options" />
    <p v-if="loaded && !senders.length" class="control-warning">
      There is nobody in a team yet. Add people under <RouterLink to="/users">Users</RouterLink>.
    </p>
    <p v-if="error" class="control-warning" role="alert">{{ error }}</p>
    <div class="control-actions">
      <BaseButton type="submit" variant="danger" icon-left="ban" :loading="busy" :disabled="!chosen">Revoke</BaseButton>
    </div>
  </form>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import BaseButton from "../BaseButton.vue";
import BaseSelect from "../BaseSelect.vue";
import { get } from "../../api/client";
import { endpoints } from "../../api/endpoints";
import { allowVideoSender, revokedVideoSenders, revokeVideoSender, type VideoSender } from "../../api/videoControl";
import type { TeamMemberRecord, TeamRecord } from "../../types/api";
import { teamLabel } from "./video-labels";

const revoked = ref<VideoSender[]>([]);
const senders = ref<(VideoSender & { name: string })[]>([]);
const chosen = ref("");
const loaded = ref(false);
const busy = ref(false);
const error = ref("");

const key = ({ type, id }: VideoSender) => `${type}-${id}`;
const name = (sender: VideoSender) => senders.value.find((known) => key(known) === key(sender))?.name ?? sender.id;
const options = computed(() => [
  { value: "", label: "Choose a person or device" },
  ...senders.value.filter((sender) => !revoked.value.some((other) => key(other) === key(sender)))
    .map((sender) => ({ value: key(sender), label: sender.name }))
]);

const attempt = async (action: () => Promise<void>) => {
  busy.value = true;
  error.value = "";
  try {
    await action();
    revoked.value = await revokedVideoSenders();
  } catch (failure) {
    error.value = failure instanceof Error ? failure.message : "The hub does not answer.";
  } finally {
    busy.value = false;
  }
};
onMounted(() => attempt(async () => {
  const [teams, members] = await Promise.all([
    get<TeamRecord[]>(endpoints.r3aktTeams), get<TeamMemberRecord[]>(endpoints.r3aktTeamMembers)
  ]);
  senders.value = members.flatMap((member) => {
    if (!member.uid) { return []; }
    const color = teams.find((team) => team.uid === member.team_uid)?.color;
    const person = member.callsign?.trim() || member.display_name || member.uid;
    const label = color ? `${person} · ${teamLabel(color)}` : person;
    const devices = [...new Set([member.rns_identity, ...member.client_identities ?? []])]
      .filter((id): id is string => Boolean(id));
    // With a single device, the person is the device.
    return [
      { type: "team_member", id: member.uid, name: label },
      ...(devices.length > 1 ? devices.map((id) => ({ type: "identity", id, name: `${label} · device ${id.slice(0, 8)}` })) : [])
    ];
  });
  loaded.value = true;
}));
const revoke = () => attempt(async () => {
  const sender = senders.value.find((known) => key(known) === chosen.value);
  if (!sender) { return; }
  await revokeVideoSender({ type: sender.type, id: sender.id });
  chosen.value = "";
});
const allow = (sender: VideoSender) => attempt(() => allowVideoSender(sender));
</script>

<style scoped src="./VideoControl.css"></style>
