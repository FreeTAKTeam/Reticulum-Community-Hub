const MARKER_UI_ICON_COLOR_FALLBACK = "#74f7ff";
const HEX_COLOR = /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i;

export const buildMarkerIconUrl = (iconRoot: string, symbolSet: string, symbolId: string): string =>
  `${iconRoot}icons/${symbolSet}/${symbolId}.svg`;

export const svgToDataUrl = (svg: string): string => `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;

export const normalizeIconColor = (value?: string): string =>
  value && HEX_COLOR.test(value) ? value : MARKER_UI_ICON_COLOR_FALLBACK;

export const svgToUiIconDataUrl = (svg: string, color?: string): string => {
  const resolvedColor = normalizeIconColor(color);
  const tintedSvg = svg.replace(/<svg\b([^>]*)>/i, (_match, attrs: string) => {
    if (/\sfill\s*=\s*"[^"]*"/i.test(attrs)) {
      return `<svg${attrs.replace(/\sfill\s*=\s*"[^"]*"/i, ` fill="${resolvedColor}"`)}>`;
    }
    return `<svg${attrs} fill="${resolvedColor}">`;
  });
  return svgToDataUrl(tintedSvg);
};

export const rasterizeSvgOrImage = async (url: string, rasterSize: number): Promise<ImageData> => {
  const image = new Image();
  image.crossOrigin = "anonymous";
  const loadPromise = new Promise<HTMLImageElement>((resolve, reject) => {
    image.onload = () => resolve(image);
    image.onerror = (error) => reject(error);
  });
  image.src = url;
  await loadPromise;
  // Fit the source into a fixed square so the on-map size does not depend on the
  // SVG's intrinsic size, which MDI icons leave to the browser.
  const sourceWidth = image.naturalWidth || image.width || rasterSize;
  const sourceHeight = image.naturalHeight || image.height || rasterSize;
  const fit = rasterSize / Math.max(sourceWidth, sourceHeight);
  const width = sourceWidth * fit;
  const height = sourceHeight * fit;
  const canvas = document.createElement("canvas");
  canvas.width = rasterSize;
  canvas.height = rasterSize;
  const context = canvas.getContext("2d");
  if (!context) {
    throw new Error("Unable to create canvas context for marker icon.");
  }
  context.clearRect(0, 0, rasterSize, rasterSize);
  context.drawImage(image, (rasterSize - width) / 2, (rasterSize - height) / 2, width, height);
  return context.getImageData(0, 0, rasterSize, rasterSize);
};
