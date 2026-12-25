import { beforeEach, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { useNavStore } from "./nav";

const KEY = "rth-ui-nav";
let small = false;
let changed: () => void = () => undefined;
const resize = (toSmall: boolean) => { small = toSmall; changed(); };
const open = (toSmall: boolean, saved?: object) => {
  small = toSmall;
  if (saved) { localStorage.setItem(KEY, JSON.stringify(saved)); }
  return useNavStore();
};

beforeEach(() => {
  localStorage.clear();
  setActivePinia(createPinia());
  vi.stubGlobal("matchMedia", () => ({
    get matches() { return small; },
    addEventListener: (_: string, listener: () => void) => { changed = listener; },
    removeEventListener: () => undefined
  }));
});

it("starts open on a wide screen and saves what the user chooses there", () => {
  const nav = open(false);
  expect([nav.isCollapsed, nav.isPinned]).toEqual([false, true]);
  nav.collapseIfUnpinned();
  expect(nav.isCollapsed).toBe(false);
  nav.toggleCollapsed();
  expect(JSON.parse(localStorage.getItem(KEY) ?? "")).toEqual({ collapsed: true, pinned: false });
});

it("starts closed on a small screen, also when it is pinned, and closes after a page is picked", () => {
  const nav = open(true, { collapsed: false, pinned: true });
  expect(nav.isCollapsed).toBe(true);
  nav.toggleCollapsed();
  expect([nav.isCollapsed, nav.isOverlayOpen]).toEqual([false, true]);
  nav.collapseIfUnpinned();
  expect([nav.isCollapsed, nav.isOverlayOpen]).toEqual([true, false]);
  expect(JSON.parse(localStorage.getItem(KEY) ?? "")).toEqual({ collapsed: false, pinned: true });
});

it.each([
  { collapsed: false, pinned: true },
  { collapsed: false, pinned: false },
  { collapsed: true, pinned: false }
])("returns to the saved choice $collapsed/$pinned when the screen gets wide", (saved) => {
  const nav = open(false, saved);
  resize(true);
  expect(nav.isCollapsed).toBe(true);
  nav.toggleCollapsed();
  resize(false);
  expect({ collapsed: nav.isCollapsed, pinned: nav.isPinned }).toEqual(saved);
  expect(nav.isOverlayOpen).toBe(false);
  resize(true);
  expect(nav.isCollapsed).toBe(true);
});
