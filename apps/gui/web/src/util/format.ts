/** 界面上的数字、时长、大小与时间格式。 */

import { tr } from "../i18n";

export function fmtDuration(sec: number): string {
  sec = Math.max(0, Math.round(sec));
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  const mm = String(m).padStart(h ? 2 : 1, "0");
  const ss = String(s).padStart(2, "0");
  return h ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

export function fmtBytes(n: number): string {
  if (n < 1024) return `${Math.round(n)} B`;
  const u = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v >= 100 ? 0 : 1)} ${u[i]}`;
}

/** 日期与时间：2026-11-30 20:00 */
export function fmtTime(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** 近期事件的时间：今天 20:00、昨天 20:00、11-30 20:00，往年的才带年份 */
export function fmtWhen(ms: number): string {
  const [day, clock] = fmtTime(ms).split(" ");
  const now = Date.now();
  if (day === fmtTime(now).slice(0, 10)) return tr`今天 ${clock}`;
  if (day === fmtTime(now - 86_400_000).slice(0, 10)) return tr`昨天 ${clock}`;
  return `${day.startsWith(`${new Date(now).getFullYear()}-`) ? day.slice(5) : day} ${clock}`;
}
