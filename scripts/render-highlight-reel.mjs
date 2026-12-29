#!/usr/bin/env node
// ABOUTME: Renders 9:16 1080x1920 H.264/AAC Diviner highlight reel MP4s using ImageMagick + ffmpeg
// ABOUTME: Supports local JSON, 2026 showcase snapshots, Worker API fetch, BUD-02 Blossom upload, and D1 writeback

import { execFileSync, spawnSync } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const DEFAULT_BADGES_BASE = "https://badges.divine.video";
const DEFAULT_BLOSSOM_ENDPOINT = "https://media.divine.video";
const RECURRING_AWARD_SLUGS = [
  "diviner_of_the_day",
  "diviner_of_the_week",
  "diviner_of_the_month",
];
const MAX_CLIPS = 3;
const DEFAULT_INTRO_SEC = 2.0;
const DEFAULT_OUTRO_SEC = 2.0;
const DEFAULT_MAX_CLIP_SEC = 6.5;
const DEFAULT_TRANSITION_SEC = 0.35;

const FONT_CANDIDATES = [
  "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
  "/System/Library/Fonts/Helvetica.ttc",
  "/System/Library/Fonts/SFNS.ttf",
  "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
  "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
  "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
  "/usr/share/fonts/truetype/freefont/FreeSansBold.ttf",
];

// ---------------------------------------------------------------------------
// Text & URL safety helpers
// ---------------------------------------------------------------------------

export function sanitizeMagickText(value, maxLen = 120) {
  const cleaned = String(value ?? "")
    .replace(/[\x00-\x1f\x7f]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, maxLen);
  if (!cleaned) {
    return "";
  }
  let escaped = cleaned.replace(/\\/g, "\\\\").replace(/%/g, "%%");
  if (escaped.startsWith("@")) {
    escaped = `\\${escaped}`;
  }
  return escaped;
}

export function isSafeHttpsUrl(value) {
  if (typeof value !== "string" || !value || /[\s\x00-\x1f\x7f]/.test(value)) {
    return false;
  }
  try {
    const parsed = new URL(value);
    return (
      parsed.protocol === "https:" &&
      Boolean(parsed.hostname) &&
      !parsed.username &&
      !parsed.password
    );
  } catch {
    return false;
  }
}

export function resolveFontPath(explicitFontPath = null) {
  if (explicitFontPath) {
    return explicitFontPath;
  }
  for (const candidate of FONT_CANDIDATES) {
    if (existsSync(candidate)) {
      return candidate;
    }
  }
  return null;
}

function sanitizedChildEnv() {
  const env = { ...process.env };
  delete env.NOSTR_ISSUER_NSEC;
  delete env.ADMIN_TOKEN;
  return env;
}

export function resolveMagickBin() {
  for (const candidate of ["magick", "convert"]) {
    const probe = spawnSync(candidate, ["-version"], {
      stdio: "ignore",
      env: sanitizedChildEnv(),
    });
    if (!probe.error && probe.status === 0) {
      return candidate;
    }
  }
  throw new Error(
    "ImageMagick (`magick` or `convert`) is required on PATH to render highlight reels."
  );
}

function fontArgs(fontPath) {
  const resolved = resolveFontPath(fontPath);
  return resolved ? ["-font", resolved] : [];
}

function dynamicPointsize(text, tiers) {
  const len = String(text ?? "").length;
  for (const [maxLen, size] of tiers) {
    if (len <= maxLen) {
      return String(size);
    }
  }
  return String(tiers.at(-1)[1]);
}

function circularCompositeArgs({ inputPath, size, geometry }) {
  const half = Math.floor(size / 2);
  return [
    "(",
    inputPath,
    "-auto-orient",
    "-resize",
    `${size}x${size}^`,
    "-gravity",
    "center",
    "-extent",
    `${size}x${size}`,
    "-alpha",
    "set",
    "(",
    "+clone",
    "-alpha",
    "transparent",
    "-fill",
    "white",
    "-draw",
    `circle ${half},${half} ${half},2`,
    ")",
    "-compose",
    "DstIn",
    "-composite",
    ")",
    "-gravity",
    "north",
    "-geometry",
    geometry,
    "-compose",
    "Over",
    "-composite",
  ];
}

// ---------------------------------------------------------------------------
// ImageMagick argument builders (1080x1920 cards + transparent watermark pill)
// ---------------------------------------------------------------------------

export function buildIntroMagickArgs({
  awardTitle,
  periodLabel = "",
  creatorName,
  handle = "",
  avatarPath = null,
  badgePath = null,
  outPng,
  fontPath = null,
}) {
  if (!outPng) {
    throw new Error("buildIntroMagickArgs requires outPng");
  }

  const safeAward = sanitizeMagickText(awardTitle || "Diviner Award", 54);
  const safePeriod = sanitizeMagickText(periodLabel, 32);
  const safeCreator = sanitizeMagickText(creatorName || "Divine Creator", 48);
  const safeHandle = sanitizeMagickText(handle, 54);
  const font = fontArgs(fontPath);

  const args = [
    "-size",
    "1080x1920",
    "xc:#07241B",
    // Brand accent splats & crisp outer frame
    "-fill",
    "#27C58B28",
    "-draw",
    "circle 980,220 980,0",
    "-fill",
    "#FFF14022",
    "-draw",
    "circle 90,1520 90,1260",
    "-fill",
    "#FF7FAF24",
    "-draw",
    "circle 990,1720 990,1480",
    "-fill",
    "none",
    "-stroke",
    "#27C58B",
    "-strokewidth",
    "4",
    "-draw",
    "roundrectangle 44,44 1036,1876 48,48",
    "-stroke",
    "none",
    // Top brand header
    ...font,
    "-fill",
    "#27C58B",
    "-pointsize",
    "38",
    "-gravity",
    "north",
    "-annotate",
    "+0+128",
    "DIVINE",
    // Yellow award pill
    "-fill",
    "#FFF140",
    "-stroke",
    "#07241B",
    "-strokewidth",
    "4",
    "-draw",
    "roundrectangle 110,210 970,318 52,52",
    "-stroke",
    "none",
    ...font,
    "-fill",
    "#07241B",
    "-pointsize",
    dynamicPointsize(awardTitle, [
      [22, 44],
      [32, 36],
      [60, 29],
    ]),
    "-gravity",
    "north",
    "-annotate",
    "+0+242",
    safeAward,
  ];

  if (safePeriod) {
    args.push(
      "-fill",
      "#0D3A2B",
      "-stroke",
      "#27C58B",
      "-strokewidth",
      "2",
      "-draw",
      "roundrectangle 340,350 740,414 32,32",
      "-stroke",
      "none",
      ...font,
      "-fill",
      "#D0FBCB",
      "-pointsize",
      "30",
      "-gravity",
      "north",
      "-annotate",
      "+0+366",
      safePeriod
    );
  }

  if (avatarPath) {
    // Crisp Divine green circular ring behind avatar (center 540, 610)
    args.push(
      "-fill",
      "#27C58B",
      "-draw",
      "circle 540,610 540,492",
      ...circularCompositeArgs({
        inputPath: avatarPath,
        size: 220,
        geometry: "+0+500",
      })
    );
  }

  if (badgePath) {
    const badgeGeom = avatarPath ? "+145+585" : "+0+500";
    const badgeSize = avatarPath ? 148 : 220;
    args.push(
      ...circularCompositeArgs({
        inputPath: badgePath,
        size: badgeSize,
        geometry: badgeGeom,
      })
    );
  }

  // Creator name & handle
  args.push(
    ...font,
    "-fill",
    "#F9F7F6",
    "-pointsize",
    dynamicPointsize(creatorName, [
      [16, 74],
      [26, 56],
      [38, 44],
      [60, 36],
    ]),
    "-gravity",
    "north",
    "-annotate",
    "+0+830",
    safeCreator
  );

  if (safeHandle) {
    args.push(
      ...font,
      "-fill",
      "#D0FBCB",
      "-pointsize",
      dynamicPointsize(handle, [
        [28, 36],
        [42, 30],
        [64, 24],
      ]),
      "-gravity",
      "north",
      "-annotate",
      "+0+940",
      safeHandle
    );
  }

  args.push(
    ...font,
    "-fill",
    "#FFF140",
    "-pointsize",
    "30",
    "-gravity",
    "north",
    "-annotate",
    "+0+1070",
    "HIGHLIGHT REEL",
    "-fill",
    "#D0FBCB",
    "-pointsize",
    "30",
    "-gravity",
    "south",
    "-annotate",
    "+0+200",
    "Real humans making real loops",
    "-fill",
    "#27C58B",
    "-pointsize",
    "40",
    "-gravity",
    "south",
    "-annotate",
    "+0+128",
    "divine.video",
    "-depth",
    "8",
    outPng
  );

  return args;
}

export function buildWatermarkMagickArgs({ awardTitle, outPng, fontPath = null }) {
  if (!outPng) {
    throw new Error("buildWatermarkMagickArgs requires outPng");
  }

  const label = sanitizeMagickText(
    `${awardTitle || "Diviner Award"} · divine.video`,
    64
  );
  const font = fontArgs(fontPath);

  return [
    "-size",
    "760x84",
    "xc:none",
    "-fill",
    "#07241BD1",
    "-stroke",
    "#27C58B",
    "-strokewidth",
    "3",
    "-draw",
    "roundrectangle 4,4 755,79 38,38",
    "-stroke",
    "none",
    ...font,
    "-fill",
    "#F9F7F6",
    "-pointsize",
    dynamicPointsize(label, [
      [34, 28],
      [48, 24],
      [70, 20],
    ]),
    "-gravity",
    "center",
    "-annotate",
    "+0+0",
    label,
    "-depth",
    "8",
    outPng,
  ];
}

export function buildOutroMagickArgs({
  handle = "",
  reelUrl = "",
  badgePath = null,
  outPng,
  fontPath = null,
}) {
  if (!outPng) {
    throw new Error("buildOutroMagickArgs requires outPng");
  }

  const safeHandle = sanitizeMagickText(handle, 54);
  const displayUrl = String(reelUrl || "https://badges.divine.video").replace(
    /^https?:\/\//i,
    ""
  );
  const safeUrl = sanitizeMagickText(displayUrl, 76);
  const font = fontArgs(fontPath);

  const args = [
    "-size",
    "1080x1920",
    "xc:#07241B",
    "-fill",
    "#27C58B28",
    "-draw",
    "circle 140,300 140,80",
    "-fill",
    "#FFF14022",
    "-draw",
    "circle 940,1580 940,1360",
    "-fill",
    "none",
    "-stroke",
    "#27C58B",
    "-strokewidth",
    "4",
    "-draw",
    "roundrectangle 44,44 1036,1876 48,48",
    "-stroke",
    "none",
  ];

  if (badgePath) {
    args.push(
      ...circularCompositeArgs({
        inputPath: badgePath,
        size: 220,
        geometry: "+0+430",
      })
    );
  }

  args.push(
    ...font,
    "-fill",
    "#FFF140",
    "-pointsize",
    "82",
    "-gravity",
    "north",
    "-annotate",
    "+0+730",
    "divine.video"
  );

  if (safeHandle) {
    args.push(
      ...font,
      "-fill",
      "#F9F7F6",
      "-pointsize",
      dynamicPointsize(handle, [
        [28, 42],
        [44, 34],
        [64, 28],
      ]),
      "-gravity",
      "north",
      "-annotate",
      "+0+865",
      safeHandle
    );
  }

  args.push(
    "-fill",
    "#0D3A2B",
    "-stroke",
    "#27C58B",
    "-strokewidth",
    "2",
    "-draw",
    "roundrectangle 90,980 990,1068 42,42",
    "-stroke",
    "none",
    ...font,
    "-fill",
    "#D0FBCB",
    "-pointsize",
    dynamicPointsize(displayUrl, [
      [36, 30],
      [52, 24],
      [80, 19],
    ]),
    "-gravity",
    "north",
    "-annotate",
    "+0+1006",
    safeUrl,
    "-fill",
    "#27C58B",
    "-pointsize",
    "36",
    "-gravity",
    "south",
    "-annotate",
    "+0+220",
    "Real humans making real loops",
    "-depth",
    "8",
    outPng
  );

  return args;
}

// ---------------------------------------------------------------------------
// FFmpeg argument builders (card segments, clip normalization, xfade stitch)
// ---------------------------------------------------------------------------

export function buildCardVideoArgs({
  imagePath,
  outputPath,
  durationSec = DEFAULT_INTRO_SEC,
}) {
  if (!imagePath || !outputPath) {
    throw new Error("buildCardVideoArgs requires imagePath and outputPath");
  }
  const dur = String(Number(durationSec.toFixed(3)));
  return [
    "-y",
    "-loop",
    "1",
    "-t",
    dur,
    "-i",
    imagePath,
    "-f",
    "lavfi",
    "-t",
    dur,
    "-i",
    "anullsrc=channel_layout=stereo:sample_rate=48000",
    "-vf",
    "scale=1080:1920:force_original_aspect_ratio=decrease,pad=1080:1920:(ow-iw)/2:(oh-ih)/2:color=#07241B,fps=30,format=yuv420p,setsar=1",
    "-c:v",
    "libx264",
    "-preset",
    "veryfast",
    "-crf",
    "20",
    "-pix_fmt",
    "yuv420p",
    "-r",
    "30",
    "-c:a",
    "aac",
    "-b:a",
    "128k",
    "-ar",
    "48000",
    "-ac",
    "2",
    "-shortest",
    "-movflags",
    "+faststart",
    outputPath,
  ];
}

export function buildClipNormalizeArgs({
  inputPath,
  watermarkPng = null,
  outputPath,
  hasAudio = true,
  maxDurationSec = DEFAULT_MAX_CLIP_SEC,
}) {
  if (!inputPath || !outputPath) {
    throw new Error("buildClipNormalizeArgs requires inputPath and outputPath");
  }
  const cap = String(Number(maxDurationSec.toFixed(3)));
  const args = ["-y", "-i", inputPath];

  let nextInputIdx = 1;
  let watermarkIdx = null;
  if (watermarkPng) {
    watermarkIdx = nextInputIdx++;
    args.push("-i", watermarkPng);
  }

  let nullAudioIdx = null;
  if (!hasAudio) {
    nullAudioIdx = nextInputIdx++;
    args.push(
      "-f",
      "lavfi",
      "-t",
      cap,
      "-i",
      "anullsrc=channel_layout=stereo:sample_rate=48000"
    );
  }

  const filters = [];
  const baseVideoChain =
    "[0:v]scale=1080:1920:force_original_aspect_ratio=decrease," +
    "pad=1080:1920:(ow-iw)/2:(oh-ih)/2:color=#07241B," +
    "fps=30,format=yuv420p,setsar=1,setpts=PTS-STARTPTS";

  if (watermarkIdx !== null) {
    filters.push(`${baseVideoChain}[vbase]`);
    filters.push(
      `[vbase][${watermarkIdx}:v]overlay=36:56:format=auto,format=yuv420p[vout]`
    );
  } else {
    filters.push(`${baseVideoChain}[vout]`);
  }

  if (hasAudio) {
    filters.push(
      "[0:a]aresample=48000,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo,asetpts=PTS-STARTPTS[aout]"
    );
  } else {
    filters.push(
      `[${nullAudioIdx}:a]aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo,asetpts=PTS-STARTPTS[aout]`
    );
  }

  args.push(
    "-filter_complex",
    filters.join(";"),
    "-map",
    "[vout]",
    "-map",
    "[aout]",
    "-t",
    cap,
    "-c:v",
    "libx264",
    "-preset",
    "veryfast",
    "-crf",
    "20",
    "-pix_fmt",
    "yuv420p",
    "-r",
    "30",
    "-c:a",
    "aac",
    "-b:a",
    "128k",
    "-ar",
    "48000",
    "-ac",
    "2",
    "-shortest",
    "-movflags",
    "+faststart",
    outputPath
  );

  return args;
}

function roundSec(value) {
  return Number(value.toFixed(3));
}

export function buildXfadeConcatArgs({
  segmentSpecs,
  outputPath,
  transitionSec = DEFAULT_TRANSITION_SEC,
}) {
  if (!Array.isArray(segmentSpecs) || segmentSpecs.length === 0) {
    throw new Error("buildXfadeConcatArgs requires at least one segment");
  }
  if (!outputPath) {
    throw new Error("buildXfadeConcatArgs requires outputPath");
  }

  const encodeArgs = [
    "-c:v",
    "libx264",
    "-preset",
    "veryfast",
    "-crf",
    "20",
    "-pix_fmt",
    "yuv420p",
    "-r",
    "30",
    "-c:a",
    "aac",
    "-b:a",
    "128k",
    "-ar",
    "48000",
    "-ac",
    "2",
    "-movflags",
    "+faststart",
    outputPath,
  ];

  if (segmentSpecs.length === 1) {
    return ["-y", "-i", segmentSpecs[0].path, ...encodeArgs];
  }

  const args = ["-y"];
  for (const seg of segmentSpecs) {
    args.push("-i", seg.path);
  }

  const minRequiredSec = Math.max(0.9, transitionSec * 2.5);
  const canXfade =
    transitionSec > 0 &&
    segmentSpecs.every(
      (seg) => Number.isFinite(seg.durationSec) && seg.durationSec >= minRequiredSec
    );

  const filters = [];
  for (let i = 0; i < segmentSpecs.length; i++) {
    filters.push(
      `[${i}:v]fps=30,format=yuv420p,settb=1/30000,setsar=1,setpts=PTS-STARTPTS[vin${i}]`
    );
    filters.push(
      `[${i}:a]aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo,asetpts=PTS-STARTPTS[ain${i}]`
    );
  }

  if (canXfade) {
    const t = roundSec(transitionSec);
    let currentV = "[vin0]";
    let currentA = "[ain0]";
    let runningDuration = segmentSpecs[0].durationSec;

    for (let i = 1; i < segmentSpecs.length; i++) {
      const isLast = i === segmentSpecs.length - 1;
      const outV = isLast ? "[vout]" : `[vx${i}]`;
      const outA = isLast ? "[aout]" : `[ax${i}]`;
      const offset = roundSec(Math.max(0, runningDuration - t));

      filters.push(
        `${currentV}[vin${i}]xfade=transition=fade:duration=${t}:offset=${offset}${outV}`
      );
      filters.push(
        `${currentA}[ain${i}]acrossfade=d=${t}:c1=tri:c2=tri${outA}`
      );

      runningDuration = runningDuration + segmentSpecs[i].durationSec - t;
      currentV = outV;
      currentA = outA;
    }
  } else {
    const pairs = segmentSpecs.map((_, i) => `[vin${i}][ain${i}]`).join("");
    filters.push(`${pairs}concat=n=${segmentSpecs.length}:v=1:a=1[vout][aout]`);
  }

  args.push(
    "-filter_complex",
    filters.join(";"),
    "-map",
    "[vout]",
    "-map",
    "[aout]",
    ...encodeArgs
  );

  return args;
}

// ---------------------------------------------------------------------------
// Probing & local pipeline orchestration
// ---------------------------------------------------------------------------

export function probeMedia(filePath) {
  const output = execFileSync(
    "ffprobe",
    ["-v", "error", "-show_streams", "-show_format", "-of", "json", filePath],
    { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], env: sanitizedChildEnv() }
  );
  const parsed = JSON.parse(output);
  const streams = Array.isArray(parsed.streams) ? parsed.streams : [];
  const hasAudio = streams.some((s) => s.codec_type === "audio");
  const hasVideo = streams.some((s) => s.codec_type === "video");
  const durationSec = Number(parsed.format?.duration ?? 0);
  return {
    hasAudio,
    hasVideo,
    durationSec: Number.isFinite(durationSec) ? durationSec : 0,
    streams,
    format: parsed.format || {},
  };
}

const SAFE_IMAGE_EXTS = new Set([".png", ".jpg", ".jpeg", ".gif", ".webp"]);

function flattenAvatarFirstFrame(magickBin, avatarPath, workDir) {
  if (!avatarPath) {
    return null;
  }
  const rawExt = extname(avatarPath).toLowerCase();
  const ext = SAFE_IMAGE_EXTS.has(rawExt) ? rawExt : "";
  const safeCopy = join(workDir, `avatar-source${ext}`);
  const outPng = join(workDir, "avatar-frame0.png");
  copyFileSync(avatarPath, safeCopy);
  execFileSync(
    magickBin,
    [`${safeCopy}[0]`, "-auto-orient", "-depth", "8", outPng],
    { stdio: "pipe", env: sanitizedChildEnv() }
  );
  return outPng;
}

export function renderReelFromLocalClips({
  spec,
  clipPaths = [],
  avatarPath = null,
  badgePath = null,
  outputPath,
  workDir,
  introDurationSec = DEFAULT_INTRO_SEC,
  outroDurationSec = DEFAULT_OUTRO_SEC,
  maxClipDurationSec = DEFAULT_MAX_CLIP_SEC,
  transitionSec = DEFAULT_TRANSITION_SEC,
  fontPath = null,
  requireClips = false,
}) {
  if (!outputPath) {
    throw new Error("renderReelFromLocalClips requires outputPath");
  }
  const limitedClips = clipPaths.slice(0, MAX_CLIPS);
  if (requireClips && limitedClips.length === 0) {
    throw new Error("Refusing to render highlight reel with zero usable clips");
  }
  const childEnv = sanitizedChildEnv();
  const magickBin = resolveMagickBin();
  const effectiveWorkDir =
    workDir || mkdtempSync(join(tmpdir(), "divine-reel-work-"));
  const ownsWorkDir = !workDir;

  mkdirSync(effectiveWorkDir, { recursive: true });
  mkdirSync(dirname(resolve(outputPath)), { recursive: true });

  try {
    const flatAvatarPath = avatarPath
      ? flattenAvatarFirstFrame(magickBin, avatarPath, effectiveWorkDir)
      : null;

    const introPng = join(effectiveWorkDir, "intro.png");
    const watermarkPng = join(effectiveWorkDir, "watermark.png");
    const outroPng = join(effectiveWorkDir, "outro.png");

    execFileSync(
      magickBin,
      buildIntroMagickArgs({
        awardTitle: spec?.awardTitle || spec?.award_title || "Diviner Award",
        periodLabel: spec?.periodLabel || spec?.period_label || "",
        creatorName: spec?.creatorName || spec?.creator_name || "Divine Creator",
        handle: spec?.handle || "",
        avatarPath: flatAvatarPath,
        badgePath,
        outPng: introPng,
        fontPath,
      }),
      { stdio: "pipe", env: childEnv }
    );

    execFileSync(
      magickBin,
      buildWatermarkMagickArgs({
        awardTitle: spec?.awardTitle || spec?.award_title || "Diviner Award",
        outPng: watermarkPng,
        fontPath,
      }),
      { stdio: "pipe", env: childEnv }
    );

    execFileSync(
      magickBin,
      buildOutroMagickArgs({
        handle: spec?.handle || "",
        reelUrl:
          spec?.reelUrl ||
          spec?.reel_canonical_url ||
          "https://badges.divine.video",
        badgePath,
        outPng: outroPng,
        fontPath,
      }),
      { stdio: "pipe", env: childEnv }
    );

    const introMp4 = join(effectiveWorkDir, "00-intro.mp4");
    const outroMp4 = join(effectiveWorkDir, "99-outro.mp4");

    execFileSync(
      "ffmpeg",
      buildCardVideoArgs({
        imagePath: introPng,
        outputPath: introMp4,
        durationSec: introDurationSec,
      }),
      { stdio: "pipe", env: childEnv }
    );

    execFileSync(
      "ffmpeg",
      buildCardVideoArgs({
        imagePath: outroPng,
        outputPath: outroMp4,
        durationSec: outroDurationSec,
      }),
      { stdio: "pipe", env: childEnv }
    );

    const segmentPaths = [introMp4];
    let renderedClipCount = 0;
    for (let i = 0; i < limitedClips.length; i++) {
      const clipPath = limitedClips[i];
      const normalizedPath = join(
        effectiveWorkDir,
        `${String(i + 1).padStart(2, "0")}-clip.mp4`
      );
      try {
        const info = probeMedia(clipPath);
        execFileSync(
          "ffmpeg",
          buildClipNormalizeArgs({
            inputPath: clipPath,
            watermarkPng,
            outputPath: normalizedPath,
            hasAudio: info.hasAudio,
            maxDurationSec: maxClipDurationSec,
          }),
          { stdio: "pipe", env: childEnv }
        );
        segmentPaths.push(normalizedPath);
        renderedClipCount += 1;
      } catch (err) {
        if (err?.code === "ENOENT") {
          throw err;
        }
        console.warn(
          `warning: skipping undecodable clip #${i + 1} (${clipPath}): ${err.message}`
        );
      }
    }
    if (requireClips && renderedClipCount === 0) {
      throw new Error("Refusing to render highlight reel with zero usable clips");
    }
    segmentPaths.push(outroMp4);

    const segmentSpecs = segmentPaths.map((segPath) => ({
      path: segPath,
      durationSec: probeMedia(segPath).durationSec,
    }));

    execFileSync(
      "ffmpeg",
      buildXfadeConcatArgs({
        segmentSpecs,
        outputPath,
        transitionSec,
      }),
      { stdio: "pipe", env: childEnv }
    );

    return {
      outputPath,
      segmentCount: segmentSpecs.length,
      clipCount: renderedClipCount,
    };
  } finally {
    if (ownsWorkDir) {
      rmSync(effectiveWorkDir, { recursive: true, force: true });
    }
  }
}

// ---------------------------------------------------------------------------
// Pure-Node BIP-340 Schnorr signer + NIP-19 nsec1 decoder + BUD-02 Blossom PUT
// ---------------------------------------------------------------------------

const SECP_P =
  0xfffffffffffffffffffffffffffffffffffffffffffffffffffffffefffffc2fn;
const SECP_N =
  0xfffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141n;
const SECP_GX =
  0x79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798n;
const SECP_GY =
  0x483ada7726a3c4655da4fbfc0e1108a8fd17b448a68554199c47d08ffb10d4b8n;
const SECP_G = { x: SECP_GX, y: SECP_GY };

const BECH32_CHARSET = "qpzry9x8gf2tvdw0s3jn54khce6mua7l";

function mod(a, m = SECP_P) {
  const r = a % m;
  return r >= 0n ? r : r + m;
}

function modPow(base, exp, m) {
  let result = 1n;
  let b = mod(base, m);
  let e = exp;
  while (e > 0n) {
    if (e & 1n) {
      result = (result * b) % m;
    }
    e >>= 1n;
    b = (b * b) % m;
  }
  return result;
}

function modInv(a, m = SECP_P) {
  return modPow(a, m - 2n, m);
}

function pointAdd(p1, p2) {
  if (!p1) return p2;
  if (!p2) return p1;
  if (p1.x === p2.x) {
    if (p1.y !== p2.y) return null;
    const lambda = mod(3n * p1.x * p1.x * modInv(2n * p1.y));
    const x3 = mod(lambda * lambda - 2n * p1.x);
    const y3 = mod(lambda * (p1.x - x3) - p1.y);
    return { x: x3, y: y3 };
  }
  const lambda = mod((p2.y - p1.y) * modInv(p2.x - p1.x));
  const x3 = mod(lambda * lambda - p1.x - p2.x);
  const y3 = mod(lambda * (p1.x - x3) - p1.y);
  return { x: x3, y: y3 };
}

function pointMul(k, point = SECP_G) {
  let result = null;
  let addend = point;
  let scalar = k;
  while (scalar > 0n) {
    if (scalar & 1n) {
      result = pointAdd(result, addend);
    }
    addend = pointAdd(addend, addend);
    scalar >>= 1n;
  }
  return result;
}

function liftX(x) {
  if (x >= SECP_P) return null;
  const c = mod(modPow(x, 3n, SECP_P) + 7n, SECP_P);
  const y = modPow(c, (SECP_P + 1n) / 4n, SECP_P);
  if (mod(y * y, SECP_P) !== c) return null;
  return { x, y: (y & 1n) === 0n ? y : SECP_P - y };
}

function bigIntToBytes32(value) {
  return Buffer.from(value.toString(16).padStart(64, "0"), "hex");
}

function bytesToBigInt(bytes) {
  return BigInt(`0x${Buffer.from(bytes).toString("hex")}`);
}

function sha256(...buffers) {
  const hash = createHash("sha256");
  for (const buf of buffers) {
    hash.update(buf);
  }
  return hash.digest();
}

function taggedHash(tag, ...buffers) {
  const tagDigest = sha256(Buffer.from(tag, "utf8"));
  return sha256(tagDigest, tagDigest, ...buffers);
}

function bech32Polymod(values) {
  const generators = [0x3b6a57b2, 0x26508e6d, 0x1ea119fa, 0x3d4233dd, 0x2a1462b3];
  let chk = 1;
  for (const v of values) {
    const b = chk >> 25;
    chk = ((chk & 0x1ffffff) << 5) ^ v;
    for (let i = 0; i < 5; i++) {
      if ((b >> i) & 1) {
        chk ^= generators[i];
      }
    }
  }
  return chk;
}

function bech32HrpExpand(hrp) {
  const out = [];
  for (let i = 0; i < hrp.length; i++) out.push(hrp.charCodeAt(i) >> 5);
  out.push(0);
  for (let i = 0; i < hrp.length; i++) out.push(hrp.charCodeAt(i) & 31);
  return out;
}

export function decodeNsec(value) {
  const trimmed = String(value ?? "").trim();
  if (/^[0-9a-fA-F]{64}$/.test(trimmed)) {
    return trimmed.toLowerCase();
  }
  const lower = trimmed.toLowerCase();
  const pos = lower.lastIndexOf("1");
  if (pos < 1 || pos + 7 > lower.length) {
    throw new Error("invalid nsec format");
  }
  const hrp = lower.slice(0, pos);
  if (hrp !== "nsec") {
    throw new Error(`expected nsec prefix, got ${hrp}`);
  }
  const data = [];
  for (let i = pos + 1; i < lower.length; i++) {
    const idx = BECH32_CHARSET.indexOf(lower[i]);
    if (idx === -1) {
      throw new Error("invalid bech32 character in nsec");
    }
    data.push(idx);
  }
  if (bech32Polymod([...bech32HrpExpand(hrp), ...data]) !== 1) {
    throw new Error("invalid nsec checksum");
  }
  const words = data.slice(0, -6);
  let acc = 0;
  let bits = 0;
  const bytes = [];
  for (const word of words) {
    acc = (acc << 5) | word;
    bits += 5;
    while (bits >= 8) {
      bits -= 8;
      bytes.push((acc >> bits) & 0xff);
    }
  }
  if (bits >= 5 || ((acc << (8 - bits)) & 0xff) !== 0) {
    throw new Error("invalid nsec padding");
  }
  if (bytes.length !== 32) {
    throw new Error(`expected 32-byte nsec payload, got ${bytes.length}`);
  }
  return Buffer.from(bytes).toString("hex");
}

export function derivePublicKeyHex(secretKey) {
  const skHex = decodeNsec(secretKey);
  const d = BigInt(`0x${skHex}`);
  if (d <= 0n || d >= SECP_N) {
    throw new Error("secret key out of range");
  }
  const p = pointMul(d);
  return bigIntToBytes32(p.x).toString("hex");
}

export function schnorrSignHex(msgHex, secretKey, auxRandHex = null) {
  const skHex = decodeNsec(secretKey);
  const msgBytes = Buffer.from(msgHex, "hex");
  if (msgBytes.length !== 32) {
    throw new Error("message must be 32 bytes");
  }
  const auxBytes = auxRandHex
    ? Buffer.from(auxRandHex, "hex")
    : randomBytes(32);
  if (auxBytes.length !== 32) {
    throw new Error("auxRand must be 32 bytes");
  }

  const d0 = BigInt(`0x${skHex}`);
  if (d0 <= 0n || d0 >= SECP_N) {
    throw new Error("secret key out of range");
  }
  const p = pointMul(d0);
  const d = (p.y & 1n) === 0n ? d0 : SECP_N - d0;
  const pxBytes = bigIntToBytes32(p.x);

  const auxHash = taggedHash("BIP0340/aux", auxBytes);
  const t = d ^ bytesToBigInt(auxHash);
  const nonceHash = taggedHash(
    "BIP0340/nonce",
    bigIntToBytes32(t),
    pxBytes,
    msgBytes
  );
  const k0 = mod(bytesToBigInt(nonceHash), SECP_N);
  if (k0 === 0n) {
    throw new Error("nonce derivation failed");
  }
  const r = pointMul(k0);
  const k = (r.y & 1n) === 0n ? k0 : SECP_N - k0;
  const rxBytes = bigIntToBytes32(r.x);

  const challengeHash = taggedHash("BIP0340/challenge", rxBytes, pxBytes, msgBytes);
  const e = mod(bytesToBigInt(challengeHash), SECP_N);
  const s = mod(k + e * d, SECP_N);

  return Buffer.concat([rxBytes, bigIntToBytes32(s)]).toString("hex");
}

export function schnorrVerifyHex(sigHex, msgHex, pubkeyHex) {
  const sig = Buffer.from(sigHex, "hex");
  const msg = Buffer.from(msgHex, "hex");
  const pk = Buffer.from(pubkeyHex, "hex");
  if (sig.length !== 64 || msg.length !== 32 || pk.length !== 32) {
    return false;
  }
  const p = liftX(bytesToBigInt(pk));
  if (!p) return false;
  const r = bytesToBigInt(sig.subarray(0, 32));
  const s = bytesToBigInt(sig.subarray(32, 64));
  if (r >= SECP_P || s >= SECP_N) return false;
  const e = mod(
    bytesToBigInt(taggedHash("BIP0340/challenge", sig.subarray(0, 32), pk, msg)),
    SECP_N
  );
  const sG = pointMul(s);
  const eP = pointMul(e, p);
  const negEP = eP ? { x: eP.x, y: SECP_P - eP.y } : null;
  const R = pointAdd(sG, negEP);
  if (!R || (R.y & 1n) !== 0n || R.x !== r) {
    return false;
  }
  return true;
}

export function buildSignedBlossomAuthEvent({
  secretKey,
  host,
  sha256: sha256Hex,
  createdAt = Math.floor(Date.now() / 1000),
  expiresAt = createdAt + 300,
}) {
  const pubkey = derivePublicKeyHex(secretKey);
  const kind = 24242;
  const content = "Authorize upload";
  const tags = [
    ["t", "upload"],
    ["x", sha256Hex],
    ["expiration", String(expiresAt)],
    ["server", host],
  ];
  const serialized = JSON.stringify([0, pubkey, createdAt, kind, tags, content]);
  const id = sha256(Buffer.from(serialized, "utf8")).toString("hex");
  const sig = schnorrSignHex(id, secretKey);
  return { id, pubkey, created_at: createdAt, kind, tags, content, sig };
}

export async function uploadMp4ToBlossom({
  filePath,
  secretKey,
  endpoint = DEFAULT_BLOSSOM_ENDPOINT,
  expiresInSeconds = 300,
}) {
  if (!secretKey) {
    throw new Error("NOSTR_ISSUER_NSEC is required for --upload");
  }
  if (!isSafeHttpsUrl(endpoint)) {
    throw new Error(`refusing to upload to invalid Blossom endpoint: ${endpoint}`);
  }
  const bytes = readFileSync(filePath);
  const fileSha256 = sha256(bytes).toString("hex");
  const uploadUrl = new URL("/upload", endpoint).toString();
  const host = new URL(endpoint).host;
  const createdAt = Math.floor(Date.now() / 1000);
  const signedAuth = buildSignedBlossomAuthEvent({
    secretKey,
    host,
    sha256: fileSha256,
    createdAt,
    expiresAt: createdAt + expiresInSeconds,
  });
  const authHeader = `Nostr ${Buffer.from(
    JSON.stringify(signedAuth),
    "utf8"
  ).toString("base64")}`;

  const response = await fetch(uploadUrl, {
    method: "PUT",
    headers: {
      Authorization: authHeader,
      "Content-Type": "video/mp4",
      "X-Sha256": fileSha256,
    },
    body: bytes,
  });
  if (!response.ok) {
    const detail = await response.text().catch(() => "");
    throw new Error(
      `Blossom upload failed with ${response.status}${detail ? `: ${detail}` : ""}`
    );
  }
  const payload = await response.json();
  const url = payload?.url || payload?.download_url || payload?.blob?.url || null;
  if (!isSafeHttpsUrl(url)) {
    throw new Error(`Blossom upload returned invalid URL: ${String(url)}`);
  }
  return {
    url,
    sha256: payload?.sha256 || payload?.sha256_hex || fileSha256,
    type: payload?.type || payload?.mime || "video/mp4",
  };
}

export async function writebackReelMp4Url({
  badgesBase = DEFAULT_BADGES_BASE,
  awardSlug,
  periodKey,
  reelMp4Url,
  adminToken,
}) {
  if (!adminToken) {
    throw new Error("ADMIN_TOKEN is required for --writeback");
  }
  if (!isSafeHttpsUrl(badgesBase)) {
    throw new Error(`refusing to write back to invalid badgesBase: ${badgesBase}`);
  }
  if (!isSafeHttpsUrl(reelMp4Url)) {
    throw new Error(`refusing to write back invalid reel_mp4_url: ${reelMp4Url}`);
  }
  const base = badgesBase.replace(/\/+$/, "");
  const endpoint = `${base}/admin/awards/${encodeURIComponent(
    awardSlug
  )}/${encodeURIComponent(periodKey)}/reel-mp4`;

  const response = await fetch(endpoint, {
    method: "POST",
    headers: {
      Authorization: `Bearer ${adminToken}`,
      "Content-Type": "application/json",
    },
    body: JSON.stringify({ reel_mp4_url: reelMp4Url }),
  });
  if (!response.ok) {
    const detail = await response.text().catch(() => "");
    throw new Error(
      `writeback failed with ${response.status}${detail ? `: ${detail}` : ""}`
    );
  }
  return response.json();
}

// ---------------------------------------------------------------------------
// Remote download + spec adapters
// ---------------------------------------------------------------------------

function extractHandleFromSpec(spec) {
  if (spec.handle) {
    return spec.handle;
  }
  if (spec.nip05) {
    const cleaned = String(spec.nip05).trim();
    if (cleaned.startsWith("_@")) {
      return `@${cleaned.slice(2)}`;
    }
    return cleaned.startsWith("@") ? cleaned : `@${cleaned}`;
  }
  const profileUrl = spec.creator_profile_url || spec.creatorProfileUrl || "";
  if (profileUrl) {
    try {
      const parsed = new URL(profileUrl);
      if (
        parsed.hostname.endsWith(".divine.video") &&
        parsed.hostname !== "divine.video" &&
        parsed.hostname !== "badges.divine.video"
      ) {
        return `@${parsed.hostname}`;
      }
    } catch {
      // ignore invalid URL
    }
  }
  return "";
}

function defaultBadgePathForSlug(awardSlug, rank = null) {
  if (awardSlug === "diviner_of_the_year_2026" || rank === 1) {
    const candidate = join(
      REPO_ROOT,
      "assets/badges/diviner-of-the-year-2026.png"
    );
    if (existsSync(candidate)) return candidate;
  }
  if (awardSlug === "top_10_diviner_2026" || (rank && rank >= 2 && rank <= 10)) {
    const candidate = join(REPO_ROOT, "assets/badges/top-10-diviner-2026.png");
    if (existsSync(candidate)) return candidate;
  }
  const fallback = join(REPO_ROOT, "assets/avatar.png");
  return existsSync(fallback) ? fallback : null;
}

async function downloadToFile(url, destPath) {
  if (!isSafeHttpsUrl(url)) {
    throw new Error(`refusing to download non-HTTPS URL: ${url}`);
  }
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`download failed (${response.status}) for ${url}`);
  }
  const arrayBuf = await response.arrayBuffer();
  writeFileSync(destPath, Buffer.from(arrayBuf));
  return destPath;
}

export async function renderReelFromSpec({
  spec,
  outputPath,
  badgePath = null,
  allowLocalPaths = false,
  requireClips = false,
}) {
  const workDir = mkdtempSync(join(tmpdir(), "divine-reel-cli-"));
  try {
    let avatarPath = null;
    const rawPicture = spec.creator_picture || spec.picture || spec.avatarPath || null;
    if (rawPicture) {
      if (isSafeHttpsUrl(rawPicture)) {
        try {
          avatarPath = await downloadToFile(
            rawPicture,
            join(workDir, "avatar-download")
          );
        } catch (err) {
          console.warn(`warning: skipping avatar download: ${err.message}`);
        }
      } else if (allowLocalPaths && existsSync(rawPicture)) {
        avatarPath = rawPicture;
      } else {
        console.warn(
          `warning: ignoring non-HTTPS avatar path: ${String(rawPicture)}`
        );
      }
    }

    if (avatarPath) {
      const magickBin = resolveMagickBin();
      try {
        avatarPath = flattenAvatarFirstFrame(magickBin, avatarPath, workDir);
      } catch (err) {
        console.warn(
          `warning: skipping invalid avatar (${String(rawPicture)}): ${err.message}`
        );
        avatarPath = null;
      }
    }

    const videos = Array.isArray(spec.videos)
      ? spec.videos
      : Array.isArray(spec.top_videos)
        ? spec.top_videos
        : spec.top_video
          ? [spec.top_video]
          : [];

    const clipPaths = [];
    for (let i = 0; i < videos.length && clipPaths.length < MAX_CLIPS; i++) {
      const video = videos[i];
      const mediaUrl = video?.media_url || video?.mediaUrl || video?.path || null;
      if (!mediaUrl) continue;

      let candidatePath = null;
      if (isSafeHttpsUrl(mediaUrl)) {
        try {
          candidatePath = await downloadToFile(
            mediaUrl,
            join(workDir, `source-clip-${i}.mp4`)
          );
        } catch (err) {
          console.warn(
            `warning: skipping clip #${i + 1} (${mediaUrl}): ${err.message}`
          );
          continue;
        }
      } else if (allowLocalPaths && existsSync(mediaUrl)) {
        candidatePath = mediaUrl;
      } else {
        console.warn(
          `warning: ignoring non-HTTPS clip #${i + 1} path: ${String(mediaUrl)}`
        );
        continue;
      }

      try {
        const info = probeMedia(candidatePath);
        if (info.hasVideo !== true || !(info.durationSec > 0)) {
          console.warn(
            `warning: skipping clip #${i + 1} (${mediaUrl}): missing video stream or zero duration`
          );
          continue;
        }
        clipPaths.push(candidatePath);
      } catch (err) {
        if (err?.code === "ENOENT") {
          throw err;
        }
        console.warn(
          `warning: skipping corrupt clip #${i + 1} (${mediaUrl}): ${err.message}`
        );
      }
    }

    if (requireClips && clipPaths.length === 0) {
      throw new Error("Refusing to render highlight reel with zero usable clips");
    }

    const resolvedBadge =
      badgePath ?? defaultBadgePathForSlug(spec.award_slug || spec.awardSlug, spec.rank);

    return renderReelFromLocalClips({
      spec: {
        awardTitle: spec.award_title || spec.awardTitle || "Diviner Award",
        periodLabel: spec.period_label || spec.periodLabel || "",
        creatorName:
          spec.creator_name ||
          spec.creatorName ||
          spec.display_name ||
          spec.name ||
          "Divine Creator",
        handle: extractHandleFromSpec(spec),
        reelUrl:
          spec.reel_canonical_url ||
          spec.reelUrl ||
          DEFAULT_BADGES_BASE,
      },
      clipPaths,
      avatarPath,
      badgePath: resolvedBadge,
      outputPath,
      workDir: join(workDir, "pipeline"),
      requireClips,
    });
  } finally {
    rmSync(workDir, { recursive: true, force: true });
  }
}

function showcaseCreatorToReelSpec(creator, badgesBase = DEFAULT_BADGES_BASE) {
  const rank = Number(creator.rank);
  const isWinner = rank === 1;
  const base = badgesBase.replace(/\/+$/, "");
  return {
    rank,
    award_title: isWinner
      ? "Diviner of the Year 2026"
      : `#${rank} · Top 10 Diviner of 2026`,
    award_slug: isWinner ? "diviner_of_the_year_2026" : "top_10_diviner_2026",
    period_label: "2026",
    creator_name: creator.display_name || creator.name || creator.pubkey.slice(0, 8),
    nip05: creator.nip05 || "",
    creator_picture: creator.picture || null,
    reel_canonical_url: `${base}/reel/2026/${rank}`,
    videos:
      Array.isArray(creator.top_videos) && creator.top_videos.length > 0
        ? creator.top_videos
        : creator.top_video
          ? [creator.top_video]
          : [],
  };
}

// ---------------------------------------------------------------------------
// CLI entrypoint
// ---------------------------------------------------------------------------

function parseArgs(argv) {
  const opts = {
    input: null,
    output: null,
    outDir: null,
    showcase2026: false,
    rank: null,
    award: null,
    period: null,
    latestMissing: false,
    badgesBase: DEFAULT_BADGES_BASE,
    blossomEndpoint: DEFAULT_BLOSSOM_ENDPOINT,
    upload: false,
    writeback: false,
    help: false,
  };

  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    switch (arg) {
      case "--input":
        opts.input = argv[++i];
        break;
      case "--output":
        opts.output = argv[++i];
        break;
      case "--out-dir":
        opts.outDir = argv[++i];
        break;
      case "--showcase-2026":
        opts.showcase2026 = true;
        break;
      case "--rank":
        opts.rank = Number(argv[++i]);
        break;
      case "--award":
        opts.award = argv[++i];
        break;
      case "--period":
        opts.period = argv[++i];
        break;
      case "--latest-missing":
        opts.latestMissing = true;
        break;
      case "--badges-base":
        opts.badgesBase = argv[++i];
        break;
      case "--blossom-endpoint":
        opts.blossomEndpoint = argv[++i];
        break;
      case "--upload":
        opts.upload = true;
        break;
      case "--writeback":
        opts.writeback = true;
        break;
      case "-h":
      case "--help":
        opts.help = true;
        break;
      default:
        throw new Error(`Unknown argument: ${arg}`);
    }
  }
  return opts;
}

function printHelp() {
  console.log(`Usage:
  node scripts/render-highlight-reel.mjs --input <reel.json> --output <out.mp4> [--upload]
  node scripts/render-highlight-reel.mjs --showcase-2026 [--rank <1..10>] --out-dir <dir> [--upload]
  node scripts/render-highlight-reel.mjs --award <slug> --period <period_key> [--output <out.mp4>] [--badges-base <url>] [--upload] [--writeback]
  node scripts/render-highlight-reel.mjs --latest-missing [--badges-base <url>] [--out-dir <dir>] [--upload] [--writeback]

Environment variables:
  NOSTR_ISSUER_NSEC   Required with --upload (nsec1... or 64-hex secret key for BUD-02 Blossom upload)
  ADMIN_TOKEN         Required with --writeback (Bearer token for POST /admin/awards/<slug>/<period>/reel-mp4)`);
}

async function fetchJson(url) {
  const response = await fetch(url, {
    headers: { Accept: "application/json" },
  });
  if (!response.ok) {
    throw new Error(`GET ${url} failed with ${response.status}`);
  }
  return response.json();
}

export async function processAwardPeriod({
  awardSlug,
  periodKey,
  outputPath,
  badgesBase,
  blossomEndpoint,
  upload,
  writeback,
  skipIfPresent = false,
}) {
  const base = badgesBase.replace(/\/+$/, "");
  const reelUrl = `${base}/api/reels/${encodeURIComponent(
    awardSlug
  )}/${encodeURIComponent(periodKey)}`;
  const spec = await fetchJson(reelUrl);

  if (skipIfPresent && isSafeHttpsUrl(spec.reel_mp4_url)) {
    console.log(
      `Skipping ${awardSlug}/${periodKey}: reel_mp4_url already set (${spec.reel_mp4_url})`
    );
    return { skipped: true, awardSlug, periodKey, reelMp4Url: spec.reel_mp4_url };
  }

  const tempDir = outputPath
    ? null
    : mkdtempSync(join(tmpdir(), "divine-reel-out-"));
  const targetPath =
    outputPath || join(tempDir, `${awardSlug}-${periodKey}.mp4`);

  try {
    const requireClips = Boolean(upload || writeback);
    const rendered = await renderReelFromSpec({
      spec,
      outputPath: targetPath,
      requireClips,
    });
    if (requireClips && rendered.clipCount === 0) {
      throw new Error(
        `Refusing to publish highlight reel for ${awardSlug}/${periodKey} with zero usable clips`
      );
    }
    let uploadedUrl = null;
    if (upload) {
      const uploaded = await uploadMp4ToBlossom({
        filePath: targetPath,
        secretKey: process.env.NOSTR_ISSUER_NSEC,
        endpoint: blossomEndpoint,
      });
      uploadedUrl = uploaded.url;
      console.log(`Uploaded ${awardSlug}/${periodKey}: ${uploadedUrl}`);
    }
    if (writeback) {
      if (!uploadedUrl) {
        throw new Error("--writeback requires --upload so a Blossom MP4 URL is produced");
      }
      await writebackReelMp4Url({
        badgesBase,
        awardSlug,
        periodKey,
        reelMp4Url: uploadedUrl,
        adminToken: process.env.ADMIN_TOKEN,
      });
      console.log(`Recorded reel_mp4_url for ${awardSlug}/${periodKey}`);
    }
    return {
      skipped: false,
      awardSlug,
      periodKey,
      outputPath: tempDir ? null : targetPath,
      reelMp4Url: uploadedUrl,
    };
  } finally {
    if (tempDir) {
      rmSync(tempDir, { recursive: true, force: true });
    }
  }
}

export async function runLatestMissing({
  badgesBase = DEFAULT_BADGES_BASE,
  outDir = null,
  blossomEndpoint = DEFAULT_BLOSSOM_ENDPOINT,
  upload = false,
  writeback = false,
  processAwardPeriodFn = processAwardPeriod,
} = {}) {
  const base = badgesBase.replace(/\/+$/, "");
  if (outDir) {
    mkdirSync(outDir, { recursive: true });
  }
  const results = [];
  const errors = [];
  for (const awardSlug of RECURRING_AWARD_SLUGS) {
    try {
      const winners = await fetchJson(
        `${base}/api/awards/${encodeURIComponent(awardSlug)}/winners?offset=0&limit=1`
      );
      const latestPeriod = winners?.entries?.[0]?.period_key;
      if (!latestPeriod) {
        console.log(`No winners found yet for ${awardSlug}`);
        continue;
      }
      const outPath = outDir
        ? join(outDir, `${awardSlug}-${latestPeriod}.mp4`)
        : null;
      const outcome = await processAwardPeriodFn({
        awardSlug,
        periodKey: latestPeriod,
        outputPath: outPath,
        badgesBase,
        blossomEndpoint,
        upload,
        writeback,
        skipIfPresent: true,
      });
      results.push(outcome);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      console.error(`error: failed processing ${awardSlug}: ${message}`);
      errors.push({ awardSlug, error: message });
    }
  }
  return { results, errors };
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (opts.help) {
    printHelp();
    return;
  }

  if (opts.input) {
    if (!opts.output) {
      throw new Error("--input requires --output <out.mp4>");
    }
    const spec = JSON.parse(readFileSync(opts.input, "utf8"));
    await renderReelFromSpec({
      spec,
      outputPath: opts.output,
      allowLocalPaths: true,
    });
    const summary = { outputPath: opts.output };
    if (opts.upload) {
      const uploaded = await uploadMp4ToBlossom({
        filePath: opts.output,
        secretKey: process.env.NOSTR_ISSUER_NSEC,
        endpoint: opts.blossomEndpoint,
      });
      summary.reel_mp4_url = uploaded.url;
    }
    console.log(JSON.stringify(summary, null, 2));
    return;
  }

  if (opts.showcase2026) {
    if (!opts.outDir) {
      throw new Error("--showcase-2026 requires --out-dir <dir>");
    }
    mkdirSync(opts.outDir, { recursive: true });
    const snapshot = JSON.parse(
      readFileSync(join(REPO_ROOT, "data/showcase_2026.json"), "utf8")
    );
    const entries = snapshot.entries.filter((entry) =>
      opts.rank === null ? true : Number(entry.rank) === opts.rank
    );
    if (entries.length === 0) {
      throw new Error(`No 2026 showcase entry matched rank ${opts.rank}`);
    }
    const results = [];
    for (const creator of entries) {
      const spec = showcaseCreatorToReelSpec(creator, opts.badgesBase);
      const outPath = join(
        opts.outDir,
        `diviner-2026-rank-${String(creator.rank).padStart(2, "0")}.mp4`
      );
      await renderReelFromSpec({
        spec,
        outputPath: outPath,
        requireClips: Boolean(opts.upload),
      });
      const row = { rank: creator.rank, outputPath: outPath };
      if (opts.upload) {
        const uploaded = await uploadMp4ToBlossom({
          filePath: outPath,
          secretKey: process.env.NOSTR_ISSUER_NSEC,
          endpoint: opts.blossomEndpoint,
        });
        row.reel_mp4_url = uploaded.url;
      }
      results.push(row);
    }
    console.log(JSON.stringify(results, null, 2));
    return;
  }

  if (opts.award || opts.period) {
    if (!opts.award || !opts.period) {
      throw new Error("--award and --period must be provided together");
    }
    const result = await processAwardPeriod({
      awardSlug: opts.award,
      periodKey: opts.period,
      outputPath: opts.output,
      badgesBase: opts.badgesBase,
      blossomEndpoint: opts.blossomEndpoint,
      upload: opts.upload,
      writeback: opts.writeback,
      skipIfPresent: false,
    });
    console.log(JSON.stringify(result, null, 2));
    return;
  }

  if (opts.latestMissing) {
    const { results, errors } = await runLatestMissing({
      badgesBase: opts.badgesBase,
      outDir: opts.outDir,
      blossomEndpoint: opts.blossomEndpoint,
      upload: opts.upload,
      writeback: opts.writeback,
    });
    console.log(JSON.stringify(results, null, 2));
    if (errors.length > 0) {
      throw new Error(
        `Failed processing ${errors.length} award slug(s): ${errors
          .map((entry) => entry.awardSlug)
          .join(", ")}`
      );
    }
    return;
  }

  printHelp();
  process.exitCode = 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  main().catch((error) => {
    console.error(error instanceof Error ? error.message : String(error));
    process.exit(1);
  });
}
