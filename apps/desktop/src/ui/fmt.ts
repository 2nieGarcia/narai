// Date and duration helpers. Dates are "YYYY-MM-DD" strings; the vault's today comes from Rust.
import { pad } from "./dom.js";

export const iso = (d: Date): string => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
export const addDays = (d: Date, n: number): Date => {
  const x = new Date(d);
  x.setDate(x.getDate() + n);
  return x;
};
export const parseIso = (s: string): Date => {
  const [y = 1970, m = 1, d = 1] = s.split("-").map(Number);
  return new Date(y, m - 1, d);
};
export const fmtDue = new Intl.DateTimeFormat("en-GB", { weekday: "short", day: "numeric", month: "short" });
export const fmtMonth = new Intl.DateTimeFormat("en-GB", { month: "long", year: "numeric" });
export const fmtTop = new Intl.DateTimeFormat("en-US", { weekday: "short", month: "short", day: "numeric" });
export const fmtClock = new Intl.DateTimeFormat("en-US", { hour: "numeric", minute: "2-digit" });
export const hms = (ms: number): string => {
  const s = Math.max(0, Math.floor(ms / 1000));
  return `${pad(Math.floor(s / 3600))}:${pad(Math.floor(s / 60) % 60)}:${pad(s % 60)}`;
};
export const ms2 = (ms: number): string => {
  const s = Math.max(0, Math.ceil(ms / 1000));
  return `${pad(Math.floor(s / 60))}:${pad(s % 60)}`;
};
export const hm = (min: number): string => (min < 60 ? `${min}m` : `${Math.floor(min / 60)}h ${pad(min % 60)}m`);
/** Milli to text: up to 3 decimals, no trailing zeros. */
export const fmtAmt = (milli: number): string => String(Math.round(milli) / 1000);
export const WD = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"] as const;
