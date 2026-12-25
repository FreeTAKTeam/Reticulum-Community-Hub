<template>
  <form class="control-form cui-panel" aria-label="Video server" @submit.prevent="save">
    <h3>Video server</h3>
    <p class="control-help">The addresses of MediaMTX. They work as soon as you save, without a restart.</p>
    <BaseInput
      v-for="{ name, label, hint } in FIELDS"
      :id="`video-${name}`"
      :key="name"
      v-model="settings[name]"
      :label="label"
      :hint="fixed.includes(name) ? 'Set on the hub\'s machine by an environment variable' : hint"
      :disabled="!loaded || fixed.includes(name)"
      :required="name === 'apiUrl'"
      @update:model-value="result = null"
    />
    <p v-if="liveCount && changesServer" class="control-warning">Saving a new API address ends the live videos.</p>
    <div v-if="result" role="status">
      <p v-if="!result.problems.length" class="control-good">MediaMTX {{ result.version }} answers and is set up for this hub.</p>
      <ul v-else class="control-warning">
        <li v-for="problem in result.problems" :key="problem">{{ problem }}</li>
      </ul>
    </div>
    <p v-if="error" class="control-warning" role="alert">{{ error }}</p>
    <div class="control-actions">
      <BaseButton variant="secondary" icon-left="link" :loading="busy === 'test'" :disabled="blocked" @click="test">Test</BaseButton>
      <BaseButton type="submit" icon-left="save" :loading="busy === 'save'" :disabled="blocked || !canSave">Save</BaseButton>
    </div>
    <p v-if="loaded && !canSave" class="control-help">This hub runs without a configuration file, so it can't save.</p>
  </form>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref } from "vue";
import BaseButton from "../BaseButton.vue";
import BaseInput from "../BaseInput.vue";
import {
  saveVideoServer, testVideoServer, videoServer, type VideoServer, type VideoServerSettings, type VideoServerTest
} from "../../api/videoControl";
import { useToastStore } from "../../stores/toasts";

const FIELDS: { name: keyof VideoServerSettings; label: string; hint: string }[] = [
  { name: "apiUrl", label: "API address", hint: "http://127.0.0.1:9997 on the hub's machine, https on another one" },
  { name: "webrtcUrl", label: "WebRTC address", hint: "http://127.0.0.1:8889. Without it nobody can watch in RCH" },
  { name: "publishUrl", label: "Publish address", hint: "The address that devices reach, such as rtmp://video.example.org:1935" }
];

defineProps<{ liveCount: number }>();
const emit = defineEmits<{ (event: "saved"): void }>();
const toasts = useToastStore();

const settings = reactive<VideoServerSettings>({ apiUrl: "", webrtcUrl: "", publishUrl: "" });
const saved = ref("");
const fixed = ref<string[]>([]);
const canSave = ref(false);
const loaded = ref(false);
const busy = ref<"" | "test" | "save">("");
const result = ref<VideoServerTest | null>(null);
const error = ref("");

const changesServer = computed(() => loaded.value && settings.apiUrl.trim() !== saved.value);
const blocked = computed(() => !loaded.value || busy.value !== "" || !settings.apiUrl.trim());

const show = (server: VideoServer) => {
  Object.assign(settings, server.settings);
  saved.value = server.settings.apiUrl;
  fixed.value = server.fixed;
  canSave.value = server.canSave;
  loaded.value = true;
};
const attempt = async (kind: "" | "test" | "save", action: () => Promise<void>) => {
  busy.value = kind;
  error.value = "";
  try {
    await action();
  } catch (failure) {
    error.value = failure instanceof Error ? failure.message : "The hub does not answer.";
  }
  busy.value = "";
};
onMounted(() => attempt("", async () => { show(await videoServer()); }));
const test = () => attempt("test", async () => { result.value = await testVideoServer({ ...settings }); });
const save = () => attempt("save", async () => {
  show(await saveVideoServer({ ...settings }));
  toasts.push("The hub uses this video server now", "success");
  emit("saved");
});
</script>

<style scoped src="./VideoControl.css"></style>
