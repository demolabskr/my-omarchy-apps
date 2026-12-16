#!/usr/bin/env node
// 인사이트 영상(three.js) 원격 렌더 스크립트 — 윈도우 비트코인 렌더러가 실행한다(Node 22 내장 모듈만).
//
// 렌더러는 일감 파일을 작업 폴더에 받은 뒤 `node tools/render-deck.mjs <deckId> --dev-server <서버> --scratch <폴더> --out <파일>`을
// 실행한다. threejs 서버는 그 자리에 이 파일을 보낸다(src/remote.js). 하는 일:
//   1) decks/<deckId>/threejs-job.json(맥 서버 주소, 영상 번호, 크기, 소리 섞기 인자)을 읽는다
//   2) Edge(맥에서 시험할 때는 Chrome)를 헤드리스로 띄워 맥의 /render/video 페이지를 열고 프레임마다 찍어 ffmpeg로 인코딩한다
//      (NVIDIA가 있으면 h264_nvenc, 없으면 libx264)
//   3) 함께 받은 내레이션·배경음·효과음을 섞어 --out에 저장하고, 맥 threejs 서버에 바로 올린다
// 진행 줄은 렌더러 창이 읽는 형식("━━ [k/4] 단계 ━━", "captured slide n/N")으로 찍는다.

import { spawn, spawnSync, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

const WIN = process.platform === 'win32';
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function parseArgs(argv) {
  const out = { deckId: null, out: null, testSeconds: 0 };
  for (let index = 0; index < argv.length; index++) {
    const arg = argv[index];
    if (arg === '--out') out.out = argv[++index];
    else if (arg === '--test-seconds') out.testSeconds = Number(argv[++index]) || 0;
    else if (arg === '--dev-server') out.server = argv[++index];
    else if (arg === '--scratch') index++;
    else if (!arg.startsWith('--') && !out.deckId) out.deckId = arg;
  }
  if (!out.deckId || !out.out) throw new Error('사용법: render-deck.mjs <deckId> --out <파일>');
  return out;
}

function findBrowser() {
  const candidates = [
    process.env.EDGE_PATH,
    ...(WIN
      ? [
          'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
          'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
          'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
        ]
      : process.platform === 'darwin'
        ? [
            '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
            '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
          ]
        : ['/usr/bin/microsoft-edge', '/usr/bin/google-chrome', '/usr/bin/chromium']),
  ].filter(Boolean);
  const found = candidates.find((file) => fs.existsSync(file));
  if (!found) throw new Error(`Edge나 Chrome을 찾지 못했습니다: ${candidates.join(', ')}`);
  return found;
}

function killTree(child) {
  if (!child?.pid || child.exitCode !== null) return;
  try {
    if (WIN)
      execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], {
        stdio: 'ignore',
        windowsHide: true,
      });
    else child.kill('SIGTERM');
  } catch {
    try {
      child.kill('SIGKILL');
    } catch {}
  }
}

// ── CDP(크롬 개발자 도구 프로토콜) ──
async function openCdp(wsUrl) {
  const ws = new WebSocket(wsUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', () => reject(new Error('브라우저에 연결하지 못했습니다.')), {
      once: true,
    });
  });
  let seq = 0;
  const waiting = new Map();
  ws.addEventListener('message', (event) => {
    const message = JSON.parse(String(event.data));
    const entry = message.id && waiting.get(message.id);
    if (!entry) return;
    waiting.delete(message.id);
    clearTimeout(entry.timer);
    if (message.error) entry.reject(new Error(`${entry.method}: ${message.error.message}`));
    else entry.resolve(message.result);
  });
  ws.addEventListener('close', () => {
    for (const entry of waiting.values()) entry.reject(new Error('브라우저 연결이 끊겼습니다.'));
    waiting.clear();
  });
  return {
    send(method, params = {}, timeout = 120000) {
      const id = ++seq;
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          waiting.delete(id);
          reject(new Error(`${method}: 응답이 없습니다.`));
        }, timeout);
        waiting.set(id, { resolve, reject, timer, method });
        ws.send(JSON.stringify({ id, method, params }));
      });
    },
    close: () => ws.close(),
  };
}

// Headless Chromium on Linux falls back to a software renderer that cannot create
// the WebGL context three.js needs. With NVIDIA, Vulkan ANGLE uses the real GPU
// (the same flags as render-deck.mjs). RENDER_CHROME_GPU=0 turns this off.
function chromeGpuArgs() {
  if (process.platform !== 'linux' || process.env.RENDER_CHROME_GPU === '0') return [];
  try {
    execFileSync('nvidia-smi', ['-L'], { stdio: 'ignore', timeout: 5000 });
    return ['--use-angle=vulkan', '--enable-features=Vulkan'];
  } catch {
    return [];
  }
}

async function launchBrowser(width, height, profile) {
  const child = spawn(
    findBrowser(),
    [
      '--headless=new',
      ...chromeGpuArgs(),
      '--remote-debugging-port=0',
      `--user-data-dir=${profile}`,
      '--no-first-run',
      '--no-default-browser-check',
      '--disable-extensions',
      '--disable-sync',
      '--hide-scrollbars',
      '--mute-audio',
      '--ignore-gpu-blocklist',
      '--enable-gpu-rasterization',
      '--disable-background-timer-throttling',
      '--disable-renderer-backgrounding',
      '--disable-backgrounding-occluded-windows',
      `--window-size=${width},${height}`,
      'about:blank',
    ],
    { stdio: 'ignore', windowsHide: true },
  );
  child.on('error', () => {});
  const portFile = path.join(profile, 'DevToolsActivePort');
  for (let waited = 0; waited < 30000; waited += 200) {
    if (fs.existsSync(portFile)) {
      const port = Number(fs.readFileSync(portFile, 'utf8').split(/\r?\n/)[0]);
      if (port) {
        for (let tries = 0; tries < 50; tries++) {
          try {
            const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
            const page = list.find((entry) => entry.type === 'page');
            if (page) return { child, cdp: await openCdp(page.webSocketDebuggerUrl) };
          } catch {}
          await sleep(200);
        }
      }
    }
    await sleep(200);
  }
  killTree(child);
  throw new Error('브라우저가 시작되지 않았습니다.');
}

// ── ffmpeg ──
const FFMPEG = process.env.FFMPEG_PATH || 'ffmpeg';

function run(args, { input = false } = {}) {
  const child = spawn(FFMPEG, ['-y', '-v', 'error', ...args], {
    stdio: [input ? 'pipe' : 'ignore', 'ignore', 'pipe'],
    windowsHide: true,
  });
  let stderr = '';
  child.stderr.on('data', (chunk) => (stderr = (stderr + chunk).slice(-3000)));
  if (input) child.stdin.on('error', () => {});
  const done = new Promise((resolve, reject) => {
    child.on('error', reject);
    child.on('close', (code) =>
      code === 0
        ? resolve()
        : reject(new Error(`ffmpeg 실패(${code}): ${stderr.trim().slice(-500)}`)),
    );
  });
  done.catch(() => {});
  return { child, done };
}

// NVIDIA 인코더가 실제로 도는지 짧게 시험한다.
function videoCodec() {
  const probe = spawnSync(
    FFMPEG,
    [
      '-v',
      'error',
      '-f',
      'lavfi',
      '-i',
      'color=c=black:s=256x256:d=0.2',
      '-c:v',
      'h264_nvenc',
      '-f',
      'null',
      '-',
    ],
    { windowsHide: true, timeout: 20000 },
  );
  if (probe.status === 0)
    return [
      '-c:v',
      'h264_nvenc',
      '-preset',
      'p5',
      '-tune',
      'hq',
      '-rc',
      'vbr',
      '-cq',
      '19',
      '-b:v',
      '0',
    ];
  if (process.env.RENDER_REQUIRE_GPU === '1') throw new Error('NVIDIA NVENC를 사용할 수 없습니다.');
  return ['-c:v', 'libx264', '-preset', 'medium', '-crf', '18'];
}

// ── 맥으로 올리기 ──
function upload(url, file) {
  return new Promise((resolve, reject) => {
    const size = fs.statSync(file).size;
    const req = http.request(
      url,
      { method: 'PUT', headers: { 'Content-Type': 'video/mp4', 'Content-Length': size } },
      (res) => {
        let body = '';
        res.on('data', (chunk) => (body += chunk));
        res.on('end', () =>
          res.statusCode === 200
            ? resolve(JSON.parse(body || '{}'))
            : reject(new Error(`맥에 올리지 못했습니다(${res.statusCode}): ${body.slice(0, 300)}`)),
        );
      },
    );
    req.setTimeout(30000, () => req.destroy(new Error('맥 업로드 응답 시간 초과')));
    req.on('error', reject);
    fs.createReadStream(file).on('error', reject).pipe(req);
  });
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const job = JSON.parse(
    fs.readFileSync(path.join('decks', args.deckId, 'threejs-job.json'), 'utf8'),
  );
  const server = new URL(job.server);
  if (server.protocol !== 'http:' || server.hostname !== new URL(args.server).hostname
      || server.username || server.password || server.pathname !== '/' || server.search || server.hash) {
    throw new Error('내보내기 서버 주소가 렌더러에 등록한 맥과 다릅니다.');
  }
  job.server = server.origin;
  const duration = args.testSeconds ? Math.min(job.duration, args.testSeconds) : job.duration;
  const frames = Math.ceil(duration * job.fps);
  const out = path.resolve(args.out);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  const silent = `${out}.video.mp4`;
  const tmp = process.env.TMPDIR || process.env.TEMP || os.tmpdir();
  const profile = path.join(tmp, `threejs-edge-${process.pid}`);
  fs.mkdirSync(profile, { recursive: true });
  console.log(
    `[threejs] ${job.title} · ${Math.round(job.width * (job.scale || 1))}×${Math.round(job.height * (job.scale || 1))} · ${frames}프레임 · ${job.server}`,
  );

  let browser = null;
  const cleanup = () => {
    killTree(browser?.child);
    fs.rmSync(profile, { recursive: true, force: true, maxRetries: 3 });
  };
  process.on('SIGTERM', () => {
    cleanup();
    process.exit(143);
  });
  try {
    console.log('━━ [1/4] 프레임 찍기 ━━');
    browser = await launchBrowser(job.width, job.height, profile);
    const { cdp } = browser;
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: job.width,
      height: job.height,
      // 도트 스타일은 1.5배로 찍어 1920×1080을 만든다(threejs-job.json의 scale).
      deviceScaleFactor: Number(job.scale) || 1,
      mobile: false,
    });
    await cdp.send('Page.enable');
    await cdp.send('Page.navigate', { url: `${job.server}/render/video?video=${job.videoId}` });
    const started = Date.now();
    for (;;) {
      const { result } = await cdp.send('Runtime.evaluate', {
        expression:
          "window.__error ? 'error:' + window.__error : window.__ready === true ? 'ready' : ''",
        returnByValue: true,
      });
      if (result.value === 'ready') break;
      if (String(result.value).startsWith('error:'))
        throw new Error(`렌더링 페이지 오류: ${String(result.value).slice(6)}`);
      if (Date.now() - started > 180000) throw new Error('렌더링 페이지가 준비되지 않았습니다.');
      await sleep(500);
    }
    const codec = videoCodec();
    console.log(`[threejs] 인코더: ${codec[1]}`);
    const encoder = run(
      [
        '-f',
        'image2pipe',
        '-framerate',
        String(job.fps),
        '-vcodec',
        'mjpeg',
        '-i',
        'pipe:0',
        ...codec,
        '-pix_fmt',
        'yuv420p',
        '-movflags',
        '+faststart',
        silent,
      ],
      { input: true },
    );
    for (let frame = 0; frame < frames; frame++) {
      await cdp.send('Runtime.evaluate', {
        expression: `window.__insight.seek(${frame / job.fps})`,
        awaitPromise: true,
      });
      const shot = await cdp.send('Page.captureScreenshot', { format: 'jpeg', quality: 93 });
      if (!encoder.child.stdin.write(Buffer.from(shot.data, 'base64')))
        await new Promise((resolve) => encoder.child.stdin.once('drain', resolve));
      if (frame % 30 === 0 || frame === frames - 1)
        console.log(`captured slide ${frame + 1}/${frames}`);
    }
    encoder.child.stdin.end();
    await encoder.done;
    cdp.close();
    killTree(browser.child);

    console.log('━━ [3/4] 소리 섞기 ━━');
    if (job.mix) {
      const filter = job.mix.filter.replace(/\[(\d+):a\]/g, (_, n) => `[${Number(n) + 1}:a]`);
      await run([
        '-i',
        silent,
        ...job.mix.inputs,
        '-filter_complex',
        filter,
        '-map',
        '0:v',
        '-map',
        '[mix]',
        '-c:v',
        'copy',
        '-c:a',
        'aac',
        '-b:a',
        '192k',
        '-t',
        duration.toFixed(3),
        '-movflags',
        '+faststart',
        out,
      ]).done;
      fs.rmSync(silent, { force: true });
    } else fs.renameSync(silent, out);

    console.log('━━ [4/4] 맥에 올리기 ━━');
    const url = `${job.server}/api/remote-render/result?job=${encodeURIComponent(job.jobId)}&token=${encodeURIComponent(job.token)}`;
    let lastError = null;
    for (let attempt = 1; attempt <= 3; attempt++) {
      try {
        const result = await upload(url, out);
        console.log(
          `[threejs] 맥에 올림: ${result.file} (${Math.round(result.bytes / 1024 / 1024)}MB)`,
        );
        lastError = null;
        break;
      } catch (error) {
        lastError = error;
        console.log(`[threejs] 올리기 ${attempt}차 실패: ${error.message}`);
        await sleep(5000 * attempt);
      }
    }
    if (lastError) throw lastError;
  } finally {
    cleanup();
    fs.rmSync(silent, { force: true });
  }
}

main().then(
  () => process.exit(0),
  (error) => {
    console.error(`[threejs] 실패: ${error.message}`);
    process.exit(1);
  },
);
