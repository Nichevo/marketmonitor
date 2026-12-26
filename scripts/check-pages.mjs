// Opens every page of the ALL SCREENS menu, and a few more, and fails if one is blank, throws an
// error, runs off the window or shows words like NaN. A new page is checked once it is in the menu.
//
//   node scripts/check-pages.mjs                  the browser demo in app/dist (npm run build first)
//   node scripts/check-pages.mjs --app path.exe   the real program on Windows, with an empty folder
//
// Run `npm ci` in app first. Uses the Chrome that is installed, or the one CHROMIUM names. For --app
// WebView2 must listen on port 9333 (see build.yml, which sets that up).

import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, existsSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { extname, join, normalize, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(import.meta.url), "../..");
const { chromium } = createRequire(join(root, "app/package.json"))("playwright-core");
const exe = process.argv.includes("--app") ? resolve(process.argv[process.argv.indexOf("--app") + 1]) : null;
const SHOTS = "page-check";
const PORT = 9333;

/** Commands beside the menu's: the same pages for other shares, countries and periods. */
const MORE = ["NVDA 1D", "NVDA MAX", "^NZ50 5Y", "NZDUSD=X", "DES FPH.NZ", "DEEP ALL", "ECON US", "ECON CN", "CAL 2027-03", "MKT S&P 500", "HEAT NZX 50", "FIND NZX, yield > 5", "FORECAST", "G2 NVDA"];

/** Runs in the page. Says what is wrong with what is on screen. `quick`: every answer is there at
 *  once, so nothing may still be waiting for one. */
function faults(quick) {
  const out = [], view = document.querySelector("#view"), box = view?.getBoundingClientRect();
  const say = (s) => out.push(s);
  if (!view?.firstElementChild) return ["nothing in the window"];
  if (document.documentElement.scrollWidth > innerWidth + 1) say(`wider than the window (${document.documentElement.scrollWidth} px)`);
  const main = view.firstElementChild.getBoundingClientRect();
  if (main.width < box.width * 0.85 || main.height < box.height * 0.6) say(`the page fills only ${Math.round(main.width)} x ${Math.round(main.height)} of ${Math.round(box.width)} x ${Math.round(box.height)}`);
  // What a person can see at a spot: words, a control or part of a drawing.
  const seen = (x, y) => {
    const e = document.elementFromPoint(x, y);
    return !!e && (/^(canvas|img|input|select|textarea|button|path|rect|circle|line|text|polyline|polygon|g)$/i.test(e.tagName) || [...e.childNodes].some((n) => n.nodeType === 3 && n.data.trim()));
  };
  const name = (p) => p.querySelector("header")?.innerText.replace(/\s+/g, " ").trim().slice(0, 40) || String(p.className);
  // Only the part inside the window; what is under it is reached by scrolling.
  const inside = (r) => ({ l: Math.max(r.left, 0), t: Math.max(r.top, box.top), r: Math.min(r.right, innerWidth), b: Math.min(r.bottom, box.bottom) });
  const dialog = document.querySelector(".modal");
  if (!dialog) for (const p of view.querySelectorAll(".pane")) {
    const body = p.querySelector(":scope > .body") ?? p, q = inside(body.getBoundingClientRect());
    if (q.r - q.l < 60 || q.b - q.t < 30) continue;
    let any = false;
    for (let y = q.t + 4; y < q.b && !any; y += 7) for (let x = q.l + 4; x < q.r && !any; x += 7) any = seen(x, y);
    if (!any) say(`nothing to see in "${name(p)}"`);
    if (quick && body.querySelector(":scope > .waits")) say(`still loading "${name(p)}"`);
  }
  for (const e of view.querySelectorAll("svg, canvas")) {
    const r = e.getBoundingClientRect(), own = (k) => Number(/^\d+$/.test(e.getAttribute(k) ?? "") && e.tagName !== "CANVAS" ? e.getAttribute(k) : 0);
    // Made for one size and shown at another: a style meant for something else has got hold of it.
    if (own("width") >= 120 && r.width > 0 && r.width < own("width") * 0.6) say(`a drawing of ${own("width")} x ${own("height")} is squeezed into ${Math.round(r.width)} x ${Math.round(r.height)}`);
    if (r.width < 120 || r.height < 60) continue;
    let q = { l: r.left, t: r.top, r: r.right, b: r.bottom }, scrolls = false;
    for (let a = e.parentElement; a && a !== view; a = a.parentElement) {
      const s = getComputedStyle(a), c = a.getBoundingClientRect();
      if (/auto|scroll/.test(s.overflowX + s.overflowY)) scrolls = true;
      if (s.overflowX !== "visible") q = { l: Math.max(q.l, c.left), t: Math.max(q.t, c.top), r: Math.min(q.r, c.right), b: Math.min(q.b, c.bottom) };
    }
    if (!scrolls && Math.max(0, q.r - q.l) * Math.max(0, q.b - q.t) < r.width * r.height * 0.4) say(`a drawing of ${Math.round(r.width)} x ${Math.round(r.height)} is mostly hidden`);
  }
  for (const e of view.querySelectorAll("*")) {
    if (e.children.length || !e.textContent.trim() || e.closest("svg")) continue;
    const s = getComputedStyle(e), r = e.getBoundingClientRect();
    if (s.visibility === "hidden" || r.width < 2 || r.height < 2 || s.textOverflow === "ellipsis") continue;
    if (s.overflowX === "hidden" && e.scrollWidth > e.clientWidth + 2) say(`cut off: "${e.textContent.trim().slice(0, 40)}"`);
  }
  const words = document.body.innerText;
  for (const bad of ["undefined", "NaN", "[object Object]", "Infinity", "Invalid Date", "TypeError", "ReferenceError", "Cannot read prop", "is not a function", "is not iterable", "the demo has no"]) if (words.includes(bad)) say(`says ${bad}: "${words.slice(Math.max(0, words.indexOf(bad) - 30), words.indexOf(bad) + 30).replace(/\s+/g, " ")}"`);
  // The window and the program disagree about a command.
  const lost = /command \w+ not found|invalid args|missing required key|unknown setting \w*|unknown command/.exec(words);
  if (lost) say(lost[0]);
  return [...new Set(out)].slice(0, 6);
}

let failed = 0, opened = 0;
const note = (where, list) => list.forEach((f) => { failed++; console.log(`FAIL  ${where}: ${f}`); });

/** Opens each of `list` (numbers in the menu, or commands) in one window and looks at it. */
async function walk(page, list, tag, wait) {
  const errors = [];
  page.on("pageerror", (e) => errors.push(`error: ${e.message}`));
  page.on("console", (m) => { if (m.type() === "error" && !/Failed to load resource/.test(m.text())) errors.push(`error: ${m.text().slice(0, 200)}`); });
  page.on("dialog", (d) => d.dismiss());
  for (const what of list) {
    await page.keyboard.press("Escape");
    let name = String(what);
    if (typeof what === "number") {
      await page.keyboard.press("Control+k");
      const item = page.locator(".screens .scr").nth(what);
      name = (await item.locator("b").innerText()).trim();
      const share = page.locator(".scr-share");
      if (!(await share.inputValue()).match(/^[A-Z]{2,5}$/)) await share.fill("NVDA");
      await item.click();
    } else {
      await page.fill("#cmd", what);
      await page.press("#cmd", "Enter");
    }
    await page.waitForTimeout(wait);
    const found = [...(await page.evaluate(faults, tag !== "app")), ...errors.splice(0)];
    opened++;
    note(`${name} (${tag})`, found);
    if (found.length) await page.screenshot({ path: `${SHOTS}/${tag}-${name.replace(/\W+/g, "-")}.png` });
  }
}

/** Goes from page to page before each has its answer: one that comes late must not upset the page
 *  that is open by then. */
async function hurry(page, list) {
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  // Pages put what went wrong in the status bar, where the next page soon writes over it.
  await page.exposeFunction("saidWrong", (t) => errors.push(t));
  await page.evaluate(() => {
    const bar = document.querySelector(".status .msg");
    new MutationObserver(() => /(Type|Reference|Range)Error/.test(bar.textContent) && window.saidWrong(bar.textContent)).observe(bar, { childList: true, characterData: true, subtree: true });
  });
  let before = "";
  for (const what of [...list, "HELP"]) {
    await page.keyboard.press("Escape");
    let name = what;
    if (typeof what === "number") {
      await page.keyboard.press("Control+k");
      const item = page.locator(".screens .scr").nth(what);
      name = (await item.locator("b").innerText()).trim();
      await item.click();
    } else {
      await page.fill("#cmd", what);
      await page.press("#cmd", "Enter");
    }
    await page.waitForTimeout(300);
    if (errors.length) note(`${before} (left early for ${name})`, [...new Set(errors.splice(0))]);
    before = name;
  }
  const top = () => page.evaluate(() => document.querySelector("#view").innerText.slice(0, 200));
  const help = await top();
  await page.waitForTimeout(1000);
  if ((await top()) !== help) errors.push("a page that was left drew over this one");
  note(`${before} (after hurrying)`, [...new Set(errors)]);
}

/** Every command the screens call has to exist in the program, and in the demo. */
function commandsExist() {
  const calls = [...readFileSync(join(root, "app/src/api.ts"), "utf8").matchAll(/call<.*?>\("(\w+)"/g)].map((m) => m[1]);
  const has = new Set([...readFileSync(join(root, "app/src-tauri/src/lib.rs"), "utf8").matchAll(/^\s+(?:\w+::)*(\w+),$/gm)].map((m) => m[1]));
  if (calls.length < 50) note("api.ts", ["its calls could not be read"]);
  const demo = new Set([...readFileSync(join(root, "app/src/mock.ts"), "utf8").matchAll(/case "(\w+)"/g)].map((m) => m[1]));
  note("the program", calls.filter((c) => !has.has(c)).map((c) => `has no command ${c}`));
  note("the demo (mock.ts)", calls.filter((c) => !demo.has(c)).map((c) => `has no command ${c}`));
}

async function demo() {
  const dist = join(root, "app/dist"), types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".woff": "font/woff" };
  if (!existsSync(join(dist, "index.html"))) throw new Error("app/dist is missing: run npm run build in app first");
  const server = createServer((q, a) => {
    const path = q.url.split("?")[0], file = join(dist, normalize(path === "/" ? "/index.html" : path));
    if (!file.startsWith(dist) || !existsSync(file)) return a.writeHead(404).end();
    a.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream" }).end(readFileSync(file));
  });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const url = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : { channel: "chrome" });
  const open = async (width, height, hash = "") => {
    const page = await (await browser.newContext({ viewport: { width, height } })).newPage();
    // The demo's side panel is a window of its own, which takes the next key press away from this
    // one when it opens late. It is looked at by itself, below.
    await page.addInitScript(() => { window.open = () => null; });
    await page.goto(url + hash);
    return page;
  };
  const first = await open(1440, 900);
  await first.waitForSelector("#cmd");
  await first.keyboard.press("Control+k");
  const n = await first.locator(".screens .scr").count();
  await first.context().close();
  const all = [...Array(n).keys(), ...MORE], jobs = [];
  for (const [w, h] of [[1440, 900], [1000, 700]]) {
    for (let k = 0; k < 3; k++) jobs.push((async () => {
      const page = await open(w, h);
      await page.waitForSelector("#cmd");
      await page.waitForTimeout(800);
      await walk(page, all.filter((_, i) => i % 3 === k), `${w}x${h}`, 700);
    })());
  }
  for (let k = 0; k < 2; k++) jobs.push((async () => {
    const page = await open(1440, 900, "?slow=500");
    await page.waitForSelector("#cmd");
    await page.waitForTimeout(2500);
    await hurry(page, all.filter((_, i) => i % 2 === k));
  })());
  // UPDATE and BACKUP go to their box in Settings, before and after the slow answers are in.
  for (const [w, h] of [[1440, 900], [1000, 700]]) jobs.push((async () => {
    const page = await open(w, h, "?slow=500");
    // The workspace opens at the end of starting up, over anything typed before that.
    await page.waitForSelector("#view .work");
    for (const [word, id] of [["UPDATE", "#updates"], ["BACKUP", "#backups"]]) {
      await page.fill("#cmd", word);
      await page.press("#cmd", "Enter");
      for (const [wait, when] of [[150, "at once"], [1200, "once filled in"]]) {
        await page.waitForTimeout(wait);
        const off = await page.evaluate((i) => { const b = document.querySelector(i); return b ? Math.round(b.getBoundingClientRect().top - b.closest(".body").getBoundingClientRect().top) : null; }, id);
        if (off == null || off < -1 || off > 40) note(`${word} (${w}x${h})`, [`its box is not at the top of the page ${when} (${off} px down)`]);
      }
    }
  })());
  // The side panel and the ticker are windows of their own.
  for (const [hash, w, h] of [["#pinned", 380, 900], ["#strip", 1440, 60]]) jobs.push((async () => {
    const page = await open(w, h, hash), errors = [];
    page.on("pageerror", (e) => errors.push(`error: ${e.message}`));
    await page.waitForTimeout(1500);
    opened++;
    if ((await page.evaluate(() => document.body.innerText.trim().length)) < 40) errors.push("nothing to see");
    note(hash, errors);
  })());
  await Promise.all(jobs);
  await browser.close();
  server.close();
}

async function program() {
  const app = spawn(exe, { env: { ...process.env, MARKETMONITOR_HOME: mkdtempSync(join(tmpdir(), "mm-pages-")), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT} --remote-allow-origins=*` } });
  try {
    let browser;
    for (let i = 0; i < 60 && !browser; i++) {
      browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`).catch(() => null);
      if (!browser) await new Promise((ok) => setTimeout(ok, 1000));
    }
    if (!browser) throw new Error("the program's window can't be reached");
    const main = () => browser.contexts().flatMap((c) => c.pages()).find((p) => !p.url().includes("#") && p.url().startsWith("http"));
    for (let i = 0; i < 30 && !main(); i++) await new Promise((ok) => setTimeout(ok, 500));
    const page = main();
    await page.waitForSelector("#cmd", { timeout: 60_000 });
    await page.waitForTimeout(3000);
    // A new install is empty: follow a few shares, so that the pages have something to show.
    for (const c of ["ADD NVDA, FPH.NZ, BHP.AX", "REFRESH", "NVDA"]) {
      await page.fill("#cmd", c);
      await page.press("#cmd", "Enter");
      await page.waitForTimeout(4000);
    }
    await page.keyboard.press("Control+k");
    const n = await page.locator(".screens .scr").count();
    await walk(page, [...Array(n).keys(), ...MORE], "app", 1800);
    // Its own log says whether a background job fell over meanwhile.
    const log = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("upkeep").then((v) => v.log.map((l) => `${l.at} ${l.text}`)));
    console.log(log.map((l) => `      ${l}`).join("\n"));
    note("the program", log.filter((l) => / Crash at /.test(l)));
  } finally {
    app.kill();
  }
}

mkdirSync(SHOTS, { recursive: true });
commandsExist();
await (exe ? program() : demo());
console.log(`${opened} pages opened, ${failed ? `${failed} problems` : "all fine"}`);
process.exit(failed ? 1 : 0);
