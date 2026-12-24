import { expect, it } from "vitest";
import { largestTiles } from "./useTileSize";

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
