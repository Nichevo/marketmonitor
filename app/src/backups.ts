// The Backups box in Settings: when the last one was made, where they go, and putting one back.
// The window's layout, drawings and choices are kept by the browser, so they are sent along.

import { api, inTauri } from "./api";
import { esc } from "./fmt";
import type { Backup, BackupsView } from "./types";

let sent = "";
let restoring = false;
/** What the last restore did, shown once the window has started afresh. */
let restored = sessionStorage.getItem("mm-restored");
sessionStorage.removeItem("mm-restored");
export const justRestored = () => restored != null;

function layout(): string {
  const all: Record<string, string> = {};
  Object.keys(localStorage).filter((k) => k.startsWith("mm.")).sort().forEach((k) => (all[k] = localStorage.getItem(k)!));
  return JSON.stringify(all);
}

async function sendLayout() {
  const now = layout();
  if (restoring || now === sent) return;
  await api.keepUi(now);
  sent = now;
}

/** Keeps the app's copy of the layout up to date, so that the nightly backup has it. */
export function keepLayout() {
  setInterval(() => sendLayout().catch(() => undefined), 60_000);
}

function putLayoutBack(json: string) {
  let all: Record<string, string>;
  try { all = JSON.parse(json); } catch { return; }
  Object.keys(localStorage).filter((k) => k.startsWith("mm.")).forEach((k) => localStorage.removeItem(k));
  Object.entries(all).forEach(([k, v]) => { if (k.startsWith("mm.")) localStorage.setItem(k, v); });
}

const when = (at: string) => {
  const d = new Date(at), today = new Date(), days = Math.round((new Date(today.toDateString()).getTime() - new Date(d.toDateString()).getTime()) / 86_400_000);
  const time = d.toLocaleTimeString("en-NZ", { hour: "numeric", minute: "2-digit" });
  const day = days === 0 ? "Today" : days === 1 ? "Yesterday" : d.toLocaleDateString("en-NZ", { weekday: "short", day: "numeric", month: "short", ...(d.getFullYear() === today.getFullYear() ? {} : { year: "numeric" }) });
  return `${day}, ${time}`;
};
const size = (b: number) => (b >= 1e6 ? `${(b / 1e6).toFixed(1)} MB` : `${Math.max(1, Math.round(b / 1000))} KB`);

/** Draws the box, and again after each change. */
export async function renderBackups(el: HTMLElement, status: (m: string) => void) {
  let v: BackupsView;
  try { v = await api.backups(); } catch (e) { el.innerHTML = `<h4>Backups</h4><div class="muted">${esc(e)}</div>`; return; }
  const latest = v.list[0], good = v.list.find((b) => b.holds && b.holds.shares + b.holds.holdings > 0);
  const n = (b: Backup, k: keyof NonNullable<Backup["holds"]>) => `<td class="num">${b.holds ? b.holds[k].toLocaleString("en-NZ") : ""}</td>`;
  el.innerHTML = `<h4>Backups</h4>
    ${restored ? `<div class="bk-note good">${esc(restored)}</div>` : ""}
    ${v.problem ? `<div class="bk-note bad">${esc(v.problem)}</div>` : ""}
    ${v.offer && good ? `<div class="bk-note">There is nothing of yours here yet, but there is a backup from ${esc(when(good.at).toLowerCase())}. <button class="tool" data-restore="${v.list.indexOf(good)}">Restore it</button></div>` : ""}
    <div>Once a day, everything that can't be downloaded again: watchlists, pinned charts, holdings and trades, alerts, settings, the layout and your chart drawings, weekly forecasts, past results of releases, and what was read from company reports. Prices are left out, so each is only a few MB.</div>
    <label>Folder <code class="bk-dir">${esc(v.folder)}</code><button class="tool" data-act="folder">Change</button>${v.usual_folder ? "" : `<button class="tool" data-act="usual">Use the data folder</button>`}</label>
    <div class="muted">${v.usual_folder ? "This is on the same disk as the rest. A folder on another disk, or one in Dropbox, also survives a broken disk. " : ""}Your holdings and any API keys are in these files, so choose a folder only you can open.</div>
    <label><button class="tool" data-act="now">Back up now</button><button class="tool" data-act="file">Restore from a file</button><span class="muted">${latest ? `last one: ${esc(when(latest.at).toLowerCase())}` : "none yet: the first is made a few minutes after starting"}; kept daily for a week, weekly for two months, then monthly for a year</span></label>
    ${v.list.length ? `<div class="bk-list"><table class="t"><thead><tr><th>MADE</th><th class="num" title="Watchlists">LISTS</th><th class="num" title="Shares in the watchlists">SHARES</th><th class="num" title="Rows in My shares">HOLDINGS</th><th class="num" title="Price and level alerts">ALERTS</th><th class="num" title="Weekly forecasts saved">FORECASTS</th><th class="num" title="Results of past economic releases">RESULTS</th><th class="num" title="Company reports, with what was read from them">REPORTS</th><th class="num">SIZE</th><th></th></tr></thead><tbody>
      ${v.list.map((b, i) => `<tr><td>${esc(when(b.at))}</td>${b.holds ? `${n(b, "watchlists")}${n(b, "shares")}${n(b, "holdings")}${n(b, "alerts")}${n(b, "forecasts")}${n(b, "results")}${n(b, "reports")}` : `<td colspan="7" class="muted">can't be read</td>`}<td class="num">${size(b.bytes)}</td><td class="num">${b.holds ? `<button class="tool" data-restore="${i}">Restore</button>` : ""}</td></tr>`).join("")}
    </tbody></table></div>` : ""}`;

  const again = () => renderBackups(el, status);
  const pick = async (o: { directory: boolean; defaultPath?: string }) => {
    if (!inTauri) { status("Choosing a file or folder works in the desktop app"); return null; }
    const { open } = await import("@tauri-apps/plugin-dialog");
    const got = await open({ multiple: false, ...o, ...(o.directory ? {} : { filters: [{ name: "MarketMonitor backup", extensions: ["db"] }] }) });
    return typeof got === "string" ? got : null;
  };
  const restore = async (file: string, name: string) => {
    if (!confirm(`Restore ${name}?\n\nWatchlists, pinned charts, holdings, alerts, settings and the layout go back to how they were then. What is here now is backed up first. Prices, forecasts and reports stay.`)) return;
    restoring = true;
    status("Restoring…");
    try {
      const done = await api.restoreBackup(file);
      if (done.ui) putLayoutBack(done.ui);
      const words = `Restored ${name}.${done.reports ? ` Reports being read again, which takes a while: ${done.reports}.` : ""}${done.gone ? ` Reports left out because their files are gone: ${done.gone}.` : ""}`;
      sessionStorage.setItem("mm-restored", words);
      await api.reloadWindows();
    } catch (e) {
      restoring = false;
      status(String(e));
      again();
    }
  };
  el.querySelectorAll<HTMLButtonElement>("[data-restore]").forEach((b) => (b.onclick = () => {
    const x = v.list[Number(b.dataset.restore)];
    restore(x.file, `the backup from ${when(x.at).toLowerCase()}`);
  }));
  const act = (name: string, fn: () => Promise<void>) => { const b = el.querySelector<HTMLButtonElement>(`[data-act="${name}"]`); if (b) b.onclick = () => fn().catch((e) => { status(String(e)); again(); }); };
  act("now", async () => {
    status("Backing up…");
    restored = null;
    await sendLayout();
    await api.backUpNow();
    status("Backed up");
    await again();
  });
  act("folder", async () => {
    const dir = await pick({ directory: true, defaultPath: v.usual_folder ? undefined : v.folder });
    if (!dir) return;
    await api.setSetting("backup_dir", dir);
    status(`Backups now go to ${dir}. Earlier ones stay where they are.`);
    await again();
  });
  act("usual", async () => { await api.setSetting("backup_dir", ""); status("Backups go to the data folder again"); await again(); });
  act("file", async () => {
    const file = await pick({ directory: false });
    if (file) await restore(file, `the backup ${file.split(/[\\/]/).pop()}`);
  });
}
