import { onBeforeUnmount, onMounted, ref, watch, type Ref } from "vue";

const GAP = 10;
const RATIO = 16 / 9;
/** The bar below each picture, and the edge around the tile. */
const BAR = 50;
const PHONE_WIDTH = 640;
/** Room for the page's own header and the wall's controls. */
const ABOVE = 242;
const ABOVE_IN_FULL_SCREEN = 80;

export interface TileSize { columns: number; width: number }

/** The columns with which `count` equal tiles, each a 16:9 picture over its bar, get as large as the space allows. */
export const largestTiles = (count: number, width: number, height: number): TileSize => {
  if (width < PHONE_WIDTH) { return { columns: 1, width: Math.floor(width) }; }
  let best: TileSize = { columns: 1, width: 0 };
  for (let columns = 1; columns <= Math.max(1, count); columns += 1) {
    const rows = Math.ceil(count / columns) || 1;
    const tile = Math.floor(Math.min(
      (width - (columns - 1) * GAP) / columns,
      ((height - (rows - 1) * GAP) / rows - BAR) * RATIO
    ));
    if (tile > best.width) { best = { columns, width: tile }; }
  }
  return best;
};

/** Fits `count` tiles into the element and the window, so that nobody has to scroll. */
export const useTileSize = (element: Ref<HTMLElement | null>, count: Ref<number>) => {
  const style = ref<Record<string, string>>({});
  let observer: ResizeObserver | undefined;

  const fit = () => {
    if (!element.value) { return; }
    const above = document.fullscreenElement === element.value ? ABOVE_IN_FULL_SCREEN : ABOVE;
    const { columns, width } = largestTiles(
      count.value, element.value.clientWidth, Math.max(240, window.innerHeight - above)
    );
    style.value = { "--tile": `${width}px`, maxWidth: `${columns * width + (columns - 1) * GAP + 1}px` };
  };

  watch(count, fit);
  onMounted(() => {
    if (typeof ResizeObserver !== "undefined" && element.value) {
      observer = new ResizeObserver(fit);
      observer.observe(element.value);
    }
    window.addEventListener("resize", fit);
    document.addEventListener("fullscreenchange", fit);
    fit();
  });
  onBeforeUnmount(() => {
    observer?.disconnect();
    window.removeEventListener("resize", fit);
    document.removeEventListener("fullscreenchange", fit);
  });
  return style;
};
