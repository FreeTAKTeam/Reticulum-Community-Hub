import { createRequire } from "node:module";
import type { Map as MapLibreMap, StyleSpecification } from "maplibre-gl";
import { createPinia, setActivePinia } from "pinia";
import postcss from "postcss";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useAppearanceStore } from "../src/stores/appearance";
import { keepOverlays, themeAddedLayers } from "../src/utils/map-day-mode";

const dayMode = createRequire(import.meta.url)("../postcss-day-mode.cjs");
const convert = (css: string) => postcss([dayMode]).process(css, { from: undefined }).css;
/** The value a rule's single declaration has by day. */
const day = (declaration: string, selector = ".a") =>
  /\[data-day\]\)[^{]*\{\s*[\w-]+:\s*([^;}]*)/.exec(convert(`${selector}{${declaration}}`))?.[1].trim();

describe("day colours", () => {
  it("keeps the night rule and adds the day one after it", () => {
    const css = convert(".a{color:#dffcff;margin:0}");
    expect(css.startsWith(".a{color:#dffcff;margin:0}")).toBe(true);
    expect(css).toContain(":where([data-day]) .a{");
  });

  it.each([
    ["color: #dffcff", "rgb(11 26 8 / 1)"],
    ["color: rgba(209, 251, 255, 0.62)", "rgb(46 59 42 / 1)"],
    ["color: #37f2ff", "rgb(36 89 26 / 1)"],
    ["color: #fecaca", "rgb(139 17 17 / 1)"],
    ["color: #071019", "rgb(255 255 255 / 1)"],
    ["background: rgba(4, 12, 22, 0.96)", "rgb(245 247 242 / 0.96)"],
    ["background: rgb(27 32 51 / var(--tw-bg-opacity, 1))", "rgb(255 255 255 / var(--tw-bg-opacity, 1))"],
    ["border: 1px solid rgba(55, 242, 255, 0.35)", "1px solid rgb(36 89 26 / 0.75)"],
    ["text-shadow: 0 0 8px #37f2ff", "none"],
    ["--x-rgb: 55 242 255", "36 89 26"]
  ])("maps %s", (declaration, expected) => { expect(day(declaration)).toBe(expected); });

  it("keeps a modal's backdrop dark", () => {
    expect(day("background: rgba(2, 8, 14, 0.72)", ".kill-confirm-backdrop")).toBe("rgb(11 26 8 / 0.504)");
  });

  it("leaves rules without colours, data URLs and animations alone", () => {
    for (const css of [
      ".a{margin:0}",
      ".a{background:url(\"data:image/svg+xml,%3Cpath fill='#00ffff'/%3E\")}",
      "@keyframes k{from{color:#37f2ff}}"
    ]) { expect(convert(css)).toBe(css); }
  });

  it("puts every selector, the root's included, and hand-written day rules under the choice", () => {
    expect(convert(":root,.a > .b{color:#37f2ff}")).toContain(":root:where([data-day]),:where([data-day]) .a > .b{");
    expect(convert("@media (prefers-color-scheme: light){.a{color:#fff}}")).toBe(":where([data-day]) .a{color:#fff}");
  });
});

describe("style choice", () => {
  const start = (systemLight: boolean) => {
    let change: ((event: { matches: boolean }) => void) | undefined;
    vi.stubGlobal("matchMedia", () => ({
      matches: systemLight, addEventListener: (_: string, listener: typeof change) => { change = listener; }
    }));
    setActivePinia(createPinia());
    return { store: useAppearanceStore(), setSystem: (matches: boolean) => change?.({ matches }) };
  };
  const shownDay = () => document.documentElement.hasAttribute("data-day");
  afterEach(() => { vi.unstubAllGlobals(); localStorage.clear(); });

  it("follows the system by default, and while it changes", () => {
    const { setSystem } = start(true);
    expect(shownDay()).toBe(true);
    setSystem(false);
    expect(shownDay()).toBe(false);
  });

  it("keeps a chosen style over the system, also after a restart, until told to follow it again", () => {
    const { store, setSystem } = start(false);
    store.setStyle("day");
    expect(shownDay()).toBe(true);
    setSystem(false);
    expect(shownDay()).toBe(true);
    const restarted = start(false).store;
    expect([restarted.style, shownDay()]).toEqual(["day", true]);
    restarted.setStyle("system");
    expect(shownDay()).toBe(false);
  });

  it("follows the system when the saved choice is unknown", () => {
    localStorage.setItem("rth-ui-style", '"sepia"');
    expect(start(true).store.style).toBe("system");
  });
});

describe("map day mode", () => {
  const base = (color: string): StyleSpecification => ({
    version: 8,
    sources: { tiles: { type: "vector", url: "x" } },
    layers: [{ id: "background", type: "background", paint: { "background-color": color } }]
  });

  it("carries RCH's layers over a basemap change and back in their own colours", () => {
    const added: StyleSpecification["layers"] = [];
    const map = { addLayer: (layer: StyleSpecification["layers"][number]) => { added.push(layer); } } as unknown as MapLibreMap;
    themeAddedLayers(map, () => false);
    map.addLayer({ id: "names", type: "symbol", source: "markers", paint: {
      "text-color": "#E7ECF5", "icon-color": ["coalesce", ["get", "color"], "#00b4ff"]
    } });
    const night = base("#000001");
    night.sources.markers = { type: "geojson", data: { type: "FeatureCollection", features: [] } };
    night.layers.push(...added);

    const light = keepOverlays(night, base("#fffffe"), true);
    expect(light.layers.map((layer) => layer.id)).toEqual(["background", "names"]);
    expect(light.sources).toHaveProperty("markers");
    expect(light.layers[0]).toMatchObject({ paint: { "background-color": "#fffffe" } });
    expect(light.layers[1]).toMatchObject({ paint: { "text-color": "#0B1A08", "icon-color": ["coalesce", ["get", "color"], "#24591A"] } });

    const dark = keepOverlays(light, base("#000001"), false);
    expect(dark.layers[1]).toMatchObject({ paint: added[0] && "paint" in added[0] ? added[0].paint : {} });
  });
});
