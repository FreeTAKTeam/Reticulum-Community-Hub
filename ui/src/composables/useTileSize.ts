import { onBeforeUnmount, onMounted, ref, watch, type Ref } from "vue";

const GAP = 10;
const RATIO = 16 / 9;
/** The bar below each picture, and the edge around the tile. */
const BAR = 50;
const PHONE_WIDTH = 640;
/** Space left free under the wall. */
const MARGIN = 12;
const MIN_HEIGHT = 240;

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

interface Parts {
  /** The element that fills the screen. */
  wall: Ref<HTMLElement | null>;
  /** The full width for the tiles, below whatever the page has above them. */
  stage: Ref<HTMLElement | null>;
  /** What has to stay in view under the tiles. */
  below: Ref<HTMLElement | null>;
}

/** Fits `count` tiles between what stands above and below them, so that nobody has to scroll. */
export const useTileSize = ({ wall, stage, below }: Parts, count: Ref<number>) => {
  const style = ref<Record<string, string>>({});
  let observer: ResizeObserver | undefined;

  const fit = () => {
    if (!wall.value || !stage.value) { return; }
    const scrolled = document.fullscreenElement === wall.value ? wall.value.scrollTop : window.scrollY;
    const above = stage.value.getBoundingClientRect().top + scrolled;
    const height = window.innerHeight - above - (below.value?.offsetHeight ?? 0) - MARGIN;
    const { columns, width } = largestTiles(count.value, stage.value.clientWidth, Math.max(MIN_HEIGHT, height));
    style.value = { "--tile": `${width}px`, maxWidth: `${columns * width + (columns - 1) * GAP + 1}px` };
  };

  watch([count, stage, below], fit, { flush: "post" });
  onMounted(() => {
    // Its height changes with every row that comes or goes.
    if (typeof ResizeObserver !== "undefined" && wall.value) {
      observer = new ResizeObserver(fit);
      observer.observe(wall.value);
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
