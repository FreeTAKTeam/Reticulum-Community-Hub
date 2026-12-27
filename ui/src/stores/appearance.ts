import { computed, ref, watch } from "vue";
import { defineStore } from "pinia";
import { loadJson, saveJson } from "../utils/storage";

export type AppearanceStyle = "system" | "day" | "night";

const STORAGE_KEY = "rth-ui-style";

/** Day or Night, as chosen on this device or, by default, as the operating system is set. */
export const useAppearanceStore = defineStore("appearance", () => {
  const stored = loadJson<unknown>(STORAGE_KEY, "system");
  const style = ref<AppearanceStyle>(stored === "day" || stored === "night" ? stored : "system");
  // jsdom has no matchMedia.
  const systemQuery = window.matchMedia?.("(prefers-color-scheme: light)");
  const systemDay = ref(systemQuery?.matches ?? false);
  systemQuery?.addEventListener("change", (event) => { systemDay.value = event.matches; });

  const isDay = computed(() => (style.value === "system" ? systemDay.value : style.value === "day"));
  // The day rules postcss-day-mode.cjs generates apply under this attribute.
  watch(isDay, (day) => { document.documentElement.toggleAttribute("data-day", day); }, { immediate: true, flush: "sync" });

  const setStyle = (value: AppearanceStyle) => {
    style.value = value;
    saveJson(STORAGE_KEY, value);
  };

  return { style, isDay, setStyle };
});
