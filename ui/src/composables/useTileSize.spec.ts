import { expect, it, vi } from "vitest";
import { createApp, defineComponent, h, nextTick, ref } from "vue";
import { largestTiles, useTileSize } from "./useTileSize";

it("fills a wide panel with one to nine videos", () => {
  const panel = (count: number) => largestTiles(count, 1500, 780);
  expect(panel(1)).toEqual({ columns: 1, width: 1297 });
  expect(panel(2)).toEqual({ columns: 2, width: 745 });
  expect(panel(3)).toEqual({ columns: 2, width: 595 });
  expect(panel(4)).toEqual({ columns: 2, width: 595 });
  expect(panel(5)).toEqual({ columns: 3, width: 493 });
  expect(panel(9)).toEqual({ columns: 3, width: 361 });
});

it("stacks the videos on a phone and beside a tall window", () => {
  expect(largestTiles(3, 380, 500)).toEqual({ columns: 1, width: 380 });
  expect(largestTiles(2, 900, 1400)).toEqual({ columns: 1, width: 900 });
});

it("puts two videos side by side unless a stack is clearly larger", () => {
  // The wall in a 1600x1000 window, with RCH's menu open and closed, and with and without the list below it.
  expect(largestTiles(2, 1216, 792)).toEqual({ columns: 2, width: 603 });
  expect(largestTiles(2, 1216, 830)).toEqual({ columns: 2, width: 603 });
  expect(largestTiles(2, 1392, 792)).toEqual({ columns: 2, width: 691 });
  // Beside the closed menu of a window 412 wide.
  expect(largestTiles(2, 248, 700)).toEqual({ columns: 1, width: 248 });
});

it("keeps the largest size for three to nine videos", () => {
  const widths = (width: number, height: number) =>
    [3, 4, 5, 6, 7, 8, 9].map((count) => largestTiles(count, width, height).width);
  expect(widths(1216, 792)).toEqual([603, 603, 398, 398, 368, 368, 368]);
  expect(widths(1392, 792)).toEqual([606, 606, 457, 457, 368, 368, 368]);
});

it("leaves room for what stands above and below the videos", async () => {
  vi.stubGlobal("innerHeight", 1000);
  const element = (sizes: object) => Object.assign(document.createElement("div"), sizes);
  const stage = element({ getBoundingClientRect: () => ({ top: 160 }) as DOMRect });
  Object.defineProperty(stage, "clientWidth", { value: 1216 });
  const list = document.createElement("footer");
  Object.defineProperty(list, "offsetHeight", { value: 36 });
  const below = ref<HTMLElement | null>(list);
  const count = ref(3);
  let tile = () => "";
  const app = createApp(defineComponent({
    setup() {
      const style = useTileSize({ wall: ref(element({})), stage: ref(stage), below }, count);
      tile = () => style.value["--tile"];
      return () => h("i");
    }
  }));
  app.mount(document.createElement("div"));
  // 1000 - 160 above - 36 below - 12 free
  expect(tile()).toBe(`${largestTiles(3, 1216, 792).width}px`);
  count.value = 1;
  below.value = null;
  await nextTick();
  expect(tile()).toBe("1216px");
  app.unmount();
  vi.unstubAllGlobals();
});
