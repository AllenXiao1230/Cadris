import { readFileSync } from "node:fs";

const css = readFileSync(new URL("../src/styles/App.css", import.meta.url), "utf8");
const themes = [
  ["midnight", /:root\s*\{([\s\S]*?)\n\}/],
  ["graphite", /(?::root\[data-theme="graphite"\],\s*)?\.app\[data-theme="graphite"\]\s*\{([^}]*)\}/],
  ["warm", /(?::root\[data-theme="warm"\],\s*)?\.app\[data-theme="warm"\]\s*\{([^}]*)\}/],
  ["ocean", /(?::root\[data-theme="ocean"\],\s*)?\.app\[data-theme="ocean"\]\s*\{([^}]*)\}/],
  ["plum", /(?::root\[data-theme="plum"\],\s*)?\.app\[data-theme="plum"\]\s*\{([^}]*)\}/],
  ["amber", /(?::root\[data-theme="amber"\],\s*)?\.app\[data-theme="amber"\]\s*\{([^}]*)\}/],
  ["slate", /(?::root\[data-theme="slate"\],\s*)?\.app\[data-theme="slate"\]\s*\{([^}]*)\}/],
  ["black", /\[data-swatch="black"\],\s*(?::root\[data-theme="black"\],\s*)?\.app\[data-theme="black"\]\s*\{([^}]*)\}/],
];

function readTokens(block) {
  return Object.fromEntries([...block.matchAll(/--([\w-]+):\s*(#[0-9a-fA-F]{6})/g)].map(([, key, color]) => [key, color]));
}

function luminance(hex) {
  const channels = [0, 2, 4].map((offset) => Number.parseInt(hex.slice(1 + offset, 3 + offset), 16) / 255).map((value) => value <= .03928 ? value / 12.92 : ((value + .055) / 1.055) ** 2.4);
  return .2126 * channels[0] + .7152 * channels[1] + .0722 * channels[2];
}

function contrast(left, right) {
  const [light, dark] = [luminance(left), luminance(right)].sort((a, b) => b - a);
  return (light + .05) / (dark + .05);
}

const root = readTokens(themes[0][1].exec(css)?.[1] ?? "");
let failed = false;
for (const [name, pattern] of themes) {
  const tokens = { ...root, ...readTokens(pattern.exec(css)?.[1] ?? "") };
  for (const [foreground, background] of [
    ["ink", "app-background"],
    ["muted", "app-background"],
    ["quiet", "app-background"],
    ["accent", "app-background"],
    ["success", "app-background"],
    ["warning", "app-background"],
    ["on-accent", "accent"],
    ["on-danger", "danger"],
  ]) {
    const ratio = contrast(tokens[foreground], tokens[background]);
    if (ratio < 4.5) { console.error(`${name}: ${foreground} / ${background} is ${ratio.toFixed(2)}:1`); failed = true; }
    else console.log(`${name}: ${foreground} / ${background} is ${ratio.toFixed(2)}:1`);
  }
}
const withoutThemeDeclarations = themes.reduce((output, [, pattern]) => output.replace(pattern, ""), css);
const hardcodedColors = [
  ...withoutThemeDeclarations.matchAll(
    /#[0-9a-fA-F]{3,8}\b|(?<![-\w])(?:black|white|transparent)(?![-\w])|\b(?:rgba?|hsla?|oklch)\s*\(/gi,
  ),
].map((match) => match[0]);
if (hardcodedColors.length) {
  console.error(`Theme tokens must own every color literal outside their declarations: ${hardcodedColors.join(", ")}`);
  failed = true;
}
const definedVars = new Set([...css.matchAll(/(--[\w-]+)\s*:/g)].map((match) => match[1]));
const undefinedVars = [...new Set([...css.matchAll(/var\((--[\w-]+)\)/g)].map((match) => match[1]).filter((name) => !definedVars.has(name)))];
if (undefinedVars.length) {
  console.error(`Undefined CSS custom properties referenced: ${undefinedVars.join(", ")}`);
  failed = true;
}
if (failed) process.exitCode = 1;
