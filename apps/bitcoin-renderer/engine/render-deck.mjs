#!/usr/bin/env node
// render-deck.mjs — Headless deck-to-MP4 renderer (Node 22, no npm deps).
//
// Builds each slide as one timed A/V unit, all timed from
// decks/<deck>/lecture-plan.js (durationSec per slide) so slide boundaries
// cannot drift independently between the picture and the narration:
//   1. stills         — entrance animation frames at the output fps, followed by
//                       the final slide frame held for slides[n].durationSec,
//                       captured headless via ?render=slides.
//   2. slide-clips/slide-N-av.mp4 — each slide's video and exact audio unit.
// Those per-slide A/V units are decoded and concatenated in order before the
// final GPU encode. (2026-12-05: the VRM character track and its compositing
// stage were removed; every render is the former no-character path.)
//
// Usage:
//   node tools/render-deck.mjs <deckName> [--fps 24] [--width 1920] [--height 1080]
//                              [--out <path>] [--dev-server http://127.0.0.1:8787]
//                              [--scratch <dir>] [--edge <path-to-msedge.exe>]
//                              [--port 9223] [--test-seconds <n>]
//
// Render intermediates (slide stills, per-slide MP4/A/V clips, audio tracks,
// concat lists, browser profile/downloads, the progress log) are
// preserved under decks/<deckName>/assets/render/ so the deck carries its own
// reproducible render evidence. --scratch can override that location for an
// explicit isolated run.
//
// Repo writes: the final output mp4 (default
// decks/<deck>/lecture-<deck>.mp4).

import { spawn, execFileSync } from "node:child_process";
import {
  writeFileSync,
  readFileSync,
  copyFileSync,
  unlinkSync,
  mkdirSync,
  existsSync,
  statSync,
  openSync,
  writeSync,
  closeSync,
} from "node:fs";
import path from "node:path";
import net from "node:net";
import { fileURLToPath } from "node:url";
import {
  catalogFromStates,
  createReusePlan,
  loadReuseManifest,
  rebuildTimelineFromCatalog,
  slideClipPaths,
  summarizeReusePlan,
} from "./slide-render-reuse.mjs";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const END_CARD_DURATION_SEC = 5;
// Bump when the slide-track capture contract changes. This prevents the site's
// --reuse-scratch optimization from silently returning a pre-animation render.
const SLIDE_RENDER_CONTRACT = "per-slide-av-v9-fingerprint-reuse";
// Rendering is hardware-accelerated by default. Set RENDER_REQUIRE_GPU=0 only
// for an intentional CPU fallback on a machine without a usable GPU encoder.
const RENDER_REQUIRE_GPU = process.env.RENDER_REQUIRE_GPU !== "0";
const SOFTWARE_RENDERER_RE = /swiftshader|llvmpipe|softpipe|software rasterizer|software renderer/i;

// ---------------------------------------------------------------------------
// CLI args
// ---------------------------------------------------------------------------
function parseArgs(argv) {
  const args = {
    fps: 24,
    width: 1920,
    height: 1080,
    port: null,
    devServer: "http://127.0.0.1:8787",
  };
  const positional = [];
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--fps") args.fps = Number(argv[++i]);
    else if (a === "--width") args.width = Number(argv[++i]);
    else if (a === "--height") args.height = Number(argv[++i]);
    else if (a === "--out") args.out = argv[++i];
    else if (a === "--port") args.port = Number(argv[++i]);
    else if (a === "--dev-server") args.devServer = argv[++i];
    else if (a === "--scratch") args.scratch = argv[++i];
    else if (a === "--edge") args.edgePath = argv[++i];
    else if (a === "--test-seconds") args.testSeconds = Number(argv[++i]);
    // 예전 원격 렌더러가 넘기는 캐릭터 옵션(--vrm, --layout)은 값까지 받아서 버린다(캐릭터 기능 삭제).
    else if (a === "--vrm" || a === "--layout") i++;
    else if (a === "--reuse-scratch") args.reuseScratch = true;
    // 자막 오버레이는 기본값 포함. 이 플래그를 주면 자막 없이 렌더한다.
    else if (a === "--no-captions") args.noCaptions = true;
    else if (!a.startsWith("--")) positional.push(a);
  }
  args.deckName = positional[0];
  return args;
}

function findAvailablePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.unref();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      const port = typeof address === "object" && address ? address.port : null;
      server.close((error) => (error ? reject(error) : resolve(port)));
    });
  });
}

function printUsage() {
  console.log(
    "Usage: node tools/render-deck.mjs <deckName> [--fps 24] [--width 1920] [--height 1080] " +
      "[--out <path>] [--dev-server http://127.0.0.1:8787] [--scratch <dir>] [--edge <path>] " +
      "[--port <cdp-port, default: auto>] [--test-seconds <n>] [--no-captions]",
  );
}

// ---------------------------------------------------------------------------
// misc helpers
// ---------------------------------------------------------------------------
function formatElapsed(ms) {
  const s = Math.floor(ms / 1000);
  const hh = String(Math.floor(s / 3600)).padStart(2, "0");
  const mm = String(Math.floor((s % 3600) / 60)).padStart(2, "0");
  const ss = String(s % 60).padStart(2, "0");
  return `${hh}:${mm}:${ss}`;
}

function toFfmpegPath(p) {
  return p.replace(/\\/g, "/");
}

function resolveEdgePath(explicit) {
  // 크로미엄 계열이면 무엇이든 동작한다(--headless=new + CDP). 플랫폼별 기본
  // 설치 경로를 훑고, EDGE_PATH 로 어떤 경로든 강제할 수 있다.
  const platformCandidates =
    process.platform === "darwin"
      ? [
          "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
          "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
          "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ]
      : process.platform === "win32"
        ? [
            "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
            "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
          ]
        : [
            "/usr/bin/microsoft-edge",
            "/usr/bin/google-chrome",
            "/usr/bin/chromium-browser",
            "/usr/bin/chromium",
          ];
  const candidates = [explicit, process.env.EDGE_PATH, ...platformCandidates].filter(Boolean);
  for (const c of candidates) {
    if (existsSync(c)) return c;
  }
  throw new Error(`Chromium 계열 브라우저를 찾지 못했습니다 (EDGE_PATH로 지정 가능); checked: ${candidates.join(", ")}`);
}

function killProcessTree(pid) {
  if (!pid) return;
  if (process.platform === "win32") {
    try {
      execFileSync("taskkill", ["/PID", String(pid), "/T", "/F"], {
        windowsHide: true,
        stdio: "ignore",
      });
    } catch {
      // already gone — fine
    }
    return;
  }
  // Chrome stays in the Rust worker’s render process group for cancellation.
  try {
    process.kill(pid, "SIGTERM");
  } catch {
    // Already gone.
  }
}

// ffmpeg 경로 해석: 서버(launchd 등)에서 스폰되면 PATH에 /opt/homebrew/bin이
// 없어 `spawn ffmpeg ENOENT`가 난다. PATH 실패 시 플랫폼 기본 설치 경로를 뒤진다.
function resolveFfmpegPath() {
  if (process.env.FFMPEG_PATH && existsSync(process.env.FFMPEG_PATH)) return process.env.FFMPEG_PATH;
  try {
    execFileSync("ffmpeg", ["-version"], { stdio: "ignore", windowsHide: true });
    return "ffmpeg";
  } catch {}
  const candidates =
    process.platform === "darwin"
      ? ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"]
      : process.platform === "win32"
        ? []
        : ["/usr/bin/ffmpeg", "/usr/local/bin/ffmpeg"];
  for (const c of candidates) {
    if (existsSync(c)) return c;
  }
  throw new Error("ffmpeg를 찾지 못했습니다 — PATH에 추가하거나 FFMPEG_PATH 환경변수로 지정하세요");
}
const FFMPEG = resolveFfmpegPath();

function resolveFfprobePath() {
  if (process.env.FFPROBE_PATH && existsSync(process.env.FFPROBE_PATH)) return process.env.FFPROBE_PATH;
  try {
    execFileSync("ffprobe", ["-version"], { stdio: "ignore", windowsHide: true });
    return "ffprobe";
  } catch {}
  const candidates =
    process.platform === "darwin"
      ? ["/opt/homebrew/bin/ffprobe", "/usr/local/bin/ffprobe"]
      : process.platform === "win32"
        ? []
        : ["/usr/bin/ffprobe", "/usr/local/bin/ffprobe"];
  for (const c of candidates) {
    if (existsSync(c)) return c;
  }
  throw new Error("ffprobe를 찾지 못했습니다 — PATH에 추가하거나 FFPROBE_PATH 환경변수로 지정하세요");
}
const FFPROBE = resolveFfprobePath();

// ---------------------------------------------------------------------------
// lecture-plan.js parsing (regex — the file is generated by
// tools/generate-lecture-plan.mjs with a fixed field order per slide)
// ---------------------------------------------------------------------------
// 실측 정렬된 문장 타이밍(captionParts)을 슬라이드 화면 상태 구간으로 편다.
// 자막이 없는 구간(리드인 등)은 빈 자막 상태로 남겨 최종 프레임을 재사용한다.
function buildAlignedCaptionSpans(parts, durationSec) {
  const spans = [];
  let cursor = 0;
  for (const part of parts) {
    const start = Math.max(0, Math.min(durationSec, Number(part.atSec) || 0));
    const end = Math.max(start, Math.min(durationSec, start + (Number(part.durSec) || 0)));
    if (start > cursor + 0.01) spans.push({ caption: "", start: cursor, end: start });
    if (end > start + 0.01) spans.push({ caption: part.text || "", start, end });
    cursor = Math.max(cursor, end);
  }
  if (cursor < durationSec - 0.01) spans.push({ caption: "", start: cursor, end: durationSec });
  return spans;
}

function captionAtSec(spans, sec) {
  for (const span of spans) {
    if (sec >= span.start && sec < span.end) return span.caption;
  }
  return "";
}

function parseLecturePlan(deckDir) {
  const planPath = path.join(deckDir, "lecture-plan.js");
  const src = readFileSync(planPath, "utf8");
  const re =
    /slide:\s*(\d+)\s*,\s*estimatedSec:\s*([\d.]+)\s*,\s*durationSec:\s*([\d.]+)\s*,\s*audioUrl:\s*"([^"]+)"/g;
  const segRe =
    /\{\s*speaker:\s*"([^"]+)"\s*,\s*audioUrl:\s*"([^"]+)"\s*,\s*atSec:\s*([\d.]+)\s*,\s*durSec:\s*([\d.]+)\s*\}/g;
  // tags 는 예전(캐릭터 제스처 시절) 플랜에만 있다. 있어도 없어도 읽는다.
  const unitRe =
    /\{\s*atSec:\s*([\d.]+)\s*,\s*durSec:\s*([\d.]+)\s*,\s*(?:tags:\s*\[[\s\S]*?\]\s*,\s*)?caption:\s*("(?:\\.|[^"\\])*")\s*\}/g;

  // 먼저 슬라이드 헤더를 전부 찾아 위치를 기록한 뒤, 각 슬라이드 블록(다음 슬라이드 직전까지)
  // 안에서 segments 배열을 파싱한다(듀얼 대화용).
  const headers = [];
  let m;
  while ((m = re.exec(src))) {
    headers.push({ fields: [...m], end: re.lastIndex, index: m.index });
  }
  const slides = headers.map((h, i) => {
    const slide = {
      slide: Number(h.fields[1]),
      estimatedSec: Number(h.fields[2]),
      durationSec: Number(h.fields[3]),
      audioUrl: h.fields[4],
    };
    const blockEnd = i + 1 < headers.length ? headers[i + 1].index : src.length;
    const segBlock = src.slice(h.end, blockEnd).match(/segments:\s*\[([\s\S]*?)\]/);
    if (segBlock) {
      const segs = [];
      let sm;
      segRe.lastIndex = 0;
      while ((sm = segRe.exec(segBlock[1]))) {
        segs.push({ speaker: sm[1], audioUrl: sm[2], atSec: Number(sm[3]), durSec: Number(sm[4]) });
      }
      if (segs.length) slide.segments = segs;
    }
    // 실측 정렬 결과(문장별 타이밍). 있으면 자막 상태를 이 값으로 만든다.
    const block = src.slice(h.end, blockEnd);
    const partsBlock = block.match(/captionParts:\s*\[([\s\S]*?)\n\s*\],/);
    if (/aligned:\s*true/.test(block) && partsBlock) {
      const partRe =
        /\{\s*unit:\s*(\d+)\s*,\s*atSec:\s*([\d.]+)\s*,\s*durSec:\s*([\d.]+)\s*,\s*text:\s*("(?:\\.|[^"\\])*")\s*\}/g;
      const parts = [];
      let pm;
      while ((pm = partRe.exec(partsBlock[1]))) {
        let text = "";
        try {
          text = JSON.parse(pm[4]);
        } catch {
          text = "";
        }
        parts.push({ unit: Number(pm[1]), atSec: Number(pm[2]), durSec: Number(pm[3]), text });
      }
      if (parts.length) {
        slide.aligned = true;
        slide.captionParts = parts;
      }
    }

    const units = [];
    let um;
    unitRe.lastIndex = 0;
    while ((um = unitRe.exec(src.slice(h.end, blockEnd)))) {
      let caption = "";
      try {
        caption = JSON.parse(um[3]);
      } catch {
        caption = "";
      }
      units.push({ atSec: Number(um[1]), durSec: Number(um[2]), caption });
    }
    if (units.length) slide.units = units;
    return slide;
  });
  if (!slides.length) throw new Error(`no slides parsed from ${planPath}`);
  slides.sort((a, b) => a.slide - b.slide);
  let acc = 0;
  for (const s of slides) {
    s.startSec = acc;
    acc += s.durationSec;
  }
  return { slides, total: acc, planPath };
}

// Some Mac decks distribute one MP3 per narration unit even when the plan
// still identifies the old combined file. Keep the plan's unit offsets.
function resolveNarration(plan, deckDir) {
  for (const slide of plan.slides) {
    const exists = (url) => {
      if (!url) return false;
      const relative = path.relative(deckDir, path.resolve(deckDir, url));
      if (!relative || relative === ".." || relative.startsWith(".." + path.sep) || path.isAbsolute(relative)) {
        throw new Error(`slide ${slide.slide}: narration points outside the deck`);
      }
      return existsSync(path.join(deckDir, relative));
    };
    if (slide.segments?.length) {
      for (const segment of slide.segments) {
        if (!exists(segment.audioUrl)) throw new Error(`slide ${slide.slide}: missing narration segment`);
      }
      continue;
    }
    if (exists(slide.audioUrl)) continue;

    const stem = String(slide.slide).padStart(3, "0");
    const segments = (slide.units || []).map((unit, index) => ({
      audioUrl: `./audio/${stem}-${String(index + 1).padStart(2, "0")}.mp3`,
      atSec: unit.atSec,
      durSec: unit.durSec,
    }));
    if (!segments.length || segments.some((segment) => !exists(segment.audioUrl))) {
      throw new Error(`slide ${slide.slide}: missing narration (${slide.audioUrl})`);
    }
    slide.segments = segments;
    slide.preserveNarrationTiming = true;
  }
}

function mediaDurationSec(filePath) {
  if (!filePath || !existsSync(filePath)) return NaN;
  try {
    const value = execFileSync(
      FFPROBE,
      ["-v", "error", "-show_entries", "format=duration", "-of", "default=noprint_wrappers=1:nokey=1", filePath],
      { windowsHide: true, encoding: "utf8" },
    ).trim();
    const duration = Number(value);
    return Number.isFinite(duration) && duration > 0 ? duration : NaN;
  } catch {
    return NaN;
  }
}

function alignPlanDurationsToAudio(plan, deckDir, log) {
  let changed = false;
  for (const slide of plan.slides) {
    if (slide.preserveNarrationTiming) continue;
    const audioFiles = Array.isArray(slide.segments) && slide.segments.length
      ? slide.segments.map((segment) => path.resolve(deckDir, segment.audioUrl))
      : slide.audioUrl
        ? [path.resolve(deckDir, slide.audioUrl)]
        : [];
    const durations = audioFiles.map(mediaDurationSec);
    if (!durations.length || durations.some((duration) => !Number.isFinite(duration))) continue;
    const exactDuration = durations.reduce((sum, duration) => sum + duration, 0);
    if (Math.abs(exactDuration - slide.durationSec) > 0.001) {
      log(
        `[timing] slide ${slide.slide}: plan ${slide.durationSec.toFixed(3)}s -> ` +
          `audio ${exactDuration.toFixed(3)}s`,
      );
      slide.durationSec = exactDuration;
      changed = true;
    }
  }
  let cursor = 0;
  for (const slide of plan.slides) {
    slide.startSec = cursor;
    cursor += slide.durationSec;
  }
  plan.total = cursor;
  return changed;
}

// ---------------------------------------------------------------------------
// CDP driver (WebSocket JSON-RPC over Node's built-in WebSocket/fetch)
// ---------------------------------------------------------------------------
class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    this.consoleMessages = [];
    this.exceptions = [];
    ws.addEventListener("message", (event) => {
      const msg = JSON.parse(event.data);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(`${msg.error.message} (${msg.error.code})`));
        else resolve(msg.result);
        return;
      }
      if (msg.method === "Runtime.consoleAPICalled") {
        const type = msg.params.type;
        const text = (msg.params.args || [])
          .map((a) => (a.value !== undefined ? String(a.value) : a.description || a.type))
          .join(" ");
        this.consoleMessages.push({ type, text });
      } else if (msg.method === "Runtime.exceptionThrown") {
        this.exceptions.push(
          msg.params.exceptionDetails?.text || JSON.stringify(msg.params).slice(0, 500),
        );
      }
    });
  }
  send(method, params = {}, timeoutMs = 120000) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      // IMPORTANT: clear the timer on normal settlement — an uncleared
      // setTimeout keeps the Node event loop alive (for up to timeoutMs,
      // e.g. the 30+ minute renderAll budget) even after the script has
      // otherwise finished, which was observed to hang the process well
      // past completion.
      const timer = setTimeout(() => {
        if (this.pending.has(id)) {
          this.pending.delete(id);
          reject(new Error(`timeout waiting for ${method}`));
        }
      }, timeoutMs);
      this.pending.set(id, {
        resolve: (v) => {
          clearTimeout(timer);
          resolve(v);
        },
        reject: (e) => {
          clearTimeout(timer);
          reject(e);
        },
      });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  async eval(expression, awaitPromise = false, timeoutMs = 120000) {
    const result = await this.send(
      "Runtime.evaluate",
      { expression, returnByValue: true, awaitPromise },
      timeoutMs,
    );
    if (result.exceptionDetails) {
      throw new Error(`eval failed: ${JSON.stringify(result.exceptionDetails).slice(0, 800)}`);
    }
    return result.result.value;
  }
}

function connectWs(url) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(url);
    ws.addEventListener("open", () => resolve(ws));
    ws.addEventListener("error", (e) => reject(new Error(`ws error: ${e.message || "connect failed"}`)));
  });
}

// NOTE: even a throwaway --user-data-dir can spawn Edge's own targets
// (an "edge://sync-confirmation-dialog/" tab, a Copilot iframe, etc.)
// alongside our navigated page. Picking the first target of type "page" is
// not safe — it can silently grab one of those instead of our deck, and
// every subsequent step (readiness polling, evaluate calls) would then hang
// against the wrong tab. Filter by URL prefix so we always attach to the
// page we actually asked for.
async function waitForCdpPageTarget(port, timeoutMs, urlPrefix) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(`http://127.0.0.1:${port}/json`);
      if (res.ok) {
        const targets = await res.json();
        const page = targets.find(
          (t) => t.type === "page" && (!urlPrefix || t.url.startsWith(urlPrefix)),
        );
        if (page && page.webSocketDebuggerUrl) return page;
      }
    } catch {
      // not up yet
    }
    await sleep(250);
  }
  throw new Error(
    `no CDP page target matching "${urlPrefix || "<any>"}" found on port ${port} within ${timeoutMs}ms`,
  );
}

async function connectCdp(wsUrl) {
  const ws = await connectWs(wsUrl);
  const cdp = new Cdp(ws);
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");
  return cdp;
}

async function waitForPresenterReady(cdp, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    let seen = false;
    try {
      seen = await cdp.eval("typeof window.setRenderCaption === 'function'");
    } catch {
      // page mid-navigation
    }
    if (seen) return true;
    await sleep(150);
  }
  return false;
}

async function waitForGlobalFunction(cdp, name, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    let seen = false;
    try {
      seen = await cdp.eval(`typeof window.${name} === 'function'`);
    } catch {
      // ignore
    }
    if (seen) return true;
    await sleep(150);
  }
  return false;
}

// ---------------------------------------------------------------------------
// Headless Edge launcher
// ---------------------------------------------------------------------------
let chromiumGpuArgs;
function chromeGpuArgs() {
  if (chromiumGpuArgs) return chromiumGpuArgs;
  chromiumGpuArgs = [];
  if (process.platform !== "linux" || process.env.RENDER_CHROME_GPU === "0") return chromiumGpuArgs;
  try {
    execFileSync("nvidia-smi", ["-L"], { stdio: "ignore", timeout: 5000 });
    chromiumGpuArgs = ["--use-angle=vulkan", "--enable-features=Vulkan"];
  } catch {} // NVIDIA가 없는 리눅스는 Chromium의 기본 경로를 사용한다.
  return chromiumGpuArgs;
}

function launchHeadlessEdge({ edgePath, url, profileDir, port, width, height }) {
  mkdirSync(profileDir, { recursive: true });
  const args = [
    "--headless=new",
    ...chromeGpuArgs(),
    "--mute-audio",
    "--autoplay-policy=no-user-gesture-required",
    `--remote-debugging-port=${port}`,
    `--window-size=${width},${height}`,
    "--hide-scrollbars",
    `--user-data-dir=${profileDir}`,
    "--disable-extensions",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-notifications",
    url,
  ];
  const proc = spawn(edgePath, args, {
    stdio: "ignore",
    windowsHide: true,
  });
  return proc;
}

async function readWebglRenderer(cdp) {
  return cdp.eval(`(() => {
    const canvas = document.createElement("canvas");
    const gl = canvas.getContext("webgl2", { powerPreference: "high-performance" }) ||
      canvas.getContext("webgl", { powerPreference: "high-performance" });
    if (!gl) return { available: false, vendor: "", renderer: "" };
    const debug = gl.getExtension("WEBGL_debug_renderer_info");
    return {
      available: true,
      vendor: String(debug ? gl.getParameter(debug.UNMASKED_VENDOR_WEBGL) : gl.getParameter(gl.VENDOR) || ""),
      renderer: String(debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER) || ""),
    };
  })()`);
}

function assertHardwareWebgl(rendererInfo, context, log) {
  const vendor = String(rendererInfo?.vendor || "unknown");
  const renderer = String(rendererInfo?.renderer || (rendererInfo?.available ? "unknown" : "WebGL 없음"));
  const software = !rendererInfo?.available || SOFTWARE_RENDERER_RE.test(`${vendor} ${renderer}`);
  log(`[gpu] Chromium WebGL renderer: ${renderer}${software ? " (소프트웨어 렌더러)" : ""} · ${context} (vendor: ${vendor})`);
  if (!RENDER_REQUIRE_GPU) return;
  if (software) {
    throw new Error(
      `[gpu] ${context} WebGL이 하드웨어 가속되지 않았습니다: ${renderer}. ` +
        `GPU를 활성화하거나 RENDER_REQUIRE_GPU=0으로 명시적인 CPU fallback을 선택하세요.`,
    );
  }
}

// 자막 줄바꿈 분할 — web/deck-presenter/presenter.js 의 splitCaptionParts 와 같은 규칙.
// 편집기의 비어 있지 않은 한 줄을 렌더 자막 하나로 쓴다.
function splitCaptionParts(text) {
  const raw = String(text || "").trim();
  if (!raw) return [];
  const parts = raw.split(/\n+/).map((piece) => piece.trim()).filter(Boolean);
  return parts.length ? parts : [raw];
}

function padSlide(n) {
  return String(n).padStart(3, "0");
}

function planSlideStillStatesWithEntrance(s, fps, entranceMsRaw) {
  const frameDurationMs = 1000 / Math.max(1, Number(fps) || 24);
  const capped = Math.min(Math.max(0, Number(s.durationSec || 0) * 1000), Math.max(0, Number(entranceMsRaw) || 0));
  const states = [];
  const alignedSpans =
    s.aligned && Array.isArray(s.captionParts) && s.captionParts.length
      ? buildAlignedCaptionSpans(s.captionParts, s.durationSec)
      : null;
  let entranceSec = 0;
  if (capped > 10) {
    const entranceFrameCount = Math.max(1, Math.ceil(capped / frameDurationMs));
    entranceSec = capped / 1000;
    for (let i = 0; i < entranceFrameCount; i += 1) {
      const frameStartMs = i * frameDurationMs;
      const frameEndMs = Math.min(capped, (i + 1) * frameDurationMs);
      states.push({
        kind: "entrance",
        index: i,
        caption: alignedSpans ? captionAtSec(alignedSpans, frameStartMs / 1000) : "",
        durationSec: (frameEndMs - frameStartMs) / 1000,
      });
    }
  }
  const units = (s.units || []).filter((unit) => unit.caption);
  const pushHold = (caption, durationSec) => {
    if (!(durationSec > 0.01)) return;
    states.push({ kind: "hold", caption: caption || "", durationSec });
  };
  if (alignedSpans) {
    for (const span of alignedSpans) {
      const start = Math.max(span.start, entranceSec);
      if (span.end <= start + 0.01) continue;
      pushHold(span.caption, span.end - start);
    }
  } else if (!units.length) {
    pushHold("", Math.max(0, s.durationSec - entranceSec));
  } else {
    const unitTimeScale = Number.isFinite(s.estimatedSec) && s.estimatedSec > 0
      ? s.durationSec / s.estimatedSec
      : 1;
    let cursor = entranceSec;
    for (const unit of units) {
      const rawStart = Math.max(0, Math.min(s.durationSec, (Number(unit.atSec) || 0) * unitTimeScale));
      const rawEnd = Math.max(
        rawStart,
        Math.min(s.durationSec, rawStart + (Number(unit.durSec) || 0) * unitTimeScale),
      );
      if (rawStart > cursor + 0.01) pushHold("", rawStart - cursor);
      const visibleStart = Math.max(cursor, rawStart);
      if (rawEnd > visibleStart + 0.01) {
        const parts = splitCaptionParts(unit.caption);
        const span = rawEnd - visibleStart;
        if (parts.length <= 1) {
          pushHold(unit.caption, span);
        } else {
          const totalChars = parts.reduce((sum, part) => sum + part.length, 0);
          let used = 0;
          for (let pi = 0; pi < parts.length; pi += 1) {
            const share = pi === parts.length - 1 ? span - used : span * (parts[pi].length / totalChars);
            pushHold(parts[pi], share);
            used += share;
          }
        }
      }
      cursor = Math.max(cursor, rawEnd);
      if (cursor >= s.durationSec - 0.01) break;
    }
    if (cursor < s.durationSec - 0.01) pushHold("", s.durationSec - cursor);
  }
  return { states, entranceMs: capped, entranceSec };
}

// ---------------------------------------------------------------------------
// Stage A — slide stills
// ---------------------------------------------------------------------------
function trackFromStates(slide, states, extras = {}) {
  const timeline = (states || []).map((state) => ({
    file: state.file,
    durationSec: state.durationSec,
    caption: state.caption || "",
  }));
  return {
    slide,
    durationSec: extras.durationSec,
    timeline,
    endCard: Boolean(extras.endCard),
    catalog: catalogFromStates(extras.stillsDir, states, extras),
  };
}

async function captureOneSlide(cdp, s, fps, stillsDir, captureScreenshot) {
  await cdp.eval("window.setRenderCaption && window.setRenderCaption(''); true");
  await cdp.eval(`window.goTo(${s.slide - 1}); true`);
  const entranceMsRaw = await readSlideEntranceDurationMs(cdp);
  const planned = planSlideStillStatesWithEntrance(s, fps, entranceMsRaw);
  const frameDurationMs = 1000 / Math.max(1, Number(fps) || 24);
  let lastCaption = "";
  for (const state of planned.states) {
    if (state.kind !== "entrance") continue;
    if (state.caption !== lastCaption) {
      await cdp.eval(
        `window.setRenderCaption && window.setRenderCaption(${JSON.stringify(state.caption || "")}); true`,
      );
      if (state.caption) await sleep(230);
      lastCaption = state.caption;
    }
    await seekSlideEntrance(cdp, state.index * frameDurationMs);
    const fname = path.join(
      stillsDir,
      `slide-${padSlide(s.slide)}-entrance-${String(state.index).padStart(3, "0")}.png`,
    );
    await captureScreenshot(fname, s.slide);
    state.file = fname;
  }
  await stabilizeSlideEntranceEnd(cdp);
  await cdp.eval("window.setRenderCaption && window.setRenderCaption(''); true");
  const finalFile = path.join(stillsDir, `slide-${padSlide(s.slide)}-final.png`);
  await captureScreenshot(finalFile, s.slide);
  const captionFiles = {};
  let captionIndex = 0;
  for (const state of planned.states) {
    if (state.kind !== "hold") continue;
    if (!state.caption) {
      state.file = finalFile;
      continue;
    }
    if (captionFiles[state.caption]) {
      state.file = captionFiles[state.caption];
      continue;
    }
    await cdp.eval(
      `window.setRenderCaption && window.setRenderCaption(${JSON.stringify(state.caption)}); true`,
    );
    await sleep(230);
    const fname = path.join(
      stillsDir,
      `slide-${padSlide(s.slide)}-caption-${String(captionIndex).padStart(2, "0")}.png`,
    );
    await captureScreenshot(fname, s.slide);
    captionFiles[state.caption] = fname;
    state.file = fname;
    captionIndex += 1;
  }
  return {
    ...trackFromStates(s.slide, planned.states, {
      durationSec: s.durationSec,
      stillsDir,
      finalFile,
      entranceMsRaw,
    }),
    entranceMsRaw,
  };
}

function reusedSlideTrack(s, fps, reuseEntry, stillsDir) {
  const planned = planSlideStillStatesWithEntrance(s, fps, reuseEntry.catalog?.entranceMsRaw || 0);
  const timeline = reuseEntry.timeline || rebuildTimelineFromCatalog(planned.states, reuseEntry.catalog, stillsDir);
  if (!timeline) return null;
  return {
    slide: s.slide,
    durationSec: s.durationSec,
    timeline,
    catalog: reuseEntry.catalog,
  };
}

function rebuildEndCardTrack(catalog, stillsDir, slideNumber) {
  const stored = catalog?.timeline;
  if (!Array.isArray(stored) || !stored.length) return null;
  const timeline = [];
  for (const state of stored) {
    const abs = path.isAbsolute(state.file) ? state.file : path.join(stillsDir, state.file);
    if (!existsSync(abs)) return null;
    timeline.push({ file: abs, durationSec: state.durationSec, caption: state.caption || "" });
  }
  return {
    slide: slideNumber,
    durationSec: END_CARD_DURATION_SEC,
    timeline,
    endCard: true,
    catalog,
  };
}

async function captureStills({ edgePath, deckUrl, edgeTmpRoot, stillsDir, width, height, port, fps, plan, noCaptions, log, reusePlan }) {
  const slideTracks = [];
  const catalogs = {};
  const recapture = new Set(
    plan.slides
      .filter((slide) => (reusePlan?.slides?.[String(slide.slide)]?.action || "recapture") === "recapture")
      .map((slide) => slide.slide),
  );
  const needEndCard = (reusePlan?.endCard?.action || "recapture") === "recapture";
  const needBrowser = recapture.size > 0 || needEndCard;

  const attachReused = (s) => {
    const entry = reusePlan?.slides?.[String(s.slide)];
    const track = reusedSlideTrack(s, fps, entry, stillsDir);
    if (!track) return false;
    slideTracks.push(track);
    catalogs[String(s.slide)] = track.catalog;
    const units = (s.units || []).filter((unit) => unit.caption);
    log(
      `[stills] captured slide ${s.slide}/${plan.slides.length} with ${units.length} caption state(s) ` +
        `reused stills (${entry.action}, ${entry.reason})`,
    );
    return true;
  };

  if (!needBrowser) {
    for (const s of plan.slides) {
      if (!attachReused(s)) throw new Error(`[stills] slide ${s.slide} stills reuse failed`);
    }
    const endTrack = rebuildEndCardTrack(reusePlan.endCard.catalog, stillsDir, plan.slides.length + 1);
    if (!endTrack) throw new Error("[stills] end-card reuse failed");
    slideTracks.push(endTrack);
    catalogs.endCard = endTrack.catalog;
    log(`[stills] reused universal end card from previous render`);
    return { timeline: slideTracks.flatMap((track) => track.timeline), slideTracks, catalogs };
  }

  const profileDir = path.join(edgeTmpRoot, `edge-profile-slides-${Date.now()}`);
  // 자막 오버레이는 기본 포함이고, --no-captions 일 때만 ?captions=0 으로 끈다.
  const url = `${deckUrl}?render=slides${
    noCaptions ? "&captions=0" : ""
  }`;
  const proc = launchHeadlessEdge({ edgePath, url, profileDir, port, width, height });
  log(`[stills] launched headless Edge pid=${proc.pid} -> ${url}`);
  log(`[stills] recapture ${recapture.size}/${plan.slides.length} slides; end-card=${needEndCard ? "capture" : "reuse"}`);
  try {
    const target = await waitForCdpPageTarget(port, 20000, url);
    const cdp = await connectCdp(target.webSocketDebuggerUrl);
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    });
    const ready = await waitForPresenterReady(cdp, 30000);
    if (!ready) {
      const page = await cdp.eval("({ url: location.href, title: document.title, state: document.readyState, status: (document.getElementById('deckStatus') || document.getElementById('vrmPresenterStatus'))?.textContent })").catch(() => null);
      const errors = [...cdp.exceptions, ...cdp.consoleMessages.filter((m) => m.type === "error").map((m) => m.text)];
      throw new Error(`[stills] presenter never became ready; page=${JSON.stringify(page)}; errors=${JSON.stringify(errors.slice(-5))}`);
    }
    assertHardwareWebgl(await readWebglRenderer(cdp), "slides", log);
    log("[stills] presenter ready; pausing autoplay");
    await cdp.eval("window.pauseLecture && window.pauseLecture(); true");
    await cdp.eval("window.setRenderCaption && window.setRenderCaption(''); true");
    await sleep(300);

    const timeline = [];
    const captureScreenshot = async (filename, slideNumber) => {
      const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
      writeFileSync(filename, Buffer.from(shot.data, "base64"));
      return filename;
    };
    for (const s of plan.slides) {
      if (!recapture.has(s.slide)) {
        if (!attachReused(s)) {
          recapture.add(s.slide);
        } else {
          continue;
        }
      }
      const captured = await captureOneSlide(cdp, s, fps, stillsDir, captureScreenshot);
      const units = (s.units || []).filter((unit) => unit.caption);
      const entranceFrameCount = captured.timeline.filter((state) => /entrance-\d+\.png$/.test(state.file)).length;
      log(
        `[stills] captured slide ${s.slide}/${plan.slides.length} with ${units.length} caption state(s) ` +
          `and ${entranceFrameCount} entrance frame(s) at ${fps}fps; final frame reused for static intervals`,
      );
      slideTracks.push(captured);
      catalogs[String(s.slide)] = captured.catalog;
      timeline.push(...captured.timeline);
    }
    if (!needEndCard) {
      const endTrack = rebuildEndCardTrack(reusePlan.endCard.catalog, stillsDir, plan.slides.length + 1);
      if (!endTrack) throw new Error("[stills] end-card reuse failed");
      slideTracks.push(endTrack);
      catalogs.endCard = endTrack.catalog;
      log(`[stills] reused universal end card from previous render`);
    } else {
      await cdp.eval(
        "window.setRenderCaption && window.setRenderCaption(''); " +
        "(window.showDeckEndSlide ? window.showDeckEndSlide() : window.showDeckEndCard && window.showDeckEndCard()); true",
      );
      const frameDurationMs = 1000 / Math.max(1, Number(fps) || 24);
      const endEntranceMs = Math.min(END_CARD_DURATION_SEC * 1000, await readSlideEntranceDurationMs(cdp));
      const endEntranceFrameCount = endEntranceMs > 10 ? Math.max(1, Math.ceil(endEntranceMs / frameDurationMs)) : 0;
      const endStates = [];
      for (let i = 0; i < endEntranceFrameCount; i += 1) {
        const frameStartMs = i * frameDurationMs;
        const frameEndMs = Math.min(endEntranceMs, (i + 1) * frameDurationMs);
        await seekSlideEntrance(cdp, frameStartMs);
        const fname = path.join(stillsDir, "end-card-entrance-" + String(i).padStart(3, "0") + ".png");
        await captureScreenshot(fname, "end-card");
        endStates.push({ kind: "entrance", index: i, caption: "", file: fname, durationSec: (frameEndMs - frameStartMs) / 1000 });
      }
      await stabilizeSlideEntranceEnd(cdp);
      const endCardFile = path.join(stillsDir, "end-card.png");
      await captureScreenshot(endCardFile, "end-card");
      endStates.push({
        kind: "hold",
        caption: "",
        file: endCardFile,
        durationSec: Math.max(0, END_CARD_DURATION_SEC - endEntranceMs / 1000),
      });
      const endTrack = trackFromStates(plan.slides.length + 1, endStates, {
        durationSec: END_CARD_DURATION_SEC,
        stillsDir,
        finalFile: endCardFile,
        entranceMsRaw: endEntranceMs,
        endCard: true,
      });
      endTrack.endCard = true;
      slideTracks.push(endTrack);
      catalogs.endCard = endTrack.catalog;
      log(
        `[stills] captured universal end card (${END_CARD_DURATION_SEC}s, silent): ` +
          `${endEntranceFrameCount} entrance frame(s) at ${fps}fps; final frame reused`,
      );
    }
    return { timeline, slideTracks, catalogs };
  } finally {
    killProcessTree(proc.pid);
    await sleep(500);
  }
}

async function seekSlideEntrance(cdp, timeMs) {
  const targetMs = JSON.stringify(Math.max(0, Number(timeMs) || 0));
  await cdp.eval(
    `(async () => {
      const timeMs = ${targetMs};
      for (const animation of document.getAnimations()) {
        const target = animation.effect?.target;
        if (!target?.classList?.contains("slide-entrance-item")) continue;
        try {
          animation.pause();
          animation.currentTime = timeMs;
        } catch {}
      }
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      return true;
    })()`,
    true,
  );
}

async function stabilizeSlideEntranceEnd(cdp) {
  await cdp.eval(
    `(async () => {
      for (const element of document.querySelectorAll(".slide-entrance-item")) {
        // Removing only the animation leaves any static transform/layout
        // styles intact while making opacity deterministic. Do not assign a
        // transform here: some slide visuals use a static transform of their
        // own and must retain it in the final frame.
        element.style.animation = "none";
        element.style.opacity = "1";
      }
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      return true;
    })()`,
    true,
  );
}

async function readSlideEntranceDurationMs(cdp) {
  const duration = await cdp.eval(`(() => {
    const explicit = Number(document.getElementById("slide")?.dataset?.entranceDurationMs || 0);
    if (Number.isFinite(explicit) && explicit > 0) return explicit;
    const toMs = (value) => {
      const raw = String(value || "").trim();
      if (raw.endsWith("ms")) return Number.parseFloat(raw) || 0;
      if (raw.endsWith("s")) return (Number.parseFloat(raw) || 0) * 1000;
      return Number.parseFloat(raw) || 0;
    };
    const list = (value) => String(value || "").split(",").map((item) => item.trim());
    return [...document.querySelectorAll(".slide-entrance-item")].reduce((max, element) => {
      const style = getComputedStyle(element);
      const names = list(style.animationName);
      const delays = list(style.animationDelay);
      const durations = list(style.animationDuration);
      let elementMax = 0;
      for (let index = 0; index < Math.max(names.length, delays.length, durations.length); index += 1) {
        if (names[index] === "none") continue;
        const delay = toMs(delays[index] || delays[0]);
        const duration = toMs(durations[index] || durations[0]);
        elementMax = Math.max(elementMax, delay + duration);
      }
      return Math.max(max, elementMax);
    }, 0);
  })()`);
  return Number.isFinite(Number(duration)) ? Number(duration) : 0;
}

// ---------------------------------------------------------------------------
// ffmpeg assembly stages
// ---------------------------------------------------------------------------
// macOS VideoToolbox 하드웨어 H.264 인코더 사용 가능 여부를 실제 인코드로 프로브한다.
let _videoToolboxProbe = null;
function videoToolboxAvailable() {
  if (_videoToolboxProbe !== null) return _videoToolboxProbe;
  if (process.platform !== "darwin" || process.env.RENDER_NO_GPU) {
    _videoToolboxProbe = false;
    return false;
  }
  try {
    execFileSync(
      FFMPEG,
      [
        "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=black:s=1280x720:d=0.2",
        "-c:v", "h264_videotoolbox", "-allow_sw", "0", "-f", "null", "-",
      ],
      { windowsHide: true, stdio: "ignore" },
    );
    _videoToolboxProbe = true;
  } catch {
    _videoToolboxProbe = false;
  }
  return _videoToolboxProbe;
}

// GPU(NVENC) 인코더 사용 가능 여부를 한 번만 실제 인코드로 프로브하고 캐시한다.
// 드라이버/세션 문제로 실패할 수 있으므로, 존재 여부가 아니라 실제 성공을 기준으로 판단.
let _nvencProbe = null;
function nvencAvailable() {
  if (_nvencProbe !== null) return _nvencProbe;
  if (process.env.RENDER_NO_GPU) {
    _nvencProbe = false;
    return false;
  }
  try {
    // 프로브 프레임은 NVENC 최소 크기(128x128는 미달)를 넘겨 720p 로 한다.
    execFileSync(
      FFMPEG,
      ["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=black:s=1280x720:d=0.2",
        "-c:v", "h264_nvenc", "-f", "null", "-"],
      { windowsHide: true, stdio: "ignore" },
    );
    _nvencProbe = true;
  } catch {
    _nvencProbe = false;
  }
  return _nvencProbe;
}

// 영상 인코드 플래그. macOS는 VideoToolbox, NVIDIA는 NVENC를 우선한다.
// GPU를 기본 요구하므로 하드웨어 인코더가 없을 때는 조용히 libx264로
// 내려가지 않고 즉시 실패시켜 사용자가 CPU 렌더를 놓치지 않게 한다.
function videoEncodeArgs(crf, { fast = false } = {}) {
  if (videoToolboxAvailable()) {
    return [
      "-c:v", "h264_videotoolbox", "-allow_sw", "0", "-realtime", "0",
      "-profile:v", "high", "-q:v", fast ? "60" : "65", "-pix_fmt", "yuv420p",
    ];
  }
  if (nvencAvailable()) {
    return ["-c:v", "h264_nvenc", "-preset", fast ? "p4" : "p5", "-rc", "vbr", "-cq", String(crf + 2), "-b:v", "0", "-pix_fmt", "yuv420p"];
  }
  if (RENDER_REQUIRE_GPU) {
    throw new Error(
      "[gpu] 사용 가능한 하드웨어 영상 인코더가 없습니다 (VideoToolbox/NVENC). " +
        "GPU 렌더를 위해 환경을 확인하거나 RENDER_REQUIRE_GPU=0으로 CPU fallback을 명시하세요.",
    );
  }
  return ["-c:v", "libx264", "-preset", fast ? "veryfast" : "medium", "-crf", String(crf), "-pix_fmt", "yuv420p"];
}

function videoEncoderLabel() {
  if (videoToolboxAvailable()) return "GPU/videotoolbox";
  if (nvencAvailable()) return "GPU/nvenc";
  return RENDER_REQUIRE_GPU ? "GPU unavailable" : "CPU/x264 (explicit fallback)";
}

// 새 Supertonic TTS는 생성 단계에서 -15.5 LUFS로 정규화한다.
// 기존/외부 오디오는 기존 보정값을 유지하며, 환경변수로 화자별 게인을 덮어쓸 수 있다.
const LEGACY_SPEAKER_GAIN_DB = {
  vrm1: 1.0,
  vrm2: 13.5,
  vrm3: 0,
};
const NORMALIZED_SPEAKER_GAIN_DB = {
  vrm1: 0,
  vrm2: 0,
  vrm3: 0,
};
const FINAL_TRUE_PEAK_DB = Number(process.env.RENDER_TRUE_PEAK_DB ?? "-1.5");
const FINAL_LIMITER_LEVEL = Math.pow(10, FINAL_TRUE_PEAK_DB / 20).toFixed(4);

function speakerGainDb(speaker, audioDir) {
  if (speaker) {
    const envValue = process.env[`RENDER_GAIN_${speaker.toUpperCase()}_DB`];
    if (envValue !== undefined) {
      const parsed = Number(envValue);
      if (Number.isFinite(parsed)) return parsed;
    }
  }
  const gains = existsSync(path.join(audioDir, ".tts-volume"))
    ? NORMALIZED_SPEAKER_GAIN_DB
    : LEGACY_SPEAKER_GAIN_DB;
  return gains[speaker] || 0;
}

function buildAudioTrack(plan, deckDir, audioPath, soloSpeaker, log) {
  // 재생할 오디오 조각 목록. 듀얼이면 슬라이드의 발화(segments)를 각 오프셋(slide.startSec +
  // seg.atSec)에, 단일이면 슬라이드 mp3 하나를 slide.startSec 에 배치한다.
  // 단일 모드에서도 그 덱의 화자(soloSpeaker: vrm1|vrm2|vrm3)로 같은 음량 보정을 적용한다.
  const clips = [];
  for (const s of plan.slides) {
    const base = Math.max(0, s.startSec || 0);
    if (Array.isArray(s.segments) && s.segments.length) {
      for (const seg of s.segments) {
        clips.push({
          file: path.resolve(deckDir, seg.audioUrl),
          offsetMs: Math.max(0, Math.round((base + (seg.atSec || 0)) * 1000)),
          speaker: seg.speaker || null,
        });
      }
    } else if (s.audioUrl) {
      clips.push({ file: path.resolve(deckDir, s.audioUrl), offsetMs: Math.round(base * 1000), speaker: soloSpeaker || null });
    }
  }

  const inputs = [];
  const filterParts = [];
  const mixLabels = [];
  const audioDir = path.join(deckDir, "audio");
  const normalized = existsSync(path.join(audioDir, ".tts-volume"));
  clips.forEach((c, i) => {
    inputs.push("-i", c.file);
    const gain = speakerGainDb(c.speaker, audioDir);
    const vol = gain ? `,volume=${gain}dB` : "";
    filterParts.push(
      `[${i}:a]adelay=${c.offsetMs}:all=1${vol},aformat=sample_rates=44100:channel_layouts=stereo[a${i}]`,
    );
    mixLabels.push(`[a${i}]`);
  });
  const silentIndex = clips.length;
  inputs.push(
    "-f",
    "lavfi",
    "-t",
    String(plan.total + END_CARD_DURATION_SEC),
    "-i",
    "anullsrc=channel_layout=stereo:sample_rate=44100",
  );
  filterParts.push(`[${silentIndex}:a]aformat=sample_rates=44100:channel_layouts=stereo[asilent]`);
  mixLabels.push("[asilent]");
  const filterComplex =
    filterParts.join(";") +
    `;${mixLabels.join("")}amix=inputs=${clips.length + 1}:normalize=0,` +
    `alimiter=limit=${FINAL_LIMITER_LEVEL}:attack=5:release=50:level=false[aout]`;
  const args = [
    "-y",
    ...inputs,
    "-filter_complex",
    filterComplex,
    "-map",
    "[aout]",
    "-c:a",
    "aac",
    "-b:a",
    "192k",
    audioPath,
  ];
  const gains = [...new Set(clips.map((clip) => `${clip.speaker || "default"}:${speakerGainDb(clip.speaker, audioDir)}dB`))];
  log(
    `[audio] building audio.m4a from ${clips.length} clip(s); gains=${gains.join(", ")}; ` +
      `reference=${normalized ? "-15.5 LUFS (normalized TTS)" : "legacy speaker gains"}; limiter=${FINAL_TRUE_PEAK_DB} dB`,
  );
  execFileSync(FFMPEG, args, { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
  log(`[audio] built: ${audioPath} (last ${END_CARD_DURATION_SEC}s are silent)`);
  return plan.slides.map((s) => ({ slide: s.slide, offsetMs: Math.round((s.startSec || 0) * 1000) }));
}

function concatFileLine(filePath) {
  return `file '${toFfmpegPath(filePath).replace(/'/g, "'\\''")}'`;
}

function writeFrameConcatList(timeline, listPath) {
  if (!timeline?.length) throw new Error(`empty slide timeline: ${listPath}`);
  const lines = ["ffconcat version 1.0"];
  timeline.forEach((state) => {
    lines.push(concatFileLine(state.file));
    lines.push(`duration ${Number(state.durationSec).toFixed(6)}`);
  });
  lines.push(concatFileLine(timeline[timeline.length - 1].file));
  writeFileSync(listPath, lines.join("\n") + "\n");
}

function buildSlideVideoClip(track, fps, outPath, scratchRoot, log) {
  const key = String(track.slide).padStart(3, "0");
  const listPath = path.join(scratchRoot, `slide-${key}-video-concat.txt`);
  writeFrameConcatList(track.timeline, listPath);
  const frameCount = Math.max(1, Math.round(track.renderDurationSec * fps));
  const args = [
    "-y",
    "-f",
    "concat",
    "-safe",
    "0",
    "-i",
    listPath,
    "-r",
    String(fps),
    ...videoEncodeArgs(18, { fast: true }),
    "-frames:v",
    String(frameCount),
    outPath,
  ];
  execFileSync(FFMPEG, args, { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
  log(`[slides] slide ${track.slide}: video clip ${track.renderDurationSec.toFixed(3)}s (${frameCount} frames)`);
}

function concatEncodedClips(clips, outPath, listPath, label, log) {
  if (!clips.length) throw new Error(`no clips to concatenate: ${label}`);
  const lines = clips.map(concatFileLine);
  writeFileSync(listPath, lines.join("\n") + "\n");
  const args = [
    "-y",
    "-f",
    "concat",
    "-safe",
    "0",
    "-i",
    listPath,
    "-c",
    "copy",
    "-avoid_negative_ts",
    "make_zero",
    outPath,
  ];
  log(`[slides] concatenating ${label} (${clips.length} per-slide clip(s))`);
  execFileSync(FFMPEG, args, { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
  log(`[slides] concatenated ${label}: ${outPath}`);
}

async function concatPerSlideAvClips(clips, outPath, totalSec, log) {
  if (!clips.length) throw new Error("no per-slide A/V clips to concatenate");
  const inputs = clips.flatMap((file) => ["-i", file]);
  const resetTimestamps = clips.flatMap((_, index) => [
    `[${index}:v:0]setpts=PTS-STARTPTS[v${index}]`,
    `[${index}:a:0]asetpts=PTS-STARTPTS[a${index}]`,
  ]);
  const labels = clips.map((_, index) => `[v${index}][a${index}]`).join("");
  const filterComplex = [
    ...resetTimestamps,
    `${labels}concat=n=${clips.length}:v=1:a=1[outv][outa]`,
  ].join(";");
  const args = [
    "-y",
    ...inputs,
    "-filter_complex",
    filterComplex,
    "-map",
    "[outv]",
    "-map",
    "[outa]",
    "-fps_mode",
    "cfr",
    ...videoEncodeArgs(18),
    "-c:a",
    "aac",
    "-b:a",
    "192k",
    "-ar",
    "44100",
    "-ac",
    "2",
    "-t",
    String(totalSec),
    outPath,
  ];
  log(
    `[slides] concatenating per-slide A/V units (${clips.length} clip(s)) ` +
      `with one final GPU encode (${videoEncoderLabel()})`,
  );
  await runFfmpegWithProgress(args, totalSec, "[slides A/V]", log);
  log(`[slides] concatenated per-slide A/V master: ${outPath}`);
}

function buildSlideAudioClip({ track, slide, deckDir, audioDir, soloSpeaker, outPath, log }) {
  const targetDuration = String(track.renderDurationSec);
  const segments = Array.isArray(slide?.segments) ? slide.segments : [];
  if (!segments.length && slide?.audioUrl) {
    const audioFile = path.resolve(deckDir, slide.audioUrl);
    const gain = speakerGainDb(soloSpeaker, audioDir);
    const filters = [
      ...(gain ? [`volume=${gain}dB`] : []),
      "aformat=sample_rates=44100:channel_layouts=stereo",
      "apad",
      `alimiter=limit=${FINAL_LIMITER_LEVEL}:attack=5:release=50:level=false`,
    ];
    const args = [
      "-y",
      "-i",
      audioFile,
      "-af",
      filters.join(","),
      "-t",
      targetDuration,
      "-ar",
      "44100",
      "-ac",
      "2",
      "-c:a",
      "aac",
      "-b:a",
      "192k",
      outPath,
    ];
    execFileSync(FFMPEG, args, { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] });
    return;
  }

  if (!segments.length) {
    execFileSync(
      FFMPEG,
      [
        "-y",
        "-f",
        "lavfi",
        "-t",
        targetDuration,
        "-i",
        "anullsrc=channel_layout=stereo:sample_rate=44100",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        outPath,
      ],
      { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] },
    );
    return;
  }

  const inputs = [];
  const filterParts = [];
  const labels = [];
  for (const [index, segment] of segments.entries()) {
    const file = path.resolve(deckDir, segment.audioUrl);
    inputs.push("-i", file);
    const gain = speakerGainDb(segment.speaker || null, audioDir);
    const vol = gain ? `,volume=${gain}dB` : "";
    filterParts.push(
      `[${index}:a]adelay=${Math.max(0, Math.round((segment.atSec || 0) * 1000))}:all=1${vol},` +
        `aformat=sample_rates=44100:channel_layouts=stereo[a${index}]`,
    );
    labels.push(`[a${index}]`);
  }
  filterParts.push(
    `${labels.join("")}amix=inputs=${segments.length}:normalize=0,apad,` +
      `alimiter=limit=${FINAL_LIMITER_LEVEL}:attack=5:release=50:level=false[aout]`,
  );
  execFileSync(
    FFMPEG,
    [
      "-y",
      ...inputs,
      "-filter_complex",
      filterParts.join(";"),
      "-map",
      "[aout]",
      "-t",
      targetDuration,
      "-ar",
      "44100",
      "-ac",
      "2",
      "-c:a",
      "aac",
      "-b:a",
      "192k",
      outPath,
    ],
    { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] },
  );
  log(`[audio] slide ${track.slide}: mixed ${segments.length} segment(s)`);
}

function muxSlideVideoAudio(videoPath, audioPath, durationSec, outPath) {
  // AAC carries one priming packet before timestamp zero. `make_zero` shifts
  // the video forward by that packet (1024 samples / 23.2ms) on every slide,
  // and the delay accumulates after concatenation. Preserve each input's zero
  // start here; concatPerSlideAvClips resets decoded timestamps explicitly.
  execFileSync(
    FFMPEG,
    [
      "-y",
      "-i",
      videoPath,
      "-i",
      audioPath,
      "-map",
      "0:v:0",
      "-map",
      "1:a:0",
      "-c:v",
      "copy",
      "-c:a",
      "copy",
      "-t",
      String(durationSec),
      outPath,
    ],
    { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] },
  );
}

async function buildPerSlideMedia({ slideTracks, plan, deckDir, scratchRoot, fps, soloSpeaker, slidesVideoPath, audioPath, slidesAvPath, log, reusePlan }) {
  const clipDir = path.join(scratchRoot, "slide-clips");
  mkdirSync(clipDir, { recursive: true });
  const legacyAvConcatList = path.join(scratchRoot, "slides-with-audio-concat.txt");
  if (existsSync(legacyAvConcatList)) unlinkSync(legacyAvConcatList);
  const slidesByNumber = new Map(plan.slides.map((slide) => [slide.slide, slide]));
  const videoClips = [];
  const audioClips = [];
  const avClips = [];
  const offsets = [];
  let totalSec = 0;

  for (const track of slideTracks) {
    // Each clip has an integer number of output frames. Audio is padded or
    // trimmed to the same boundary, so no sub-frame error can accumulate
    // across the deck.
    track.renderDurationSec = Math.max(1 / fps, Math.ceil(track.durationSec * fps - 1e-9) / fps);
    const key = String(track.slide).padStart(3, "0");
    const paths = slideClipPaths(clipDir, track.slide);
    const reuseAction = track.endCard
      ? (reusePlan?.endCard?.action === "reuse" ? "reuse-clip" : "rebuild-from-stills")
      : reusePlan?.slides?.[String(track.slide)]?.action;
    const canReuseClip =
      reuseAction === "reuse-clip" &&
      existsSync(paths.video) &&
      existsSync(paths.audio) &&
      existsSync(paths.av);

    if (canReuseClip) {
      log(`[slides] slide ${track.slide}: reused encoded clip ${track.renderDurationSec.toFixed(3)}s`);
    } else {
      buildSlideVideoClip(track, fps, paths.video, scratchRoot, log);
      buildSlideAudioClip({
        track,
        slide: slidesByNumber.get(track.slide),
        deckDir,
        audioDir: path.join(deckDir, "audio"),
        soloSpeaker,
        outPath: paths.audio,
        log,
      });
      muxSlideVideoAudio(paths.video, paths.audio, track.renderDurationSec, paths.av);
    }
    videoClips.push(paths.video);
    audioClips.push(paths.audio);
    avClips.push(paths.av);

    if (!track.endCard) {
      offsets.push({ slide: track.slide, offsetMs: Math.round(totalSec * 1000) });
    }
    totalSec += track.renderDurationSec;
  }

  concatEncodedClips(
    videoClips,
    slidesVideoPath,
    path.join(scratchRoot, "slides-concat.txt"),
    "slides.mp4",
    log,
  );
  concatEncodedClips(
    audioClips,
    audioPath,
    path.join(scratchRoot, "audio-concat.txt"),
    "audio.m4a",
    log,
  );
  {
    // The per-slide A/V files are the canonical source. Decode them together
    // with the concat filter so MP4/AAC priming metadata cannot make the next
    // slide start from a different timestamp than its narration. The separate
    // slides.mp4 and audio.m4a above remain useful inspection artifacts.
    await concatPerSlideAvClips(avClips, slidesAvPath, totalSec, log);
  }
  return { offsets, totalSec, slidesAvPath };
}

function muxSlidesWithAudio({ slidesVideoPath, audioPath, total, outPath, log }) {
  const args = [
    "-y",
    "-i",
    slidesVideoPath,
    "-i",
    audioPath,
    "-map",
    "0:v:0",
    "-map",
    "1:a:0",
    ...videoEncodeArgs(19),
    "-c:a",
    "copy",
    "-t",
    String(total),
    outPath,
  ];
  log(`[합성] 캐릭터 없음 — 슬라이드 애니메이션 + 오디오 합성 시작 (${videoEncoderLabel()})`);
  return runFfmpegWithProgress(args, total, "[합성]", log).then(() => {
    log(`[합성] 완료: ${outPath}`);
  });
}

function trimMuxedVideo({ sourcePath, total, outPath, log }) {
  const duration = Number(total);
  if (!Number.isFinite(duration) || duration <= 0) {
    throw new Error(`invalid trim duration: ${total}`);
  }
  const args = [
    "-y",
    "-i",
    sourcePath,
    "-map",
    "0:v:0",
    "-map",
    "0:a:0",
    "-c",
    "copy",
    "-t",
    duration.toFixed(6),
    "-avoid_negative_ts",
    "make_zero",
    outPath,
  ];
  log(`[합성] 테스트 구간만 per-slide MP4에서 잘라냅니다 (${duration.toFixed(3)}s)`);
  return runFfmpegWithProgress(args, duration, "[합성]", log).then(() => {
    log(`[합성] 완료: ${outPath}`);
  });
}

function runFfmpegWithProgress(args, totalSec, label, log) {
  return new Promise((resolve, reject) => {
    const proc = spawn(
      FFMPEG,
      ["-progress", "pipe:1", "-nostats", "-loglevel", "warning", ...args],
      { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] },
    );
    let stderrBuf = "";
    let lastPct = -10;
    proc.stdout.on("data", (chunk) => {
      const text = chunk.toString();
      let match;
      let timeUs = null;
      const re = /out_time_ms=(\d+)/g;
      while ((match = re.exec(text))) timeUs = Number(match[1]);
      if (timeUs !== null && totalSec > 0) {
        const doneSec = timeUs / 1e6; // key is misnamed: value is microseconds
        const pct = Math.min(100, (doneSec / totalSec) * 100);
        if (pct - lastPct >= 3) {
          lastPct = pct;
          log(
            `${label} ${formatElapsed(doneSec * 1000)} / ${formatElapsed(totalSec * 1000)} (${pct.toFixed(0)}%)`,
          );
        }
      }
    });
    proc.stderr.on("data", (c) => {
      stderrBuf += c.toString();
      if (stderrBuf.length > 8000) stderrBuf = stderrBuf.slice(-8000);
    });
    proc.on("error", reject);
    proc.on("close", (code) => {
      if (code === 0) resolve();
      else reject(new Error(`ffmpeg exited ${code}: ${stderrBuf.slice(-2000)}`));
    });
  });
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------
async function main() {
  const args = parseArgs(process.argv.slice(2));
  if (!args.deckName) {
    printUsage();
    process.exit(1);
  }
  if (!args.port) args.port = await findAvailablePort();

  const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  const deckDir = path.join(repoRoot, "decks", args.deckName);
  if (!existsSync(deckDir)) throw new Error(`deck dir not found: ${deckDir}`);

  let outPath = args.out ? path.resolve(args.out) : path.join(deckDir, `lecture-${args.deckName}.mp4`);
  // Never overwrite an existing video — append -v2, -v3, ... instead.
  if (existsSync(outPath)) {
    const dir = path.dirname(outPath);
    const ext = path.extname(outPath);
    const base = path.basename(outPath, ext);
    let version = 2;
    while (existsSync(path.join(dir, `${base}-v${version}${ext}`))) version += 1;
    outPath = path.join(dir, `${base}-v${version}${ext}`);
    console.log(`[출력] 기존 파일 존재 → ${path.basename(outPath)} 로 저장합니다`);
  }
  mkdirSync(path.dirname(outPath), { recursive: true });

  const scratchRoot = args.scratch
    ? path.resolve(args.scratch)
    : path.join(deckDir, "assets", "render");
  mkdirSync(scratchRoot, { recursive: true });
  const stillsDir = path.join(scratchRoot, "stills");
  mkdirSync(stillsDir, { recursive: true });
  // Keep the browser profile with the rest of the
  // deck's render evidence so a failed or reused render is self-contained.
  const edgeTmpRoot = path.join(scratchRoot, "edge-runtime");
  mkdirSync(edgeTmpRoot, { recursive: true });

  const logPath = path.join(scratchRoot, `render-${args.deckName}.log`);
  const logFd = openSync(logPath, "a");
  const scriptStart = Date.now();
  function log(msg) {
    const line = `[+${formatElapsed(Date.now() - scriptStart)}] ${msg}`;
    console.log(line);
    // 네트워크 드라이브(SMB) 등에서는 openSync(append)+writeSync가 EBADF로 실패할 수 있다.
    // 로그 파일 기록은 부가 기능이므로 실패해도 콘솔 로그로 충분 — 렌더를 중단시키지 않는다.
    try {
      writeSync(logFd, line + "\n");
    } catch {}
  }

  const plan = parseLecturePlan(deckDir);
  // 재사용 지문·매니페스트 호환을 위해 예전 «캐릭터 없음» 값을 그대로 기록한다.
  const renderLayout = "none";
  resolveNarration(plan, deckDir);
  alignPlanDurationsToAudio(plan, deckDir, log);
  if (args.testSeconds) {
    // The test output is a prefix of the normal timeline. Avoid capturing or
    // encoding slides that cannot appear in that prefix.
    const horizon = Number(args.testSeconds) + END_CARD_DURATION_SEC;
    plan.slides = plan.slides.filter((slide) => slide.startSec < horizon);
    plan.total = plan.slides.reduce((sum, slide) => sum + slide.durationSec, 0);
  }
  log(
    `parsed ${plan.planPath}: ${plan.slides.length} slides, total=${plan.total.toFixed(3)}s (${formatElapsed(
      plan.total * 1000,
    )})`,
  );
  const slideRenderManifestPath = path.join(scratchRoot, "slide-render-manifest.json");
  const clipDir = path.join(scratchRoot, "slide-clips");
  const previousManifest = loadReuseManifest(slideRenderManifestPath);
  const reusePlan = createReusePlan({
    deckDir,
    repoRoot,
    plan,
    layout: renderLayout,
    fps: args.fps,
    width: args.width,
    height: args.height,
    noCaptions: args.noCaptions,
    contract: SLIDE_RENDER_CONTRACT,
    extraSharedFiles: [path.join(repoRoot, "web/deck-presenter/presenter.js")],
    stillsDir,
    clipDir,
    previousManifest,
    needAv: true,
    planStillStates: (slide, fps, entranceMsRaw) => planSlideStillStatesWithEntrance(slide, fps, entranceMsRaw),
  });
  const frameAlignedPlanTotal = plan.slides.reduce(
    (sum, slide) => sum + Math.max(1 / args.fps, Math.ceil(slide.durationSec * args.fps - 1e-9) / args.fps),
    0,
  );
  const outputTotalSec = args.testSeconds
    ? Number(args.testSeconds) + END_CARD_DURATION_SEC
    : frameAlignedPlanTotal + END_CARD_DURATION_SEC;

  const deckUrl = `${args.devServer}/decks/${args.deckName}/`;
  const edgePath = resolveEdgePath(args.edgePath);
  log(`using edge: ${edgePath}`);
  log(`using isolated CDP port: ${args.port}`);
  log(`dev server: ${deckUrl}`);

  let failed = false;
  try {
    const encoder = videoEncoderLabel();
    if (RENDER_REQUIRE_GPU && !encoder.startsWith("GPU/")) {
      throw new Error(`[gpu] 하드웨어 영상 인코더를 선택하지 못했습니다: ${encoder}`);
    }
    log(`[gpu] WebGL + video encoder required=${RENDER_REQUIRE_GPU}; FFmpeg encoder=${encoder}`);
    // 장 단위 지문으로 스틸/클립 재사용을 판정한다. --reuse-scratch 는 전부
    // 그대로일 때 최종 concat 산출물까지 건너뛰는 빠른 경로로만 쓴다.
    const slidesVideoPath = path.join(scratchRoot, "slides.mp4");
    const audioPath = path.join(scratchRoot, "audio.m4a");
    const slidesAvPath = path.join(scratchRoot, "slides-with-audio.mp4");
    const legacyAvConcatList = path.join(scratchRoot, "slides-with-audio-concat.txt");
    if (existsSync(legacyAvConcatList)) unlinkSync(legacyAvConcatList);
    log("[reuse]\n" + summarizeReusePlan(reusePlan).split("\n").map((line) => `  ${line}`).join("\n"));
    const canReuseScratch =
      args.reuseScratch &&
      reusePlan.allClipsReusable &&
      existsSync(slidesVideoPath) &&
      existsSync(audioPath) &&
      existsSync(slidesAvPath);
    let stillsResult = null;
    let offsets = null;
    let perSlideMedia = null;

    if (canReuseScratch) {
      log("━━ [1/4] ♻ 스크래치 재사용 — 기존 per-slide MP4 · audio.m4a 사용(스틸/클립 재작업 생략) ━━");
    } else {
      const recaptureCount = reusePlan.counts.recapture;
      log(
        `━━ [1/4] 슬라이드 스틸 캡처 — ${plan.slides.length}장 중 ${recaptureCount}장 재촬영, ` +
          `${reusePlan.counts.rebuild + reusePlan.counts.reuseClip}장 스틸 재사용 ━━`,
      );
      stillsResult = await captureStills({
        edgePath,
        deckUrl,
        edgeTmpRoot,
        stillsDir,
        width: args.width,
        height: args.height,
        port: args.port,
        fps: args.fps,
        plan,
        noCaptions: args.noCaptions,
        log,
        reusePlan,
      });
    }

    if (!canReuseScratch) {
      log("━━ [3/4] 슬라이드별 MP4·오디오 클립 생성 및 통합 ━━");
      perSlideMedia = await buildPerSlideMedia({
        slideTracks: stillsResult.slideTracks,
        plan,
        deckDir,
        scratchRoot,
        fps: args.fps,
        soloSpeaker: null,
        slidesVideoPath,
        audioPath,
        slidesAvPath,
        log,
        reusePlan,
      });
      offsets = perSlideMedia.offsets;
      const manifestSlides = {};
      for (const slide of plan.slides) {
        const planned = reusePlan.slides[String(slide.slide)];
        const catalog = stillsResult.catalogs?.[String(slide.slide)] || planned?.catalog;
        manifestSlides[String(slide.slide)] = {
          visualHash: planned.visualHash,
          captionHash: planned.captionHash,
          audioHash: planned.audioHash,
          catalog,
        };
      }
      writeFileSync(
        slideRenderManifestPath,
        JSON.stringify(
          {
            contract: SLIDE_RENDER_CONTRACT,
            fingerprintVersion: reusePlan.fingerprintVersion,
            deckName: args.deckName,
            layout: renderLayout,
            fps: Number(args.fps),
            width: Number(args.width),
            height: Number(args.height),
            noCaptions: Boolean(args.noCaptions),
            sharedVisualHash: reusePlan.sharedVisualHash,
            slides: manifestSlides,
            endCard: { catalog: stillsResult.catalogs?.endCard || reusePlan.endCard.catalog },
          },
          null,
          2,
        ) + "\n",
      );
      log(`[slides] render contract recorded: ${SLIDE_RENDER_CONTRACT}`);
    }

    log("━━ [4/4] 최종 합성 ━━");
    {
      const sourceAvPath = perSlideMedia?.slidesAvPath || slidesAvPath;
      const sourceDuration = mediaDurationSec(sourceAvPath);
      if (!Number.isFinite(sourceDuration)) {
        throw new Error(`per-slide A/V source duration unavailable: ${sourceAvPath}`);
      }
      if (args.testSeconds) {
        await trimMuxedVideo({
          sourcePath: sourceAvPath,
          total: Math.min(outputTotalSec, sourceDuration),
          outPath,
          log,
        });
      } else {
        copyFileSync(sourceAvPath, outPath);
        log(`[합성] per-slide MP4 통합본을 최종 출력으로 사용: ${outPath} (${sourceDuration.toFixed(3)}s)`);
        log(`[합성] 완료: ${outPath}`);
      }
    }

    // ---- summary -----------------------------------------------------
    let sizeBytes = 0;
    try {
      sizeBytes = statSync(outPath).size;
    } catch {}
    log("=== SUMMARY ===");
    log(`deck: ${args.deckName}`);
    log(`output: ${outPath} (${(sizeBytes / (1024 * 1024)).toFixed(1)} MiB)`);
    log(`slides: ${plan.slides.length}, plan total: ${plan.total.toFixed(2)}s`);
    if (offsets) {
      log("per-slide frame-aligned offsets used for audio/video (ms):");
      for (const o of offsets) {
        log(`  slide ${String(o.slide).padStart(2, "0")}: ${o.offsetMs} ms`);
      }
    }
    log("reusable merge command (after rendering multiple decks with this tool):");
    log(
      `  ffmpeg -f concat -safe 0 -i merge-list.txt -c copy combined.mp4   # merge-list.txt: file 'lecture-001-bip110.mp4' / file 'lecture-002-fullnode.mp4' / ...`,
    );

    if (sizeBytes <= 0) {
      throw new Error(`output mp4 was not written (or is empty): ${outPath}`);
    }
  } catch (err) {
    failed = true;
    log(`FAILED: ${err && err.stack ? err.stack : err}`);
    throw err;
  } finally {
    if (!failed) log(`keeping render intermediates: ${scratchRoot}`);
    else log(`FAILED — keeping render intermediates for debugging: ${scratchRoot}`);
    closeSync(logFd);
  }
}

main()
  .then(() => {
    // Belt-and-suspenders: force a clean exit even if some handle (a CDP
    // WebSocket, a stray timer) is still technically open.
    process.exit(0);
  })
  .catch((err) => {
    console.error("FATAL:", err && err.stack ? err.stack : err);
    process.exit(1);
  });
