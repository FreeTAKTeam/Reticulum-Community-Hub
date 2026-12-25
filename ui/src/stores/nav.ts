import { computed, onScopeDispose, ref } from "vue";
import { defineStore } from "pinia";
import { loadJson } from "../utils/storage";
import { saveJson } from "../utils/storage";

interface NavPreferences {
  collapsed: boolean;
  pinned: boolean;
}

const STORAGE_KEY = "rth-ui-nav";
/** The width below which the shared page styles stack their panels. */
const SMALL_SCREEN = "(max-width: 720px)";

export const useNavStore = defineStore("nav", () => {
  const stored = loadJson<NavPreferences>(STORAGE_KEY, {
    collapsed: false,
    pinned: true
  });

  /** The saved choice, which only a wide screen follows and changes. */
  const collapsed = ref<boolean>(stored.collapsed ?? false);
  const isPinned = ref<boolean>(stored.pinned ?? true);
  /** On a small screen the menu opens over the page, until a page is picked. */
  const isSmallScreen = ref(false);
  const isOverlayOpen = ref(false);
  const isCollapsed = computed(() => isSmallScreen.value ? !isOverlayOpen.value : collapsed.value);

  if (isPinned.value && collapsed.value) {
    collapsed.value = false;
  }

  const persist = () => {
    saveJson(STORAGE_KEY, {
      collapsed: collapsed.value,
      pinned: isPinned.value
    });
  };

  const setCollapsed = (value: boolean) => {
    if (isSmallScreen.value) {
      isOverlayOpen.value = !value;
      return;
    }
    collapsed.value = value;
    if (value) {
      isPinned.value = false;
    }
    persist();
  };

  const setPinned = (value: boolean) => {
    isPinned.value = value;
    if (value) {
      collapsed.value = false;
    }
    persist();
  };

  const toggleCollapsed = () => {
    setCollapsed(!isCollapsed.value);
  };

  const togglePinned = () => {
    setPinned(!isPinned.value);
  };

  /** After a page is picked. A pinned menu stays open, but only where there is room for it. */
  const collapseIfUnpinned = () => {
    if (isSmallScreen.value || !isPinned.value) {
      setCollapsed(true);
    }
  };

  const screen = window.matchMedia?.(SMALL_SCREEN);
  if (screen) {
    const follow = () => {
      isOverlayOpen.value = false;
      isSmallScreen.value = screen.matches;
    };
    follow();
    screen.addEventListener("change", follow);
    onScopeDispose(() => { screen.removeEventListener("change", follow); });
  }

  return {
    isCollapsed,
    isPinned,
    isSmallScreen,
    isOverlayOpen,
    setCollapsed,
    setPinned,
    toggleCollapsed,
    togglePinned,
    collapseIfUnpinned
  };
});
