import type { GlassOptics } from "../components/liquid-glass/glass-layer";

/**
 * Shared dark-mode Liquid Glass optics calibrated for Cadris's photo-culling workspace.
 * Keeps rim refraction crisp while preserving legibility over high-contrast photography.
 */
export const GLASS_CONTROL_GROUP_OPTICS: GlassOptics = {
  bendMode: "bezel",
  bendDepth: 0.34,
  refraction: 1.85,
  dispersion: 0.32,
  rimShine: 0.72,
  saturation: 1.35,
  frostMix: 0.92,
  frostEdge: 0.72,
  light: 0.85,
  cursorLight: false,
  shadow: 0.55,
  dark: {
    tintColor: "#141a24",
    tint: 0.54,
    borderColor: "#ffffff",
    borderAlpha: 0.24,
    outlineColor: "#000000",
    outlineAlpha: 0.28,
  },
};

export const GLASS_FOCAL_GROUP_OPTICS: GlassOptics = {
  ...GLASS_CONTROL_GROUP_OPTICS,
  refraction: 2.0,
  dispersion: 0.38,
  rimShine: 0.84,
  saturation: 1.4,
  cursorLight: true,
  dark: {
    tintColor: "#121822",
    tint: 0.62,
    borderColor: "#ffffff",
    borderAlpha: 0.3,
    outlineColor: "#000000",
    outlineAlpha: 0.32,
  },
};

export const GLASS_LIVE_OVERLAY_OPTICS: GlassOptics = {
  bendMode: "bezel",
  bendDepth: 0.38,
  refraction: 2.1,
  dispersion: 0.42,
  rimShine: 0.82,
  saturation: 1.45,
  frostMix: 0.86,
  frostEdge: 0.6,
  light: 0.9,
  cursorLight: false,
  shadow: 0.65,
  dark: {
    tintColor: "#101620",
    tint: 0.52,
    borderColor: "#ffffff",
    borderAlpha: 0.28,
    outlineColor: "#000000",
    outlineAlpha: 0.3,
  },
};

export const GLASS_POPOVER_OPTICS: GlassOptics = {
  bendMode: "radial",
  bendDepth: 0.65,
  bendCurve: 10,
  refraction: 1.0,
  dispersion: 0.16,
  saturation: 1.4,
  frostMix: 1,
  frostEdge: 0.85,
  light: 0.65,
  cursorLight: false,
  shadow: 0.7,
  dark: {
    tintColor: "#151c27",
    tint: 0.68,
    borderColor: "#ffffff",
    borderAlpha: 0.28,
    outlineColor: "#000000",
    outlineAlpha: 0.3,
  },
};

export const GLASS_DIALOG_OPTICS: GlassOptics = {
  bendMode: "radial",
  bendDepth: 0.7,
  bendCurve: 12,
  refraction: 0.95,
  dispersion: 0.12,
  saturation: 1.45,
  frostMix: 1,
  frostEdge: 1,
  light: 0.45,
  cursorLight: false,
  shadow: 0.75,
  dark: {
    tintColor: "#161d29",
    tint: 0.74,
    borderColor: "#ffffff",
    borderAlpha: 0.32,
    outlineColor: "#000000",
    outlineAlpha: 0.26,
  },
};
