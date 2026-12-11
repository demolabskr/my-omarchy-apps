#!/usr/bin/env node
// merge-videos.mjs — Concatenate rendered deck videos into one final MP4,
// optionally appending a user-supplied outro clip (common/footage.mp4) at
// the very end (Node 22, no npm deps).
//
// All decks are expected to be rendered with tools/render-deck.mjs, which
// produces an identical encode profile for every deck: h264 yuv420p
// 1920x1080 24fps + AAC 44.1kHz stereo. Because the profile is identical,
// concatenation can normally be done with a lossless stream copy
// (ffmpeg -f concat -c copy). If the arbitrary outro clip at
// common/footage.mp4 does not already match that profile, it is first
// normalized (scale+pad+fps+re-encode) into _tmp/merge/ before being
// appended to the concat list.
//
// Usage:
//   node tools/merge-videos.mjs <deck1> [<deck2> ...] [--out <path>] [--no-footage]
//
// For each deck argument, decks/<deck>/lecture-<deck>*.mp4 is globbed and
// the highest -vN suffix is used (a plain lecture-<deck>.mp4 counts as v1;
// file mtime breaks ties). Each chosen file (and the footage clip, if used)
// is checked against the expected profile via ffprobe — mismatches are
// only warned about, never fatal, since a stream copy still works as long
// as ffmpeg's concat demuxer accepts the files; if it doesn't, this tool
// automatically falls back to a full re-encode concat.
//
// Render intermediates (concat list, normalized footage, progress log) are
// written to a project-local temporary directory.
// (gitignored via /_tmp/). On successful completion (final mp4 verified
// written and its duration matches the sum of inputs within tolerance) that
// directory is deleted; on failure it is kept for debugging.
//
// Repo writes: tools/merge-videos.mjs and the final output mp4 (default
// lecture-final.mp4, auto-uniquified as -v2,
// -v3, ... if it already exists — same policy as render-deck.mjs).

import { execFileSync, spawn } from "node:child_process";
import {
  writeFileSync,
  readdirSync,
  existsSync,
  statSync,
  mkdirSync,
  openSync,
  writeSync,
  closeSync,
  rmSync,
} from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const DURATION_TOLERANCE_SEC = 1.5;

const EXPECTED_PROFILE = {
  vcodec: "h264",
  pixFmt: "yuv420p",
  width: 1920,
  height: 1080,
  fps: 24,
  acodec: "aac",
  sampleRate: 44100,
  channels: 2,
};

// ---------------------------------------------------------------------------
// CLI args
// ---------------------------------------------------------------------------
function parseArgs(argv) {
  const args = { decks: [], noFootage: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--out") args.out = argv[++i];
    else if (a === "--no-footage") args.noFootage = true;
    else if (a === "--footage") args.footage = argv[++i];
    else if (a === "--input") args.input = argv[++i];
    else if (!a.startsWith("--")) args.decks.push(a);
    else throw new Error(`알 수 없는 옵션: ${a}`);
  }
  return args;
}

function printUsage() {
  console.log(
    "Usage: node tools/merge-videos.mjs <deck1> [<deck2> ...] [--out <path>] [--no-footage]",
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

function escapeRegExp(s) {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function parseFrameRate(rateStr) {
  if (!rateStr) return NaN;
  const [n, d] = rateStr.split("/").map(Number);
  if (!d) return n;
  return n / d;
}

function mib(bytes) {
  return (bytes / (1024 * 1024)).toFixed(1);
}

// ---------------------------------------------------------------------------
// ffprobe
// ---------------------------------------------------------------------------
function ffprobeJson(filePath) {
  const out = execFileSync(
    "ffprobe",
    ["-v", "error", "-print_format", "json", "-show_format", "-show_streams", filePath],
    { windowsHide: true },
  );
  return JSON.parse(out.toString());
}

function probeSummary(filePath) {
  const json = ffprobeJson(filePath);
  const video = json.streams.find((s) => s.codec_type === "video");
  const audio = json.streams.find((s) => s.codec_type === "audio");
  const duration = Number(json.format?.duration ?? video?.duration ?? 0);
  return { json, video, audio, duration };
}

// Warns (never throws) about profile mismatches vs. the expected render
// profile. Returns true only if video+audio both exactly match, including
// the outro-clip requirement of already having AAC 44.1k stereo audio.
function checkProfile(probe, label, log) {
  const { video, audio } = probe;
  const warnings = [];
  if (!video) {
    warnings.push("영상 스트림 없음");
  } else {
    if (video.codec_name !== EXPECTED_PROFILE.vcodec) {
      warnings.push(`비디오 코덱 ${video.codec_name} (기대: ${EXPECTED_PROFILE.vcodec})`);
    }
    if (video.pix_fmt !== EXPECTED_PROFILE.pixFmt) {
      warnings.push(`픽셀포맷 ${video.pix_fmt} (기대: ${EXPECTED_PROFILE.pixFmt})`);
    }
    if (video.width !== EXPECTED_PROFILE.width || video.height !== EXPECTED_PROFILE.height) {
      warnings.push(
        `해상도 ${video.width}x${video.height} (기대: ${EXPECTED_PROFILE.width}x${EXPECTED_PROFILE.height})`,
      );
    }
    const fps = parseFrameRate(video.r_frame_rate);
    if (!Number.isFinite(fps) || Math.abs(fps - EXPECTED_PROFILE.fps) > 0.01) {
      warnings.push(`fps ${fps} (기대: ${EXPECTED_PROFILE.fps})`);
    }
  }
  if (!audio) {
    warnings.push("오디오 스트림 없음");
  } else {
    if (audio.codec_name !== EXPECTED_PROFILE.acodec) {
      warnings.push(`오디오 코덱 ${audio.codec_name} (기대: ${EXPECTED_PROFILE.acodec})`);
    }
    if (Number(audio.sample_rate) !== EXPECTED_PROFILE.sampleRate) {
      warnings.push(`샘플레이트 ${audio.sample_rate} (기대: ${EXPECTED_PROFILE.sampleRate})`);
    }
    if (Number(audio.channels) !== EXPECTED_PROFILE.channels) {
      warnings.push(`채널 ${audio.channels} (기대: ${EXPECTED_PROFILE.channels} stereo)`);
    }
  }
  if (warnings.length) {
    log(`⚠ [${label}] 규격 불일치 (그래도 계속 진행): ${warnings.join(", ")}`);
  }
  return warnings.length === 0;
}

// ---------------------------------------------------------------------------
// deck video selection — decks/<deck>/lecture-<deck>[-vN].mp4, highest vN
// wins (plain name == v1), mtime breaks ties.
// ---------------------------------------------------------------------------
function selectDeckVideo(repoRoot, deckName) {
  const deckDir = path.join(repoRoot, "decks", deckName);
  if (!existsSync(deckDir)) {
    throw new Error(`덱 폴더를 찾을 수 없음: ${deckDir}`);
  }
  const re = new RegExp(`^lecture-${escapeRegExp(deckName)}(?:-v(\\d+))?\\.mp4$`);
  const candidates = readdirSync(deckDir)
    .filter((f) => re.test(f))
    .map((f) => {
      const m = re.exec(f);
      const full = path.join(deckDir, f);
      return {
        file: f,
        full,
        v: m[1] ? Number(m[1]) : 1,
        mtime: statSync(full).mtimeMs,
      };
    });
  if (!candidates.length) {
    throw new Error(`영상을 찾을 수 없음: decks/${deckName}/lecture-${deckName}*.mp4`);
  }
  candidates.sort((a, b) => b.v - a.v || b.mtime - a.mtime);
  return candidates[0];
}

// ---------------------------------------------------------------------------
// ffconcat list building
// ---------------------------------------------------------------------------
function ffconcatEscape(p) {
  // ffmpeg's concat demuxer quoting: single-quote the whole path, escape
  // embedded single quotes as '\''
  return p.replace(/'/g, "'\\''");
}

function buildConcatFile(paths, listPath) {
  const lines = ["ffconcat version 1.0"];
  for (const p of paths) {
    lines.push(`file '${ffconcatEscape(toFfmpegPath(p))}'`);
  }
  writeFileSync(listPath, lines.join("\n") + "\n");
}

// ---------------------------------------------------------------------------
// ffmpeg execution w/ -progress parsing (same technique as render-deck.mjs)
// ---------------------------------------------------------------------------
function runFfmpegWithProgress(args, totalSec, label, log) {
  return new Promise((resolve, reject) => {
    const proc = spawn(
      "ffmpeg",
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
        if (pct - lastPct >= 5) {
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
// footage normalization
// ---------------------------------------------------------------------------
async function normalizeFootage(footagePath, hasAudio, outPath, totalSec, log) {
  const vf =
    "scale=1920:1080:force_original_aspect_ratio=decrease,pad=1920:1080:(ow-iw)/2:(oh-ih)/2,fps=24";
  let args;
  if (hasAudio) {
    args = [
      "-y",
      "-i",
      footagePath,
      "-vf",
      vf,
      "-c:v",
      "libx264",
      "-crf",
      "19",
      "-preset",
      "medium",
      "-pix_fmt",
      "yuv420p",
      "-c:a",
      "aac",
      "-ar",
      "44100",
      "-ac",
      "2",
      outPath,
    ];
  } else {
    // No audio stream at all — a concat where one segment lacks audio
    // breaks A/V alignment, so synthesize silence and -shortest it to the
    // (finite) video length.
    args = [
      "-y",
      "-i",
      footagePath,
      "-f",
      "lavfi",
      "-i",
      "anullsrc=channel_layout=stereo:sample_rate=44100",
      "-vf",
      vf,
      "-c:v",
      "libx264",
      "-crf",
      "19",
      "-preset",
      "medium",
      "-pix_fmt",
      "yuv420p",
      "-map",
      "0:v",
      "-map",
      "1:a",
      "-c:a",
      "aac",
      "-ar",
      "44100",
      "-ac",
      "2",
      "-shortest",
      outPath,
    ];
  }
  await runFfmpegWithProgress(args, totalSec, "[footage 정규화]", log);
}

// ---------------------------------------------------------------------------
// output path uniquification (same policy as render-deck.mjs)
// ---------------------------------------------------------------------------
function uniquifyOutPath(outPath) {
  if (!existsSync(outPath)) return outPath;
  const dir = path.dirname(outPath);
  const ext = path.extname(outPath);
  const base = path.basename(outPath, ext);
  let version = 2;
  while (existsSync(path.join(dir, `${base}-v${version}${ext}`))) version += 1;
  return path.join(dir, `${base}-v${version}${ext}`);
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------
async function main() {
  const args = parseArgs(process.argv.slice(2));
  if (!args.decks.length && !args.input) {
    printUsage();
    process.exit(1);
  }

  const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  const scratchRoot = path.join(repoRoot, "_tmp", "merge");
  mkdirSync(scratchRoot, { recursive: true });

  const logPath = path.join(scratchRoot, "merge.log");
  const logFd = openSync(logPath, "a");
  const scriptStart = Date.now();
  function log(msg) {
    const line = `[+${formatElapsed(Date.now() - scriptStart)}] ${msg}`;
    console.log(line);
    writeSync(logFd, line + "\n");
  }

  let failed = false;
  try {
    // ---- 1. resolve + probe each deck video ---------------------------
    const inputs = []; // { label, file, full, duration, size }
    if (args.input) {
      // 명시적 입력 영상 1개 (덱 glob 대신) — build-video 등에서 스크래치 영상에 푸티지만 붙일 때.
      const full = path.resolve(args.input);
      if (!existsSync(full)) throw new Error(`--input 영상 없음: ${full}`);
      const probe = probeSummary(full);
      checkProfile(probe, path.basename(full), log);
      const size = statSync(full).size;
      log(`━━ [1/3] 입력 영상 — ${path.basename(full)} (${mib(size)}MB, ${probe.duration.toFixed(1)}s) ━━`);
      inputs.push({ label: path.basename(full), file: path.basename(full), full, duration: probe.duration, size });
    } else {
      log(`━━ [1/3] 입력 덱 확인 — ${args.decks.length}개 ━━`);
      for (const deckName of args.decks) {
        const chosen = selectDeckVideo(repoRoot, deckName);
        const probe = probeSummary(chosen.full);
        checkProfile(probe, deckName, log);
        const size = statSync(chosen.full).size;
        log(`[입력] ${deckName} → ${chosen.file} (${mib(size)}MB, ${probe.duration.toFixed(1)}s)`);
        inputs.push({ label: deckName, file: chosen.file, full: chosen.full, duration: probe.duration, size });
      }
    }

    // ---- 2. footage (optional outro) -----------------------------------
    const footagePath = args.footage
      ? path.resolve(args.footage)
      : path.join(repoRoot, "common", "footage.mp4");
    let footageEntry = null;
    if (!args.noFootage && existsSync(footagePath)) {
      log("━━ [2/3] 끝 영상(common/footage.mp4) 처리 ━━");
      const probe = probeSummary(footagePath);
      const size = statSync(footagePath).size;
      log(`[입력] footage → footage.mp4 (${mib(size)}MB, ${probe.duration.toFixed(1)}s)`);
      const matches = checkProfile(probe, "footage", log);
      if (matches) {
        log("[footage] 이미 규격이 일치함 — 정규화 없이 그대로 사용");
        footageEntry = { label: "footage", file: "footage.mp4", full: footagePath, duration: probe.duration, size };
      } else {
        const normalizedPath = path.join(scratchRoot, "footage-normalized.mp4");
        log(`[footage] 규격 변환 시작 → ${normalizedPath}`);
        await normalizeFootage(footagePath, Boolean(probe.audio), normalizedPath, probe.duration, log);
        const normProbe = probeSummary(normalizedPath);
        const normSize = statSync(normalizedPath).size;
        log(`[footage] 변환 완료 (${mib(normSize)}MB, ${normProbe.duration.toFixed(1)}s)`);
        footageEntry = {
          label: "footage(정규화)",
          file: "footage-normalized.mp4",
          full: normalizedPath,
          duration: normProbe.duration,
          size: normSize,
        };
      }
    } else if (args.noFootage) {
      log("━━ [2/3] --no-footage 지정 — 끝 영상 생략 ━━");
    } else {
      log("━━ [2/3] common/footage.mp4 없음 — 끝 영상 생략 ━━");
    }

    const allInputs = footageEntry ? [...inputs, footageEntry] : inputs;
    const expectedTotalSec = allInputs.reduce((acc, i) => acc + i.duration, 0);

    // ---- 3. concat ------------------------------------------------------
    let outPath = args.out ? path.resolve(args.out) : path.join(repoRoot, "lecture-final.mp4");
    const uniquified = uniquifyOutPath(outPath);
    if (uniquified !== outPath) {
      log(`[출력] 기존 파일 존재 → ${path.basename(uniquified)} 로 저장합니다`);
    }
    outPath = uniquified;
    mkdirSync(path.dirname(outPath), { recursive: true });

    const concatListPath = path.join(scratchRoot, "concat.txt");
    buildConcatFile(allInputs.map((i) => i.full), concatListPath);

    log(`━━ [3/3] 병합 — ${allInputs.length}개 구간, 예상 길이 ${formatElapsed(expectedTotalSec * 1000)} ━━`);
    let usedReencode = false;
    try {
      await runFfmpegWithProgress(
        ["-y", "-f", "concat", "-safe", "0", "-i", concatListPath, "-c", "copy", outPath],
        expectedTotalSec,
        "[병합-copy]",
        log,
      );
    } catch (e) {
      log(
        `⚠ 스트림 복사 병합 실패 → 전체 재인코딩 방식으로 재시도합니다: ${String(e && e.message ? e.message : e).split("\n")[0]}`,
      );
      usedReencode = true;
      const reencodeArgs = ["-y"];
      for (const i of allInputs) reencodeArgs.push("-i", i.full);
      const filterInputs = allInputs.map((_, idx) => `[${idx}:v][${idx}:a]`).join("");
      reencodeArgs.push(
        "-filter_complex",
        `${filterInputs}concat=n=${allInputs.length}:v=1:a=1[outv][outa]`,
        "-map",
        "[outv]",
        "-map",
        "[outa]",
        "-c:v",
        "libx264",
        "-crf",
        "19",
        "-preset",
        "medium",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-ar",
        "44100",
        "-ac",
        "2",
        outPath,
      );
      await runFfmpegWithProgress(reencodeArgs, expectedTotalSec, "[병합-재인코딩]", log);
    }
    if (usedReencode) log("[병합] 재인코딩 방식으로 완료");
    else log("[병합] 스트림 복사(무손실) 방식으로 완료");

    // ---- verify -----------------------------------------------------
    if (!existsSync(outPath) || statSync(outPath).size <= 0) {
      throw new Error(`출력 mp4가 생성되지 않음(또는 빈 파일): ${outPath}`);
    }
    const outProbe = probeSummary(outPath);
    const outSize = statSync(outPath).size;
    const diff = outProbe.duration - expectedTotalSec;
    if (Math.abs(diff) > DURATION_TOLERANCE_SEC) {
      throw new Error(
        `길이 검증 실패: 최종 ${outProbe.duration.toFixed(1)}s vs 입력 합계 ${expectedTotalSec.toFixed(1)}s ` +
          `(차이 ${diff.toFixed(1)}s > 허용 ${DURATION_TOLERANCE_SEC}s)`,
      );
    }

    // ---- summary table -----------------------------------------------
    log("=== 요약 ===");
    const nameWidth = Math.max(...allInputs.map((i) => i.label.length), "최종 출력".length) + 2;
    for (const i of allInputs) {
      log(
        `  ${i.label.padEnd(nameWidth)} ${i.file.padEnd(32)} ${i.duration.toFixed(1).padStart(8)}s   ${mib(i.size).padStart(8)}MB`,
      );
    }
    log(`  ${"─".repeat(nameWidth + 32 + 22)}`);
    log(`  ${"합계(입력)".padEnd(nameWidth)} ${"".padEnd(32)} ${expectedTotalSec.toFixed(1).padStart(8)}s`);
    log(
      `  ${"최종 출력".padEnd(nameWidth)} ${path.basename(outPath).padEnd(32)} ${outProbe.duration.toFixed(1).padStart(8)}s   ${mib(outSize).padStart(8)}MB`,
    );
    log(`(길이 차이: ${diff.toFixed(2)}s, 허용 오차 ${DURATION_TOLERANCE_SEC}s 이내)`);
    log(`완료: ${outPath}`);
  } catch (err) {
    failed = true;
    log(`FAILED: ${err && err.stack ? err.stack : err}`);
    throw err;
  } finally {
    if (!failed) {
      log(`중간물 정리: ${scratchRoot}`);
      closeSync(logFd);
      try {
        rmSync(scratchRoot, { recursive: true, force: true });
      } catch (e) {
        console.error(`warning: failed to remove ${scratchRoot}: ${e.message}`);
      }
    } else {
      log(`실패 — 디버깅을 위해 중간물 보존: ${scratchRoot}`);
      closeSync(logFd);
    }
  }
}

main()
  .then(() => {
    process.exit(0);
  })
  .catch((err) => {
    console.error("FATAL:", err && err.stack ? err.stack : err);
    process.exit(1);
  });
