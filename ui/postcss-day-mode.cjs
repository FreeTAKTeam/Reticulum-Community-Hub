/**
 * Day mode: the UI's CSS is written in its dark colours, and this adds, after every rule that
 * holds one, the same rule in Dionysus' R3AKT light palette under `<html data-day>`, which
 * stores/appearance.ts sets from the operator's choice or the operating system.
 *
 * To override a colour this gets wrong, write a `@media (prefers-color-scheme: light)` block: it
 * is put under `data-day` too, so it follows the choice. The palette is `ThemeId::R3akt` in
 * DigitalRust's dionysus-theme crate.
 */
const DAY = {
  surface: "#F5F7F2",
  raised: "#FFFFFF",
  foreground: "#0B1A08",
  muted: "#2E3B2A",
  accent: "#24591A",
  divider: "#75867C",
  success: "#14532D",
  warning: "#713F12",
  failure: "#8B1111",
  pending: "#123C8C"
};

const COLOR = /url\((?:"[^"]*"|'[^']*'|[^)]*)\)|#[0-9a-f]{3,8}\b|rgba?\((?:[^()]|\([^()]*\))*\)|(?<![\w-])(?:white|black)(?![\w-])/gi;
const TRIPLET = /^\s*(\d{1,3})[\s,]+(\d{1,3})[\s,]+(\d{1,3})\s*$/;

const hexToRgb = (hex) => {
  const digits = hex.slice(1);
  const full = digits.length < 6 ? [...digits].map((digit) => digit + digit).join("") : digits;
  return [0, 2, 4, 6].map((at) => (at < full.length ? parseInt(full.slice(at, at + 2), 16) : 255));
};

/** `[r, g, b, alpha]`, alpha staying text when it is a `var()`; null for what is not a literal colour. */
const parse = (text) => {
  if (/^white$/i.test(text)) { return [255, 255, 255, 1]; }
  if (/^black$/i.test(text)) { return [0, 0, 0, 1]; }
  if (text.startsWith("#")) {
    const [r, g, b, a] = hexToRgb(text);
    return [r, g, b, a / 255];
  }
  const match = /^rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)\s*(?:[,/]\s*(.+?)\s*)?\)$/i.exec(text);
  if (!match) { return null; }
  const alpha = match[4] ?? "1";
  const number = alpha.endsWith("%") ? parseFloat(alpha) / 100 : Number(alpha);
  return [+match[1], +match[2], +match[3], Number.isNaN(number) ? alpha : number];
};

const paint = (hex, alpha) =>
  `rgb(${hexToRgb(hex).slice(0, 3).join(" ")} / ${typeof alpha === "number" ? +Math.min(1, alpha).toFixed(3) : alpha})`;

const scale = (alpha, change) => (typeof alpha === "number" ? change(alpha) : alpha);

/** What a declaration paints: text, a fill behind it, an edge, or a shadow. */
const roleOf = (prop) => {
  if (/shadow|glow|^filter$|^backdrop-filter$/.test(prop)) { return "shadow"; }
  if (/border|outline|stroke|divide|scrollbar-color/.test(prop)) { return "edge"; }
  if (/^(color|fill|caret-color|-webkit-text-fill-color)$|^--.*(text|muted|label)$/.test(prop)) { return "text"; }
  if (/^--/.test(prop) && !/bg|background|panel|track|corner|soft/.test(prop)) { return "tone"; }
  return "fill";
};

/** The token for a bright or saturated colour, by hue; null when it is a grey, white or pale cyan. */
const toneOf = (r, g, b) => {
  const max = Math.max(r, g, b);
  const spread = max - Math.min(r, g, b);
  if (spread < 24) { return null; }
  let hue = max === r ? ((g - b) / spread) % 6 : max === g ? (b - r) / spread + 2 : (r - g) / spread + 4;
  hue = (hue * 60 + 360) % 360;
  if (hue < 18 || hue >= 315) { return DAY.failure; }
  if (hue < 68) { return DAY.warning; }
  if (hue < 172) { return DAY.success; }
  if (hue >= 240) { return DAY.pending; }
  // Pale cyans are the dark theme's text and blue-greys its captions, not accents.
  return Math.min(r, g, b) > 150 || spread / max < 0.45 ? null : DAY.accent;
};

const dayColor = (text, prop, scrim) => {
  const color = parse(text);
  if (!color) { return text; }
  const [r, g, b, alpha] = color;
  // SVG `fill` is a glyph's colour when solid and an area's when translucent.
  const role = prop === "fill" && alpha < 0.6 ? "fill" : roleOf(prop);
  const max = Math.max(r, g, b);
  const tone = toneOf(r, g, b);
  if (role === "shadow") {
    return tone && max > 110 ? paint(tone, scale(alpha, (a) => a * 0.3)) : paint(DAY.foreground, scale(alpha, (a) => a * 0.1));
  }
  if (max <= 125) {
    if (scrim) { return paint(DAY.foreground, scale(alpha, (a) => a * 0.7)); }
    if (role === "edge") { return paint(DAY.divider, scale(alpha, (a) => a * 0.6)); }
    // Dark ink on a bright fill, which is a dark fill by day.
    if (role === "text") { return paint(DAY.raised, alpha); }
    if (tone && tone !== DAY.accent && max > 60) { return paint(tone, scale(alpha, (a) => a * 0.14)); }
    return paint(max <= 32 ? DAY.surface : DAY.raised, alpha);
  }
  if (role === "text") {
    // Faded text is only faded by its colour by day: 7:1 is the palette's floor.
    return tone ? paint(tone, scale(alpha, () => 1)) : paint(max > 215 && !(alpha < 0.85) ? DAY.foreground : DAY.muted, scale(alpha, () => 1));
  }
  if (role === "tone") { return paint(tone ?? (max > 215 ? DAY.foreground : DAY.muted), alpha); }
  if (role === "edge") {
    return paint(tone ?? DAY.divider, scale(alpha, (a) => (a < 0.3 ? a * 1.3 : a + 0.4)));
  }
  // A translucent fill keeps dark text readable on it; a solid one carries white text.
  return paint(tone ?? DAY.muted, scale(alpha, (a) => (a < 0.6 ? a * 0.4 : a)));
};

const dayValue = (decl, scrim) => {
  const triplet = decl.prop.startsWith("--") && TRIPLET.exec(decl.value);
  if (triplet) {
    const mapped = parse(dayColor(`rgb(${triplet.slice(1, 4).join(" ")})`, /background/i.test(decl.prop) ? "background" : "--tone", false));
    return mapped.slice(0, 3).join(" ");
  }
  if (decl.prop === "text-shadow") { return "none"; }
  if (/mask/.test(decl.prop)) { return decl.value; }
  return decl.value.replace(COLOR, (text) => dayColor(text, decl.prop, scrim));
};

/** The selector under `<html data-day>`; `:where` leaves its specificity as it was. */
const daySelector = (selector) =>
  selector.startsWith(":root") ? `:root:where([data-day])${selector.slice(5)}` : `:where([data-day]) ${selector}`;

const underDay = (rule) => {
  rule.selectors = rule.selectors.map(daySelector);
  return rule;
};

const plugin = () => ({
  postcssPlugin: "rch-day-mode",
  OnceExit(root) {
    const handWritten = [];
    root.walkAtRules("media", (media) => {
      if (/^\(prefers-color-scheme:\s*light\)$/.test(media.params)) { handWritten.push(media); }
    });
    const targets = [];
    root.walkRules((rule) => {
      // shortcut: colours inside @keyframes stay as written, use a CSS variable there.
      const inKeyframes = rule.parent.type === "atrule" && /keyframes$/i.test(rule.parent.name);
      if (!inKeyframes && !handWritten.includes(rule.parent) && !/node_modules/.test(rule.source?.input.file ?? "")) { targets.push(rule); }
    });
    for (const rule of targets) {
      const day = rule.clone();
      const scrim = /backdrop|overlay|scrim|bg-black/.test(rule.selector);
      let changed = false;
      day.walkDecls((decl) => {
        const value = dayValue(decl, scrim);
        if (value !== decl.value) { decl.value = value; changed = true; }
      });
      if (changed) { rule.after(underDay(day)); }
    }
    for (const media of handWritten) {
      media.each(underDay);
      media.replaceWith(media.nodes);
    }
  }
});
plugin.postcss = true;

module.exports = plugin;
