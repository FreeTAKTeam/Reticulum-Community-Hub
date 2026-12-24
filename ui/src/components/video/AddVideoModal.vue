<template>
  <BaseModal open :title="access ? `${form.name} is ready to send` : 'Add a video'" @close="emit('close')">
    <div v-if="access" class="control-form">
      <p class="control-warning">The hub shows this only now. Copy it before you close.</p>
      <template v-if="access.url">
        <BaseInput id="video-access-url" label="Address for the device" readonly :model-value="access.url" />
      </template>
      <template v-else>
        <BaseInput id="video-access-path" label="Path" readonly :model-value="access.path" />
        <BaseInput id="video-access-user" label="User" readonly :model-value="access.user" />
        <BaseInput id="video-access-key" label="Password" readonly :model-value="access.key" />
        <p class="control-help">Enter a publish address under Video server to get one complete address here.</p>
      </template>
      <p class="control-help">
        The video starts when the device sends to this address over RTMP. Whoever has the address can send as this device.
      </p>
      <div class="control-actions">
        <BaseButton v-if="canCopy && access.url" icon-left="link" @click="copy">{{ copied ? "Copied" : "Copy address" }}</BaseButton>
        <BaseButton variant="secondary" @click="emit('close')">Done</BaseButton>
      </div>
    </div>

    <form v-else class="control-form" @submit.prevent="add">
      <BaseInput id="video-name" v-model="form.name" label="Name" hint="Up to 24 letters, such as Drone 1" required />
      <BaseSelect id="video-team" v-model="form.teamUid" label="Team that hears of it" required :options="teamOptions" />
      <p v-if="loaded && !teams.length" class="control-warning">
        There is no team yet. Create one under <RouterLink to="/users">Users</RouterLink>, Teams: the hub tells it when the video starts.
      </p>
      <BaseSelect id="video-device" v-model="form.device" label="Device" :options="[{ value: '', label: 'Not given' }, ...DEVICE_OPTIONS]" />
      <BaseSelect id="video-operator" v-model="form.operatorUid" label="Operator" :options="operatorOptions" />
      <p v-if="error" class="control-warning" role="alert">{{ error }}</p>
      <div class="control-actions">
        <BaseButton type="submit" icon-left="plus" :loading="saving" :disabled="!form.name.trim() || !form.teamUid">Add video</BaseButton>
        <BaseButton variant="secondary" @click="emit('close')">Cancel</BaseButton>
      </div>
    </form>
  </BaseModal>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref } from "vue";
import BaseButton from "../BaseButton.vue";
import BaseInput from "../BaseInput.vue";
import BaseModal from "../BaseModal.vue";
import BaseSelect from "../BaseSelect.vue";
import { get } from "../../api/client";
import { endpoints } from "../../api/endpoints";
import { addVideo, type PublishAccess } from "../../api/videoControl";
import type { TeamMemberRecord, TeamRecord } from "../../types/api";
import { DEVICE_OPTIONS, teamLabel } from "./video-labels";

const emit = defineEmits<{ (event: "added"): void; (event: "close"): void }>();

const form = reactive({ name: "", teamUid: "", device: "", operatorUid: "" });
const teams = ref<TeamRecord[]>([]);
const members = ref<TeamMemberRecord[]>([]);
const access = ref<PublishAccess | null>(null);
const loaded = ref(false);
const saving = ref(false);
const error = ref("");
const copied = ref(false);
// The browser allows it only over HTTPS and on the hub's own machine.
const canCopy = Boolean(navigator.clipboard);

const teamOptions = computed(() => [
  { value: "", label: "Choose a team" },
  ...teams.value.filter((team) => team.uid && team.color).map((team) => ({ value: team.uid ?? "", label: teamLabel(team.color ?? "") }))
]);
const operatorOptions = computed(() => [
  { value: "", label: "Not given" },
  ...members.value.filter((member) => member.uid).map((member) => ({
    value: member.uid ?? "", label: member.callsign?.trim() || member.display_name || member.uid || ""
  }))
]);

const message = (failure: unknown) => failure instanceof Error ? failure.message : "The hub does not answer.";
onMounted(async () => {
  try {
    [teams.value, members.value] = await Promise.all([
      get<TeamRecord[]>(endpoints.r3aktTeams), get<TeamMemberRecord[]>(endpoints.r3aktTeamMembers)
    ]);
    loaded.value = true;
  } catch (failure) {
    error.value = message(failure);
  }
});

const add = async () => {
  saving.value = true;
  error.value = "";
  form.name = form.name.trim();
  try {
    access.value = await addVideo({
      name: form.name, teamUid: form.teamUid, device: form.device || null, operatorUid: form.operatorUid || null
    });
    emit("added");
  } catch (failure) {
    error.value = message(failure);
  } finally {
    saving.value = false;
  }
};
const copy = async () => {
  try {
    await navigator.clipboard.writeText(access.value?.url ?? "");
    copied.value = true;
  } catch (failure) {
    error.value = message(failure);
  }
};
</script>

<style scoped src="./VideoControl.css"></style>
