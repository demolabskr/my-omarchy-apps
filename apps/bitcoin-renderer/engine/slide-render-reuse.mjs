#!/usr/bin/env node
// Per-slide render reuse: content fingerprints decide whether to recapture
// stills, rebuild a clip from existing PNGs, or reuse the encoded clip.
//
// A slide has three fingerprints:
//   visual  — that slide's object (minus authoring-only fields) + image bytes
//             + the slides.js renderer (everything except the slides array)
//   caption — ordered caption strings that get baked into stills (no timings)
//   audio   — mp3 bytes for that slide
// Shared chrome (CSS, index, presenter, layout, fps, captions on/off) is a
// deck-wide hash. If it changes, every slide is recaptured.

import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const SKIP_SLIDE_FIELDS = new Set(["imagePrompt"]);
const FINGERPRINT_VERSION = "slide-fp-v1";

export function sha256hex(data, length = 16) {
  return createHash("sha256").update(data).digest("hex").slice(0, length);
}

export function fileHash(filePath) {
  if (!filePath || !existsSync(filePath) || !statSync(filePath).isFile()) return "";
  return sha256hex(readFileSync(filePath));
}

export function splitCaptionParts(text) {
  const raw = String(text || "").trim();
  if (!raw) return [];
  const parts = raw.split(/\n+/).map((piece) => piece.trim()).filter(Boolean);
  return parts.length ? parts : [raw];
}

function stableStringify(value) {
  if (value === null || typeof value !== "object") return JSON.stringify(value);
  if (Array.isArray(value)) return `[${value.map((item) => stableStringify(item)).join(",")}]`;
  const keys = Object.keys(value).sort();
  return `{${keys.map((key) => `${JSON.stringify(key)}:${stableStringify(value[key])}`).join(",")}}`;
}

function stubElement() {
  const noop = () => {};
  const node = {
    style: {},
    dataset: {},
    classList: { add: noop, remove: noop, contains: () => false, toggle: noop },
    children: [],
    childNodes: [],
    parentNode: null,
    innerHTML: "",
    textContent: "",
    id: "",
    className: "",
    href: "",
    src: "",
    width: 1920,
    height: 1080,
    offsetWidth: 1920,
    offsetHeight: 1080,
    addEventListener: noop,
    removeEventListener: noop,
    appendChild: noop,
    append: noop,
    remove: noop,
    setAttribute: noop,
    getAttribute: () => "",
    querySelector: () => stubElement(),
    querySelectorAll: () => [],
    getBoundingClientRect: () => ({ top: 0, left: 0, right: 1920, bottom: 1080, width: 1920, height: 1080 }),
    closest: () => null,
  };
  return new Proxy(node, {
    get(target, prop) {
      if (prop in target) return target[prop];
      if (typeof prop === "symbol") return undefined;
      return stubElement();
    },
    set(target, prop, value) {
      target[prop] = value;
      return true;
    },
  });
}

function stubDom() {
  const noop = () => {};
  const document = {
    documentElement: stubElement(),
    body: stubElement(),
    head: stubElement(),
    title: "",
    readyState: "complete",
    getElementById: () => stubElement(),
    querySelector: () => stubElement(),
    querySelectorAll: () => [],
    createElement: () => stubElement(),
    createTextNode: () => stubElement(),
    addEventListener: noop,
    removeEventListener: noop,
  };
  const location = {
    href: "http://127.0.0.1/",
    pathname: "/",
    hash: "",
    search: "",
    origin: "http://127.0.0.1",
  };
  const window = {
    document,
    location,
    history: { replaceState: noop, pushState: noop },
    addEventListener: noop,
    removeEventListener: noop,
    requestAnimationFrame: () => 0,
    cancelAnimationFrame: noop,
    innerWidth: 1920,
    innerHeight: 1080,
    devicePixelRatio: 1,
    hideDeckEndCard: noop,
    showDeckEndCard: noop,
    hideDeckEndSlide: noop,
    showDeckEndSlide: noop,
    getComputedStyle: () => new Proxy({}, { get: () => "" }),
  };
  document.defaultView = window;
  return { window, document, location, history: window.history };
}

export function extractSlidesArraySpan(src) {
  const match = String(src || "").match(/(?:const|let|var)\s+slides\s*=\s*\[/);
  if (!match) return null;
  const start = match.index;
  let i = start + match[0].length - 1;
  let depth = 0;
  let mode = "code";
  let tmplExpr = 0;
  for (; i < src.length; i += 1) {
    const ch = src[i];
    const prev = i > 0 ? src[i - 1] : "";
    if (mode === "code") {
      if (ch === "'" && prev !== "\\") mode = "sq";
      else if (ch === '"' && prev !== "\\") mode = "dq";
      else if (ch === "`") {
        mode = "tmpl";
        tmplExpr = 0;
      } else if (ch === "/" && src[i + 1] === "/") {
        while (i < src.length && src[i] !== "\n") i += 1;
      } else if (ch === "/" && src[i + 1] === "*") {
        const end = src.indexOf("*/", i + 2);
        i = end < 0 ? src.length : end + 1;
      } else if (ch === "[") depth += 1;
      else if (ch === "]") {
        depth -= 1;
        if (depth === 0) return { start, end: i + 1 };
      }
    } else if (mode === "sq") {
      if (ch === "'" && prev !== "\\") mode = "code";
    } else if (mode === "dq") {
      if (ch === '"' && prev !== "\\") mode = "code";
    } else if (mode === "tmpl") {
      if (tmplExpr > 0) {
        if (ch === "{") tmplExpr += 1;
        else if (ch === "}") tmplExpr -= 1;
      } else if (ch === "`" && prev !== "\\") mode = "code";
      else if (ch === "$" && src[i + 1] === "{") {
        tmplExpr = 1;
        i += 1;
      }
    }
  }
  return null;
}

export function loadSlidesArray(slidesPath) {
  if (!slidesPath || !existsSync(slidesPath)) {
    return { slides: [], sourceHash: "", rendererHash: "", error: "slides.js 없음" };
  }
  const src = readFileSync(slidesPath, "utf8");
  const sourceHash = sha256hex(src);
  const span = extractSlidesArraySpan(src);
  const rendererHash = span
    ? sha256hex(`${src.slice(0, span.start)}const slides = [];${src.slice(span.end)}`)
    : sourceHash;
  if (!span) {
    return { slides: [], sourceHash, rendererHash, error: "slides 배열을 찾지 못함" };
  }
  const dom = stubDom();
  const context = {
    ...dom,
    console,
    URL,
    URLSearchParams,
    TextEncoder,
    TextDecoder,
    setTimeout: () => 0,
    clearTimeout: () => {},
    setInterval: () => 0,
    clearInterval: () => {},
    requestAnimationFrame: () => 0,
  };
  context.window = dom.window;
  context.document = dom.document;
  context.globalThis = context;
  context.self = context;
  try {
    // 렌더러·DOM 부트스트랩은 건너뛰고, 프롬프트 상수 + slides 배열만 평가한다.
    vm.runInNewContext(
      `${src.slice(0, span.end)};\nthis.__loadedSlides = slides;`,
      context,
      { filename: slidesPath, timeout: 4000 },
    );
  } catch (error) {
    return { slides: [], sourceHash, rendererHash, error: error.message };
  }
  const slides = Array.isArray(context.__loadedSlides) ? context.__loadedSlides : [];
  return { slides, sourceHash, rendererHash, error: slides.length ? null : "slides 배열이 비어 있음" };
}

function resolveDeckFile(deckDir, repoRoot, rawPath) {
  const raw = String(rawPath || "").split("?")[0].trim();
  if (!raw || raw.startsWith("data:") || raw.startsWith("http://") || raw.startsWith("https://")) return null;
  const cleaned = raw.replace(/^\.\//, "");
  const candidates = [
    path.resolve(deckDir, cleaned),
    path.resolve(deckDir, raw),
    path.resolve(repoRoot, cleaned.replace(/^\//, "")),
    path.resolve(repoRoot, "web", cleaned.replace(/^\//, "")),
  ];
  if (raw.startsWith("/")) candidates.unshift(path.resolve(repoRoot, "web", raw.slice(1)));
  for (const candidate of candidates) {
    if (existsSync(candidate) && statSync(candidate).isFile()) return candidate;
  }
  return null;
}

function collectReferencedFiles(slide, deckDir, repoRoot) {
  const out = [];
  const seen = new Set();
  const add = (raw) => {
    const resolved = resolveDeckFile(deckDir, repoRoot, raw);
    if (!resolved || seen.has(resolved)) return;
    seen.add(resolved);
    out.push(resolved);
  };
  if (slide?.image) add(slide.image);
  const html = [slide?.body, slide?.title, slide?.subtitle, slide?.kicker]
    .filter(Boolean)
    .join("\n");
  for (const match of html.matchAll(/(?:src|href)\s*=\s*["']([^"']+)["']/g)) add(match[1]);
  for (const match of html.matchAll(/url\(\s*["']?([^"')]+)["']?\s*\)/g)) add(match[1]);
  return out;
}

export function visualHashForSlide(slide, deckDir, repoRoot, rendererHash) {
  const payload = {};
  for (const [key, value] of Object.entries(slide || {})) {
    if (SKIP_SLIDE_FIELDS.has(key)) continue;
    payload[key] = value;
  }
  const images = collectReferencedFiles(slide, deckDir, repoRoot)
    .map((filePath) => `${path.relative(deckDir, filePath)}:${fileHash(filePath)}`)
    .join("|");
  return sha256hex(`${rendererHash || ""}\n${stableStringify(payload)}\n${images}`);
}

export function captionTextsFromPlanSlide(slide) {
  if (Array.isArray(slide?.captionParts) && slide.captionParts.length) {
    return slide.captionParts.map((part) => String(part.text || "").trim()).filter(Boolean);
  }
  if (Array.isArray(slide?.captions) && slide.captions.length) {
    return slide.captions.map((part) => String(part.caption || "").trim()).filter(Boolean);
  }
  const units = (slide?.units || []).filter((unit) => unit.caption);
  const texts = [];
  for (const unit of units) {
    const parts = splitCaptionParts(unit.caption);
    texts.push(...(parts.length ? parts : [String(unit.caption)]));
  }
  return texts;
}

export function captionHashForSlide(slide) {
  return sha256hex(JSON.stringify(captionTextsFromPlanSlide(slide)));
}

export function audioFilesForSlide(slide, deckDir) {
  if (Array.isArray(slide?.segments) && slide.segments.length) {
    return slide.segments.map((segment) => path.resolve(deckDir, segment.audioUrl)).filter(Boolean);
  }
  if (slide?.audioUrl) return [path.resolve(deckDir, slide.audioUrl)];
  return [];
}

export function audioHashForSlide(slide, deckDir) {
  const files = audioFilesForSlide(slide, deckDir);
  return sha256hex(
    files.map((filePath) => `${path.relative(deckDir, filePath)}:${fileHash(filePath)}`).join("|"),
  );
}

function collectStylesheets(deckDir, repoRoot) {
  const files = [];
  const seen = new Set();
  const add = (filePath) => {
    if (!filePath || seen.has(filePath) || !existsSync(filePath) || !statSync(filePath).isFile()) return;
    seen.add(filePath);
    files.push(filePath);
  };
  add(path.join(deckDir, "styles.css"));
  const indexPath = path.join(deckDir, "index.html");
  if (existsSync(indexPath)) {
    const html = readFileSync(indexPath, "utf8");
    for (const match of html.matchAll(/<link[^>]+href=["']([^"']+)["']/gi)) {
      const href = match[1].split("?")[0];
      if (!/\.css$/i.test(href)) continue;
      add(resolveDeckFile(deckDir, repoRoot, href));
    }
  }
  return files;
}

export function sharedVisualHash({ deckDir, repoRoot, extraFiles = [], layout, fps, width, height, noCaptions, rendererHash }) {
  const files = [
    path.join(deckDir, "index.html"),
    path.join(deckDir, "deck-config.json"),
    ...collectStylesheets(deckDir, repoRoot),
    ...extraFiles,
  ].filter((filePath, index, list) => filePath && existsSync(filePath) && list.indexOf(filePath) === index);
  const filePart = files
    .map((filePath) => `${path.relative(repoRoot, filePath)}:${fileHash(filePath)}`)
    .join("|");
  return sha256hex(
    [
      FINGERPRINT_VERSION,
      `layout=${layout || ""}`,
      `fps=${Number(fps) || 0}`,
      `size=${Number(width) || 0}x${Number(height) || 0}`,
      `captions=${noCaptions ? "off" : "on"}`,
      `renderer=${rendererHash || ""}`,
      filePart,
    ].join("\n"),
  );
}

export function slideClipPaths(clipDir, slideNumber) {
  const key = String(slideNumber).padStart(3, "0");
  return {
    video: path.join(clipDir, `slide-${key}.mp4`),
    audio: path.join(clipDir, `slide-${key}.m4a`),
    av: path.join(clipDir, `slide-${key}-av.mp4`),
  };
}

export function clipFilesExist(clipDir, slideNumber, { needAv = true } = {}) {
  const paths = slideClipPaths(clipDir, slideNumber);
  return existsSync(paths.video) && existsSync(paths.audio) && (!needAv || existsSync(paths.av));
}

function relTo(root, filePath) {
  if (!filePath) return "";
  return path.isAbsolute(filePath) ? path.relative(root, filePath) : filePath;
}

export function catalogFromStates(stillsDir, states, extras = {}) {
  const entranceFiles = [];
  const entranceCaptions = [];
  const captionFiles = {};
  let finalFile = extras.finalFile ? relTo(stillsDir, extras.finalFile) : "";
  for (const state of states || []) {
    const file = relTo(stillsDir, state.file);
    if (state.kind === "entrance") {
      entranceFiles.push(file);
      entranceCaptions.push(state.caption || "");
    } else if (!state.caption) {
      if (file) finalFile = file;
    } else if (file && !captionFiles[state.caption]) {
      captionFiles[state.caption] = file;
    }
  }
  return {
    entranceMsRaw: Number(extras.entranceMsRaw) || 0,
    entranceFiles,
    entranceCaptions,
    captionFiles,
    finalFile,
    timeline: (states || []).map((state) => ({
      file: relTo(stillsDir, state.file),
      durationSec: state.durationSec,
      caption: state.caption || "",
      kind: state.kind,
      index: state.index,
    })),
  };
}

export function rebuildTimelineFromCatalog(states, catalog, stillsDir) {
  if (!catalog) return null;
  const timeline = [];
  for (const state of states || []) {
    let relative = "";
    if (state.kind === "entrance") {
      if ((state.caption || "") !== (catalog.entranceCaptions || [])[state.index]) return null;
      relative = (catalog.entranceFiles || [])[state.index];
    } else if (!state.caption) {
      relative = catalog.finalFile;
    } else {
      relative = (catalog.captionFiles || {})[state.caption];
    }
    if (!relative) return null;
    const abs = path.isAbsolute(relative) ? relative : path.join(stillsDir, relative);
    if (!existsSync(abs)) return null;
    timeline.push({ file: abs, durationSec: state.durationSec, caption: state.caption || "" });
  }
  return timeline.length ? timeline : null;
}

export function loadReuseManifest(manifestPath) {
  if (!manifestPath || !existsSync(manifestPath)) return null;
  try {
    const data = JSON.parse(readFileSync(manifestPath, "utf8"));
    if (data?.fingerprintVersion !== FINGERPRINT_VERSION) return null;
    return data;
  } catch {
    return null;
  }
}

export function createReusePlan({
  deckDir,
  repoRoot,
  plan,
  layout,
  fps,
  width,
  height,
  noCaptions,
  contract,
  extraSharedFiles = [],
  stillsDir,
  clipDir,
  previousManifest,
  needAv = true,
  planStillStates,
}) {
  const loaded = loadSlidesArray(path.join(deckDir, "slides.js"));
  // 장 수는 모든 스틸의 쪽 번호(«03 / 20»)와 엔딩 위치에 들어간다. 장을 빼거나 더하면
  // 슬라이드 객체가 그대로여도 전부 다시 캡처해야 한다(2026-10-11 요약 장 제거 때 옛 쪽 번호·옛 요약 클립이 재사용됨).
  const shared = sha256hex(`${sharedVisualHash({
    deckDir,
    repoRoot,
    extraFiles: extraSharedFiles,
    layout,
    fps,
    width,
    height,
    noCaptions,
    rendererHash: loaded.rendererHash,
  })}|slides=${loaded.slides.length}`);
  const contractOk = Boolean(
    previousManifest &&
      previousManifest.contract === contract &&
      previousManifest.fingerprintVersion === FINGERPRINT_VERSION &&
      previousManifest.sharedVisualHash === shared &&
      Number(previousManifest.fps) === Number(fps) &&
      Number(previousManifest.width) === Number(width) &&
      Number(previousManifest.height) === Number(height) &&
      Boolean(previousManifest.noCaptions) === Boolean(noCaptions) &&
      String(previousManifest.layout || "") === String(layout || ""),
  );

  const slidesByIndex = new Map(
    (loaded.slides || []).map((slide, index) => [index + 1, slide]),
  );
  const prevSlides = previousManifest?.slides || {};
  const result = {
    fingerprintVersion: FINGERPRINT_VERSION,
    sharedVisualHash: shared,
    rendererHash: loaded.rendererHash,
    slidesLoadError: loaded.error,
    contractOk,
    slides: {},
    endCard: { action: contractOk && previousManifest?.endCard?.catalog ? "reuse" : "recapture", reason: contractOk ? "ok" : "contract" },
    counts: { reuseClip: 0, rebuild: 0, recapture: 0 },
  };

  for (const slide of plan.slides) {
    const visualSource = slidesByIndex.get(slide.slide) || {};
    const visual = loaded.error
      ? sha256hex(`${loaded.sourceHash}:${slide.slide}`)
      : visualHashForSlide(visualSource, deckDir, repoRoot, loaded.rendererHash);
    const caption = captionHashForSlide(slide);
    const audio = audioHashForSlide(slide, deckDir);
    const prev = prevSlides[String(slide.slide)];
    const entry = {
      visualHash: visual,
      captionHash: caption,
      audioHash: audio,
      action: "recapture",
      reason: "no-previous",
      catalog: prev?.catalog || null,
      timeline: null,
    };

    if (!contractOk || !prev) {
      entry.reason = contractOk ? "no-previous" : "shared-visual";
    } else if (prev.visualHash !== visual) {
      entry.reason = "visual";
    } else if (prev.captionHash !== caption) {
      entry.reason = "caption";
    } else {
      const planned = typeof planStillStates === "function"
        ? planStillStates(slide, fps, prev.catalog?.entranceMsRaw || 0)
        : null;
      const timeline = planned
        ? rebuildTimelineFromCatalog(planned.states, prev.catalog, stillsDir)
        : null;
      if (!timeline) {
        entry.reason = "stills-mismatch";
      } else if (prev.audioHash === audio && clipFilesExist(clipDir, slide.slide, { needAv })) {
        entry.action = "reuse-clip";
        entry.reason = "unchanged";
        entry.timeline = timeline;
      } else {
        entry.action = "rebuild-from-stills";
        entry.reason = prev.audioHash === audio ? "clip-missing" : "audio";
        entry.timeline = timeline;
      }
    }

    result.slides[String(slide.slide)] = entry;
    if (entry.action === "reuse-clip") result.counts.reuseClip += 1;
    else if (entry.action === "rebuild-from-stills") result.counts.rebuild += 1;
    else result.counts.recapture += 1;
  }

  const endCatalog = previousManifest?.endCard?.catalog;
  if (contractOk && endCatalog) {
    const endFiles = [
      ...(endCatalog.entranceFiles || []),
      endCatalog.finalFile,
    ]
      .filter(Boolean)
      .map((file) => (path.isAbsolute(file) ? file : path.join(stillsDir, file)));
    if (endFiles.length && endFiles.every((file) => existsSync(file))) {
      result.endCard = { action: "reuse", reason: "ok", catalog: endCatalog };
    } else {
      result.endCard = { action: "recapture", reason: "missing-stills", catalog: endCatalog };
    }
  }

  result.needBrowser = result.counts.recapture > 0 || result.endCard.action === "recapture";
  result.allClipsReusable = result.counts.recapture === 0 && result.counts.rebuild === 0;
  return result;
}

export function summarizeReusePlan(plan) {
  const lines = [
    `shared=${plan.sharedVisualHash} contractOk=${plan.contractOk} ` +
      `reuse-clip=${plan.counts.reuseClip} rebuild=${plan.counts.rebuild} recapture=${plan.counts.recapture} ` +
      `end=${plan.endCard.action}`,
  ];
  if (plan.slidesLoadError) lines.push(`slides.js load: ${plan.slidesLoadError}`);
  for (const [slide, entry] of Object.entries(plan.slides)) {
    lines.push(`slide ${String(slide).padStart(2, "0")}: ${entry.action} (${entry.reason})`);
  }
  return lines.join("\n");
}

const isMain = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  const deckName = process.argv[2];
  if (!deckName) {
    console.error("Usage: node tools/slide-render-reuse.mjs <deckName>");
    process.exit(1);
  }
  const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  const deckDir = path.join(repoRoot, "decks", deckName);
  const loaded = loadSlidesArray(path.join(deckDir, "slides.js"));
  console.log(`slides: ${loaded.slides.length} renderer=${loaded.rendererHash} error=${loaded.error || "none"}`);
  loaded.slides.forEach((slide, index) => {
    console.log(
      `  ${String(index + 1).padStart(2, "0")} visual=${visualHashForSlide(slide, deckDir, repoRoot, loaded.rendererHash)}`,
    );
  });
}
