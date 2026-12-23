// The four pictures behind the glass. Colours are, in order: sky, haze, far hills, near hills, snow.
export type PaintingId = "snow" | "ink" | "mist" | "range";

type Colours = [string, string, string, string, string];
export interface Painting {
  label: string;
  /** The accent it brings along, for light and dark mode. */
  accent: [string, string];
  /** How rough the hills are. */
  amp: number;
  snow?: boolean;
  /** Its three ridges are drawn from a year of habits. */
  range?: boolean;
  light: Colours;
  dark: Colours;
  /** Tint of the glass and how strong it is, for light and dark mode. */
  glass: [[string, number], [string, number]];
}

export const PAINTINGS: Record<PaintingId, Painting> = {
  snow: {
    label: "Snow night", accent: ["#a3182f", "#f58587"], amp: 0.36, snow: true,
    light: ["#b9cbdd", "#8aa4c0", "#6783a4", "#e8eff6", "#ffffff"],
    dark: ["#182c54", "#0c1733", "#22406f", "#41608c", "#eaf2fc"],
    glass: [["#f1f6fb", 0.68], ["#0b1530", 0.6]],
  },
  ink: {
    label: "Handscroll", accent: ["#a5142b", "#f78484"], amp: 0.34,
    light: ["#d8d6d1", "#bcbab4", "#9b9993", "#2b2d31", "#ffffff"],
    dark: ["#2f343a", "#1f2328", "#383d43", "#0b0d0f", "#ffffff"],
    glass: [["#f1f0ed", 0.64], ["#15181c", 0.64]],
  },
  mist: {
    label: "Mist", accent: ["#0f5a43", "#84b8a2"], amp: 0.4,
    light: ["#e3ece7", "#bcd0c6", "#94b3a4", "#0f3d30", "#ffffff"],
    dark: ["#1b352c", "#12271f", "#24503f", "#04100b", "#ffffff"],
    glass: [["#f0f6f2", 0.64], ["#0a1a14", 0.62]],
  },
  range: {
    label: "Range", accent: ["#174a86", "#84aee4"], amp: 0.3, range: true,
    light: ["#e2ebf2", "#c0d2df", "#7fa5c6", "#123560", "#ffffff"],
    dark: ["#152841", "#0d1a2c", "#2a5080", "#071427", "#ffffff"],
    glass: [["#f0f5fa", 0.66], ["#0a1628", 0.62]],
  },
};
export const paintingOf = (id: string | undefined): Painting => PAINTINGS[id as PaintingId] ?? PAINTINGS.snow;
