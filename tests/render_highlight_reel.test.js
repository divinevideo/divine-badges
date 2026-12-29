import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import test from "node:test";

import {
  buildClipNormalizeArgs,
  buildIntroMagickArgs,
  buildOutroMagickArgs,
  buildSignedBlossomAuthEvent,
  buildWatermarkMagickArgs,
  buildXfadeConcatArgs,
  decodeNsec,
  derivePublicKeyHex,
  renderReelFromLocalClips,
  renderReelFromSpec,
  runLatestMissing,
  sanitizeMagickText,
  schnorrSignHex,
  schnorrVerifyHex,
  uploadMp4ToBlossom,
  writebackReelMp4Url,
} from "../scripts/render-highlight-reel.mjs";

const REPO_ROOT = resolve(new URL("..", import.meta.url).pathname);

function hasCommand(cmd) {
  const probe = spawnSync(cmd, ["-version"], { stdio: "ignore" });
  return !probe.error && probe.status === 0;
}

test("sanitizeMagickText strips control chars and neutralizes @ and % directives", () => {
  assert.equal(sanitizeMagickText("  Hello\n\tWorld\x00!  "), "Hello World !");
  assert.equal(sanitizeMagickText("@/etc/passwd"), "\\@/etc/passwd");
  assert.equal(sanitizeMagickText("@creator 100% real \\ ok"), "\\@creator 100%% real \\\\ ok");
  assert.equal(sanitizeMagickText("a".repeat(200), 20).length, 20);
});

test("buildIntroMagickArgs builds 1080x1920 Divine card with circular avatar and badge", () => {
  const args = buildIntroMagickArgs({
    awardTitle: "Diviner of the Year 2026",
    periodLabel: "2026",
    creatorName: "improvising nate",
    handle: "@improvisingnate.divine.video",
    avatarPath: "/tmp/avatar.png",
    badgePath: "/tmp/badge.png",
    outPng: "/tmp/intro.png",
  });

  assert.ok(args.includes("1080x1920"), "must set 1080x1920 canvas");
  assert.ok(
    args.some((arg) => arg.includes("#07241B")),
    "must use Divine dark green canvas"
  );
  assert.ok(
    args.some((arg) => arg.includes("#FFF140")),
    "must include Divine yellow award pill"
  );
  assert.ok(args.includes("/tmp/avatar.png"), "must include avatar path");
  assert.ok(
    args.some((arg) => arg.includes("220x220")),
    "must size avatar to 220x220"
  );
  assert.ok(
    args.some((arg) => arg.includes("circle")),
    "must apply circular alpha mask to avatar and badge"
  );
  assert.ok(
    args.filter((arg) => arg === "DstIn").length === 2,
    "must use portable DstIn circular masks for both avatar and badge"
  );
  assert.ok(!args.includes("CopyOpacity"), "must not use CopyOpacity");
  assert.ok(args.includes("/tmp/badge.png"), "must composite badge artwork");
  assert.ok(
    args.includes("\\@improvisingnate.divine.video"),
    "must escape leading @ on handle"
  );
  assert.equal(args.at(-1), "/tmp/intro.png");
});

test("buildIntroMagickArgs works without optional avatarPath or badgePath", () => {
  const args = buildIntroMagickArgs({
    awardTitle: "Diviner of the Day",
    periodLabel: "2026-12-27",
    creatorName: "Creator",
    handle: "",
    avatarPath: null,
    badgePath: null,
    outPng: "/tmp/intro-minimal.png",
  });

  assert.ok(args.includes("1080x1920"));
  assert.ok(!args.includes("DstIn"));
  assert.equal(args.at(-1), "/tmp/intro-minimal.png");
});

test("buildWatermarkMagickArgs creates transparent watermark pill PNG", () => {
  const args = buildWatermarkMagickArgs({
    awardTitle: "Diviner of the Week",
    outPng: "/tmp/watermark.png",
  });

  assert.ok(args.includes("xc:none"), "watermark canvas must be transparent");
  assert.ok(
    args.some((arg) => arg.includes("Diviner of the Week") && arg.includes("divine.video")),
    "watermark text must include award title and divine.video"
  );
  assert.equal(args.at(-1), "/tmp/watermark.png");
});

test("buildOutroMagickArgs builds 1080x1920 Divine outro card", () => {
  const args = buildOutroMagickArgs({
    handle: "@creator.divine.video",
    reelUrl: "https://badges.divine.video/reel/diviner_of_the_day/2026-12-27",
    badgePath: "/tmp/badge.png",
    outPng: "/tmp/outro.png",
  });

  assert.ok(args.includes("1080x1920"));
  assert.ok(args.some((arg) => arg.includes("#07241B")));
  assert.ok(args.includes("/tmp/badge.png"));
  assert.ok(args.some((arg) => arg.includes("divine.video")));
  assert.ok(
    args.some((arg) => arg.includes("badges.divine.video/reel/diviner_of_the_day/2026-12-27"))
  );
  assert.equal(args.at(-1), "/tmp/outro.png");
});

test("buildClipNormalizeArgs adds anullsrc for silent clips and overlays watermark", () => {
  const silentArgs = buildClipNormalizeArgs({
    inputPath: "/tmp/silent.mp4",
    watermarkPng: "/tmp/watermark.png",
    outputPath: "/tmp/norm-silent.mp4",
    hasAudio: false,
    maxDurationSec: 6.5,
  });

  assert.ok(silentArgs.includes("/tmp/silent.mp4"));
  assert.ok(silentArgs.includes("/tmp/watermark.png"));
  assert.ok(
    silentArgs.some((arg) => arg.includes("anullsrc")),
    "silent clips must synthesize anullsrc audio"
  );
  const filterGraph = silentArgs[silentArgs.indexOf("-filter_complex") + 1];
  assert.match(filterGraph, /scale=1080:1920/);
  assert.match(filterGraph, /pad=1080:1920/);
  assert.match(filterGraph, /fps=30/);
  assert.match(filterGraph, /overlay=/);
  assert.ok(silentArgs.includes("libx264"));
  assert.ok(silentArgs.includes("yuv420p"));
  assert.ok(silentArgs.includes("aac"));
  assert.ok(silentArgs.includes("48000"));
  assert.ok(silentArgs.includes("+faststart"));
  assert.equal(silentArgs.at(-1), "/tmp/norm-silent.mp4");

  const audioArgs = buildClipNormalizeArgs({
    inputPath: "/tmp/audio.mp4",
    watermarkPng: "/tmp/watermark.png",
    outputPath: "/tmp/norm-audio.mp4",
    hasAudio: true,
    maxDurationSec: 6.5,
  });
  assert.ok(
    !audioArgs.some((arg) => arg.includes("anullsrc")),
    "clips with audio should not inject anullsrc"
  );
  assert.equal(audioArgs.at(-1), "/tmp/norm-audio.mp4");
});

test("buildXfadeConcatArgs chains xfade + acrossfade and falls back cleanly for short/single segments", () => {
  const xfadeArgs = buildXfadeConcatArgs({
    segmentSpecs: [
      { path: "/tmp/s0.mp4", durationSec: 2.0 },
      { path: "/tmp/s1.mp4", durationSec: 4.0 },
      { path: "/tmp/s2.mp4", durationSec: 3.0 },
      { path: "/tmp/s3.mp4", durationSec: 2.0 },
    ],
    outputPath: "/tmp/final.mp4",
    transitionSec: 0.35,
  });

  const graph = xfadeArgs[xfadeArgs.indexOf("-filter_complex") + 1];
  assert.match(graph, /xfade=transition=fade:duration=0\.35:offset=1\.65\b/);
  assert.match(graph, /xfade=transition=fade:duration=0\.35:offset=5\.3\b/);
  assert.match(graph, /xfade=transition=fade:duration=0\.35:offset=7\.95\b/);
  assert.equal((graph.match(/acrossfade=d=0\.35/g) || []).length, 3);
  assert.ok(xfadeArgs.includes("libx264"));
  assert.ok(xfadeArgs.includes("yuv420p"));
  assert.ok(xfadeArgs.includes("aac"));
  assert.ok(xfadeArgs.includes("48000"));
  assert.ok(xfadeArgs.includes("+faststart"));
  assert.equal(xfadeArgs.at(-1), "/tmp/final.mp4");

  const shortFallbackArgs = buildXfadeConcatArgs({
    segmentSpecs: [
      { path: "/tmp/s0.mp4", durationSec: 2.0 },
      { path: "/tmp/s1.mp4", durationSec: 0.5 },
      { path: "/tmp/s2.mp4", durationSec: 2.0 },
    ],
    outputPath: "/tmp/short.mp4",
    transitionSec: 0.35,
  });
  const shortGraph = shortFallbackArgs[shortFallbackArgs.indexOf("-filter_complex") + 1];
  assert.doesNotMatch(shortGraph, /xfade=/);
  assert.match(shortGraph, /concat=n=3:v=1:a=1/);

  const singleArgs = buildXfadeConcatArgs({
    segmentSpecs: [{ path: "/tmp/only.mp4", durationSec: 2.0 }],
    outputPath: "/tmp/only-out.mp4",
    transitionSec: 0.35,
  });
  assert.ok(!singleArgs.includes("-filter_complex"));
  assert.ok(singleArgs.includes("+faststart"));
  assert.equal(singleArgs.at(-1), "/tmp/only-out.mp4");
});

test("pure-Node BIP-340 Schnorr signer matches official BIP-340 and NIP-19 test vectors", () => {
  // BIP-340 test vector 0
  const sk0 = "0000000000000000000000000000000000000000000000000000000000000003";
  const expectedPk0 =
    "f9308a019258c31049344f85f89d5229b531c845836f99b08601f113bce036f9";
  const msg0 = "0000000000000000000000000000000000000000000000000000000000000000";
  const aux0 = "0000000000000000000000000000000000000000000000000000000000000000";
  const expectedSig0 =
    "e907831f80848d1069a5371b402410364bdf1c5f8307b0084c55f1ce2dca821525f66a4a85ea8b71e482a74f382d2ce5ebeee8fdb2172f477df4900d310536c0";

  assert.equal(derivePublicKeyHex(sk0), expectedPk0);
  const sig0 = schnorrSignHex(msg0, sk0, aux0);
  assert.equal(sig0, expectedSig0);
  assert.equal(schnorrVerifyHex(sig0, msg0, expectedPk0), true);

  // NIP-19 official nsec vector
  const nip19Nsec = "nsec1vl029mgpspedva04g90vltkh6fvh240zqtv9k0t9af8935ke9laqsnlfe5";
  const decodedHex = decodeNsec(nip19Nsec);
  assert.equal(
    decodedHex,
    "67dea2ed018072d675f5415ecfaed7d2597555e202d85b3d65ea4e58d2d92ffa"
  );
  assert.equal(
    derivePublicKeyHex(decodedHex),
    "7e7e9c42a91bfef19fa929e5fda1b72e0ebc1a4c1141673e2794234d86addf4e"
  );

  // BUD-02 kind-24242 auth event
  const signedAuth = buildSignedBlossomAuthEvent({
    secretKey: nip19Nsec,
    host: "media.divine.video",
    sha256: "a".repeat(64),
    createdAt: 1700000000,
    expiresAt: 1700000300,
  });
  assert.equal(signedAuth.kind, 24242);
  assert.equal(
    signedAuth.pubkey,
    "7e7e9c42a91bfef19fa929e5fda1b72e0ebc1a4c1141673e2794234d86addf4e"
  );
  assert.deepEqual(signedAuth.tags, [
    ["t", "upload"],
    ["x", "a".repeat(64)],
    ["expiration", "1700000300"],
    ["server", "media.divine.video"],
  ]);
  assert.equal(schnorrVerifyHex(signedAuth.sig, signedAuth.id, signedAuth.pubkey), true);
});

test("renderer script uses argv execution without shell interpolation or ffmpeg drawtext", () => {
  const source = readFileSync(
    join(REPO_ROOT, "scripts/render-highlight-reel.mjs"),
    "utf8"
  );

  assert.match(source, /execFileSync/);
  assert.doesNotMatch(source, /\bexecSync\s*\(/);
  assert.doesNotMatch(source, /\bexec\s*\(/);
  assert.doesNotMatch(source, /shell:\s*true/);
  assert.doesNotMatch(source, /\bdrawtext\b/);
});

test("render-highlight-reels workflow is scheduled, dispatchable, installs ffmpeg + imagemagick, and guards secrets", () => {
  const workflowPath = join(REPO_ROOT, ".github/workflows/render-highlight-reels.yml");
  assert.ok(existsSync(workflowPath), "workflow file must exist");
  const workflow = readFileSync(workflowPath, "utf8");

  assert.match(workflow, /schedule:/);
  assert.match(workflow, /cron:/);
  assert.match(workflow, /workflow_dispatch:/);
  assert.match(workflow, /award_slug:/);
  assert.match(workflow, /period_key:/);
  assert.match(workflow, /ffmpeg/);
  assert.match(workflow, /imagemagick/);
  assert.match(workflow, /scripts\/render-highlight-reel\.mjs/);
  assert.match(workflow, /NOSTR_ISSUER_NSEC/);
  assert.match(workflow, /ADMIN_TOKEN/);
  assert.match(workflow, /steps\.secrets\.outputs\.configured == 'true'/);
  assert.doesNotMatch(workflow, /badges_base:/, "workflow must not accept freeform badges_base input");
  assert.match(workflow, /BADGES_BASE:\s*https:\/\/badges\.divine\.video/);
});

test("uploadMp4ToBlossom and writebackReelMp4Url reject non-HTTPS and unsafe endpoints before sending credentials", async () => {
  const validSk = "0000000000000000000000000000000000000000000000000000000000000003";
  for (const badEndpoint of [
    "http://media.divine.video",
    "https://user:pass@media.divine.video",
    "javascript:alert(1)",
    "not a url",
  ]) {
    await assert.rejects(
      () =>
        uploadMp4ToBlossom({
          filePath: join(REPO_ROOT, "assets/avatar.png"),
          secretKey: validSk,
          endpoint: badEndpoint,
        }),
      /invalid Blossom endpoint/
    );
    await assert.rejects(
      () =>
        writebackReelMp4Url({
          badgesBase: badEndpoint,
          awardSlug: "diviner_of_the_day",
          periodKey: "2026-12-27",
          reelMp4Url: "https://media.divine.video/abc.mp4",
          adminToken: "secret-token",
        }),
      /invalid badgesBase/
    );
  }
});

test(
  "integration: renderReelFromLocalClips stitches mixed silent 720x1280 24fps + 1080x1920 60fps audio clips into 1080x1920 H.264/AAC MP4",
  {
    skip: !(
      hasCommand("ffmpeg") &&
      hasCommand("ffprobe") &&
      (hasCommand("magick") || hasCommand("convert"))
    ),
  },
  () => {
    const workDir = mkdtempSync(join(tmpdir(), "divine-reel-test-"));
    const magickBin = hasCommand("magick") ? "magick" : "convert";
    try {
      const silentClip = join(workDir, "clip-silent-720p-24fps.mp4");
      const audioClip = join(workDir, "clip-audio-1080p-60fps.mp4");
      const avatarPng = join(workDir, "avatar.png");
      const outputMp4 = join(workDir, "highlight-reel.mp4");

      // Synthetic Clip 1: silent 720x1280 24fps 2.0s H.264 MP4
      execFileSync("ffmpeg", [
        "-y",
        "-f",
        "lavfi",
        "-i",
        "color=c=#27C58B:s=720x1280:r=24:d=2.0",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-an",
        silentClip,
      ], { stdio: "pipe" });

      // Synthetic Clip 2: 1080x1920 60fps 2.0s H.264 + 440Hz AAC audio
      execFileSync("ffmpeg", [
        "-y",
        "-f",
        "lavfi",
        "-i",
        "color=c=#FF7FAF:s=1080x1920:r=60:d=2.0",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=44100:duration=2.0",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-shortest",
        audioClip,
      ], { stdio: "pipe" });

      // Synthetic local avatar PNG: bright yellow corners (#FFF140) with pink
      // center circle (#FF7FAF) so pixel checks verify both avatar circular
      // masking and that the badge corner does not notch the avatar.
      execFileSync(magickBin, [
        "-size",
        "256x256",
        "xc:#FFF140",
        "-fill",
        "#FF7FAF",
        "-draw",
        "circle 128,128 128,24",
        "-depth",
        "8",
        avatarPng,
      ], { stdio: "pipe" });

      const renderWorkDir = join(workDir, "render-work");
      renderReelFromLocalClips({
        spec: {
          awardTitle: "Diviner of the Year 2026",
          periodLabel: "2026",
          creatorName: "Test Creator",
          handle: "@testcreator.divine.video",
          reelUrl: "https://badges.divine.video/reel/2026/1",
        },
        clipPaths: [silentClip, audioClip],
        avatarPath: avatarPng,
        badgePath: join(REPO_ROOT, "assets/badges/diviner-of-the-year-2026.png"),
        outputPath: outputMp4,
        workDir: renderWorkDir,
      });

      // Verify circular masking on rendered intro.png pixels:
      // 1) (430, 500) is top-left corner of the 220x220 avatar bounding box -> must be background #07241B, not #FFF140.
      // 2) (611, 585) is top-left corner of the 148x148 badge bounding box overlapping the avatar -> must show avatar pink #FF7FAF, not a square badge notch.
      // 3) (758, 585) is top-right corner of the 148x148 badge bounding box over background -> must be background #07241B.
      const introPng = join(renderWorkDir, "intro.png");
      const probePixel = (x, y) =>
        execFileSync(
          magickBin,
          [introPng, "-format", `%[hex:u.p{${x},${y}}]`, "info:"],
          { encoding: "utf8" }
        ).trim().slice(0, 6).toUpperCase();

      assert.equal(
        probePixel(430, 500),
        "07241B",
        "avatar bounding-box corner must be masked to background #07241B"
      );
      assert.equal(
        probePixel(611, 585),
        "FF7FAF",
        "badge bounding-box corner overlapping avatar must be masked so avatar pink shows through"
      );
      assert.equal(
        probePixel(758, 585),
        "07241B",
        "badge bounding-box outer corner must be masked to background #07241B"
      );

      assert.ok(existsSync(outputMp4), "output MP4 must be written");
      assert.ok(statSync(outputMp4).size > 10_000, "output MP4 must be non-trivial");

      const probeRaw = execFileSync(
        "ffprobe",
        ["-v", "error", "-show_streams", "-show_format", "-of", "json", outputMp4],
        { encoding: "utf8" }
      );
      const probe = JSON.parse(probeRaw);
      const videoStream = probe.streams.find((stream) => stream.codec_type === "video");
      const audioStream = probe.streams.find((stream) => stream.codec_type === "audio");

      assert.ok(videoStream, "output must have a video stream");
      assert.equal(videoStream.codec_name, "h264");
      assert.equal(videoStream.width, 1080);
      assert.equal(videoStream.height, 1920);
      assert.equal(videoStream.pix_fmt, "yuv420p");

      assert.ok(audioStream, "output must have an audio stream");
      assert.equal(audioStream.codec_name, "aac");
      assert.equal(audioStream.sample_rate, "48000");
      assert.equal(audioStream.channels, 2);

      // intro (2.0) + clip1 (2.0) + clip2 (2.0) + outro (2.0) - 3 * 0.35 = ~6.95s
      const durationSec = Number(probe.format.duration);
      assert.ok(
        durationSec >= 6.2 && durationSec <= 7.6,
        `expected duration around 6.95s with transitions, got ${durationSec}s`
      );

      // Also verify 0-clip trophy-only reel renders valid 1080x1920 H.264/AAC MP4
      const trophyOnlyMp4 = join(workDir, "trophy-only.mp4");
      renderReelFromLocalClips({
        spec: {
          awardTitle: "Diviner of the Day",
          periodLabel: "2026-12-27",
          creatorName: "Trophy Winner",
          handle: "@trophy.divine.video",
          reelUrl: "https://badges.divine.video/reel/diviner_of_the_day/2026-12-27",
        },
        clipPaths: [],
        avatarPath: null,
        badgePath: join(REPO_ROOT, "assets/avatar.png"),
        outputPath: trophyOnlyMp4,
        workDir: join(workDir, "trophy-work"),
      });
      const trophyProbe = JSON.parse(
        execFileSync(
          "ffprobe",
          ["-v", "error", "-show_streams", "-show_format", "-of", "json", trophyOnlyMp4],
          { encoding: "utf8" }
        )
      );
      const trophyVideo = trophyProbe.streams.find((s) => s.codec_type === "video");
      const trophyAudio = trophyProbe.streams.find((s) => s.codec_type === "audio");
      assert.equal(trophyVideo?.codec_name, "h264");
      assert.equal(trophyVideo?.width, 1080);
      assert.equal(trophyVideo?.height, 1920);
      assert.equal(trophyAudio?.codec_name, "aac");
      assert.equal(trophyAudio?.sample_rate, "48000");
    } finally {
      rmSync(workDir, { recursive: true, force: true });
    }
  }
);

test(
  "integration: renderReelFromSpec skips corrupt local/downloaded avatar and clips and ignores local paths in remote mode",
  {
    skip: !(
      hasCommand("ffmpeg") &&
      hasCommand("ffprobe") &&
      (hasCommand("magick") || hasCommand("convert"))
    ),
  },
  async () => {
    const workDir = mkdtempSync(join(tmpdir(), "divine-reel-resilience-"));
    const originalFetch = globalThis.fetch;
    try {
      const validClip = join(workDir, "valid-clip.mp4");
      const corruptClip = join(workDir, "corrupt-clip.mp4");
      const audioOnlyClip = join(workDir, "audio-only.m4a");
      const corruptAvatar = join(workDir, "corrupt-avatar.png");
      const validAvatar = join(workDir, "valid-avatar.png");

      execFileSync(
        "ffmpeg",
        [
          "-y",
          "-f",
          "lavfi",
          "-i",
          "color=c=#27C58B:s=720x1280:r=30:d=2.0",
          "-c:v",
          "libx264",
          "-pix_fmt",
          "yuv420p",
          "-an",
          validClip,
        ],
        { stdio: "pipe" }
      );

      execFileSync(
        "ffmpeg",
        [
          "-y",
          "-f",
          "lavfi",
          "-i",
          "sine=frequency=440:sample_rate=44100:duration=1.5",
          "-c:a",
          "aac",
          audioOnlyClip,
        ],
        { stdio: "pipe" }
      );

      writeFileSync(corruptClip, "<html>502 Bad Gateway</html>");
      writeFileSync(corruptAvatar, "<html>Not an image</html>");

      const magickBin = hasCommand("magick") ? "magick" : "convert";
      execFileSync(
        magickBin,
        ["-size", "128x128", "xc:#FFF140", "-depth", "8", validAvatar],
        { stdio: "pipe" }
      );

      // 1) Local input mode (--input): corrupt local avatar + corrupt/audio-only clips are skipped,
      // remaining valid clip produces a valid MP4.
      const localOutMp4 = join(workDir, "local-resilient.mp4");
      const localRes = await renderReelFromSpec({
        spec: {
          award_title: "Diviner of the Day",
          period_label: "2026-12-28",
          creator_name: "Resilient Creator",
          handle: "@resilient.divine.video",
          creator_picture: corruptAvatar,
          videos: [
            { media_url: corruptClip },
            { media_url: audioOnlyClip },
            { media_url: validClip },
          ],
        },
        outputPath: localOutMp4,
        allowLocalPaths: true,
      });

      assert.equal(localRes.clipCount, 1);
      assert.equal(localRes.segmentCount, 3);
      assert.ok(existsSync(localOutMp4));
      const localProbe = JSON.parse(
        execFileSync(
          "ffprobe",
          ["-v", "error", "-show_streams", "-show_format", "-of", "json", localOutMp4],
          { encoding: "utf8" }
        )
      );
      const localVideo = localProbe.streams.find((s) => s.codec_type === "video");
      assert.equal(localVideo?.codec_name, "h264");
      assert.equal(localVideo?.width, 1080);
      assert.equal(localVideo?.height, 1920);

      // 2) Remote downloaded media returning HTTP 200 HTML error bytes for avatar & clip
      const validClipBytes = readFileSync(validClip);
      globalThis.fetch = async (url) => {
        if (url === "https://example.test/corrupt-avatar.png") {
          return new Response("<html>502 Bad Gateway</html>", {
            status: 200,
            headers: { "content-type": "text/html" },
          });
        }
        if (url === "https://example.test/corrupt-clip.mp4") {
          return new Response("<html>Not a video</html>", {
            status: 200,
            headers: { "content-type": "text/html" },
          });
        }
        if (url === "https://example.test/valid-clip.mp4") {
          return new Response(validClipBytes, {
            status: 200,
            headers: { "content-type": "video/mp4" },
          });
        }
        throw new Error(`unexpected fetch URL: ${url}`);
      };

      const downloadedOutMp4 = join(workDir, "downloaded-resilient.mp4");
      const downloadedRes = await renderReelFromSpec({
        spec: {
          award_title: "Diviner of the Week",
          period_label: "2026-W52",
          creator_name: "Remote Creator",
          handle: "@remote.divine.video",
          creator_picture: "https://example.test/corrupt-avatar.png",
          videos: [
            { media_url: "https://example.test/corrupt-clip.mp4" },
            { media_url: "https://example.test/valid-clip.mp4" },
          ],
        },
        outputPath: downloadedOutMp4,
      });

      assert.equal(downloadedRes.clipCount, 1);
      assert.equal(downloadedRes.segmentCount, 3);
      assert.ok(existsSync(downloadedOutMp4));

      // 3) Remote mode (allowLocalPaths: false) ignores local file paths in creator_picture and videos[].media_url
      const remoteIgnoredMp4 = join(workDir, "remote-ignores-local.mp4");
      const remoteIgnoredRes = await renderReelFromSpec({
        spec: {
          award_title: "Diviner of the Month",
          period_label: "2026-12",
          creator_name: "No Local Fallback",
          handle: "@nolocal.divine.video",
          creator_picture: validAvatar,
          videos: [{ media_url: validClip }],
        },
        outputPath: remoteIgnoredMp4,
      });

      assert.equal(remoteIgnoredRes.clipCount, 0);
      assert.equal(remoteIgnoredRes.segmentCount, 2);
      const ignoredProbe = JSON.parse(
        execFileSync(
          "ffprobe",
          ["-v", "error", "-show_format", "-of", "json", remoteIgnoredMp4],
          { encoding: "utf8" }
        )
      );
      const ignoredDur = Number(ignoredProbe.format.duration);
      assert.ok(
        ignoredDur >= 3.2 && ignoredDur <= 4.1,
        `expected ~3.65s intro+outro duration when local clip is ignored, got ${ignoredDur}s`
      );
    } finally {
      globalThis.fetch = originalFetch;
      rmSync(workDir, { recursive: true, force: true });
    }
  }
);

test("runLatestMissing isolates per-slug failures and continues remaining award slugs", async () => {
  const originalFetch = globalThis.fetch;
  const attemptedWinners = [];
  const processedSlugs = [];

  try {
    globalThis.fetch = async (url) => {
      attemptedWinners.push(url);
      if (url.includes("/api/awards/diviner_of_the_day/winners")) {
        return new Response("upstream failure", { status: 500 });
      }
      if (url.includes("/api/awards/diviner_of_the_week/winners")) {
        return new Response(
          JSON.stringify({ entries: [{ period_key: "2026-W52" }] }),
          { status: 200, headers: { "content-type": "application/json" } }
        );
      }
      if (url.includes("/api/awards/diviner_of_the_month/winners")) {
        return new Response(
          JSON.stringify({ entries: [{ period_key: "2026-12" }] }),
          { status: 200, headers: { "content-type": "application/json" } }
        );
      }
      throw new Error(`unexpected URL: ${url}`);
    };

    const { results, errors } = await runLatestMissing({
      badgesBase: "https://badges.divine.video",
      processAwardPeriodFn: async ({ awardSlug, periodKey }) => {
        processedSlugs.push(`${awardSlug}/${periodKey}`);
        return { skipped: true, awardSlug, periodKey, reelMp4Url: "https://media.divine.video/ok.mp4" };
      },
    });

    assert.equal(attemptedWinners.length, 3);
    assert.deepEqual(processedSlugs, [
      "diviner_of_the_week/2026-W52",
      "diviner_of_the_month/2026-12",
    ]);
    assert.equal(results.length, 2);
    assert.equal(errors.length, 1);
    assert.equal(errors[0].awardSlug, "diviner_of_the_day");
  } finally {
    globalThis.fetch = originalFetch;
  }
});

test("runLatestMissing refuses to upload or write back when zero clips are usable", async () => {
  const originalFetch = globalThis.fetch;
  const originalNsec = process.env.NOSTR_ISSUER_NSEC;
  const originalToken = process.env.ADMIN_TOKEN;
  const mutationCalls = [];

  try {
    process.env.NOSTR_ISSUER_NSEC =
      "0000000000000000000000000000000000000000000000000000000000000001";
    process.env.ADMIN_TOKEN = "test-admin-token";

    globalThis.fetch = async (url, init = {}) => {
      const method = (init.method || "GET").toUpperCase();
      if (method !== "GET") {
        mutationCalls.push(`${method} ${url}`);
        return new Response(JSON.stringify({ url: "https://media.divine.video/bad.mp4" }), {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      }
      if (url.includes("/api/awards/diviner_of_the_day/winners")) {
        return new Response(
          JSON.stringify({ entries: [{ period_key: "2026-12-27" }] }),
          { status: 200, headers: { "content-type": "application/json" } }
        );
      }
      if (url.includes("/api/awards/diviner_of_the_week/winners")) {
        return new Response(
          JSON.stringify({ entries: [{ period_key: "2026-W52" }] }),
          { status: 200, headers: { "content-type": "application/json" } }
        );
      }
      if (url.includes("/api/awards/diviner_of_the_month/winners")) {
        return new Response(
          JSON.stringify({ entries: [{ period_key: "2026-12" }] }),
          { status: 200, headers: { "content-type": "application/json" } }
        );
      }
      if (url.includes("/api/reels/")) {
        return new Response(
          JSON.stringify({
            award_title: "Diviner of the Day",
            award_slug: "diviner_of_the_day",
            period_label: "2026-12-27",
            creator_name: "Transient Failure Creator",
            reel_canonical_url: "https://badges.divine.video/reel/diviner_of_the_day/2026-12-27",
            reel_mp4_url: null,
            videos: [],
          }),
          { status: 200, headers: { "content-type": "application/json" } }
        );
      }
      throw new Error(`unexpected URL: ${url}`);
    };

    const { results, errors } = await runLatestMissing({
      badgesBase: "https://badges.divine.video",
      upload: true,
      writeback: true,
    });

    assert.equal(results.length, 0);
    assert.equal(errors.length, 3);
    assert.deepEqual(mutationCalls, []);
    for (const entry of errors) {
      assert.match(entry.error, /zero usable clips/i);
    }
  } finally {
    globalThis.fetch = originalFetch;
    if (originalNsec === undefined) {
      delete process.env.NOSTR_ISSUER_NSEC;
    } else {
      process.env.NOSTR_ISSUER_NSEC = originalNsec;
    }
    if (originalToken === undefined) {
      delete process.env.ADMIN_TOKEN;
    } else {
      process.env.ADMIN_TOKEN = originalToken;
    }
  }
});
