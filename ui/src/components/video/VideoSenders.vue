<template>
  <form class="control-form cui-panel" aria-label="Videos from REM" @submit.prevent="allow">
    <h3>Videos from REM</h3>
    <p class="control-help">
      Only these people may start a video from their phone. Take back the right, and their video ends within seconds.
    </p>
    <ul v-if="senders.length">
      <li v-for="sender in senders" :key="`${sender.type}-${sender.id}`" class="control-sender">
        <span>{{ name(sender) }}</span>
        <BaseButton variant="secondary" size="sm" icon-left="undo" :disabled="busy" @click="withdraw(sender)">
          Take back<span class="sr-only">{{ ` from ${name(sender)}` }}</span>
        </BaseButton>
      </li>
    </ul>
    <p v-else-if="loaded">Nobody yet.</p>
    <BaseSelect id="video-sender" v-model="chosen" label="Person" :options="options" />
    <p v-if="loaded && !people.length" class="control-warning">
      There is nobody in a team yet. Add people under <RouterLink to="/users">Users</RouterLink>.
    </p>
    <p v-if="error" class="control-warning" role="alert">{{ error }}</p>
    <div class="control-actions">
      <BaseButton type="submit" icon-left="plus" :loading="busy" :disabled="!chosen">Give the right</BaseButton>
    </div>
  </form>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import BaseButton from "../BaseButton.vue";
import BaseSelect from "../BaseSelect.vue";
import { get } from "../../api/client";
import { endpoints } from "../../api/endpoints";
import { allowVideoSender, videoSenders, withdrawVideoSender, type VideoSender } from "../../api/videoControl";
import type { TeamMemberRecord, TeamRecord } from "../../types/api";
import { teamLabel } from "./video-labels";

const senders = ref<VideoSender[]>([]);
const people = ref<{ id: string; name: string }[]>([]);
const chosen = ref("");
const loaded = ref(false);
const busy = ref(false);
const error = ref("");

const name = ({ id }: VideoSender) => people.value.find((person) => person.id === id)?.name ?? id;
const options = computed(() => [
  { value: "", label: "Choose a person" },
  ...people.value.filter(({ id }) => !senders.value.some((sender) => sender.id === id))
    .map((person) => ({ value: person.id, label: person.name }))
]);

const attempt = async (action: () => Promise<void>) => {
  busy.value = true;
  error.value = "";
  try {
    await action();
    senders.value = await videoSenders();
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
  people.value = members.filter((member) => member.uid).map((member) => {
    const color = teams.find((team) => team.uid === member.team_uid)?.color;
    const person = member.callsign?.trim() || member.display_name || member.uid || "";
    return { id: member.uid ?? "", name: color ? `${person} · ${teamLabel(color)}` : person };
  });
  loaded.value = true;
}));
const allow = () => attempt(async () => {
  await allowVideoSender({ type: "team_member", id: chosen.value });
  chosen.value = "";
});
const withdraw = (sender: VideoSender) => attempt(() => withdrawVideoSender(sender));
</script>

<style scoped src="./VideoControl.css"></style>
