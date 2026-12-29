import test from "node:test";
import assert from "node:assert/strict";

import {
  advanceIndex,
  initReelPlayer,
  isSafeHttpUrl,
  isSafeHttpsUrl,
  shareReel,
} from "./reel.js";

function createFakeElement(tag, initialAttrs = {}, initialProps = {}) {
  const attrs = new Map(
    Object.entries(initialAttrs).map(([key, value]) => [key, String(value)])
  );
  const listeners = new Map();
  const classes = new Set(
    String(initialProps.className || "")
      .split(/\s+/)
      .filter(Boolean)
  );

  return {
    tag,
    tagName: tag.toUpperCase(),
    className: initialProps.className || "",
    textContent: initialProps.textContent || "",
    src: initialAttrs.src || "",
    loop: attrs.has("loop"),
    isContentEditable: Boolean(initialProps.isContentEditable),
    dataset: { ...(initialProps.dataset || {}) },
    style: {},
    played: false,
    classList: {
      add(name) {
        classes.add(name);
      },
      remove(name) {
        classes.delete(name);
      },
      contains(name) {
        return classes.has(name);
      },
    },
    setAttribute(name, value) {
      attrs.set(name, String(value));
      if (name === "src") {
        this.src = String(value);
      }
      if (name === "loop") {
        this.loop = true;
      }
    },
    getAttribute(name) {
      return attrs.get(name) ?? null;
    },
    removeAttribute(name) {
      attrs.delete(name);
      if (name === "src") {
        this.src = "";
      }
      if (name === "loop") {
        this.loop = false;
      }
    },
    addEventListener(type, handler) {
      if (!listeners.has(type)) {
        listeners.set(type, []);
      }
      listeners.get(type).push(handler);
    },
    removeEventListener(type, handler) {
      const list = listeners.get(type);
      if (!list) return;
      listeners.set(
        type,
        list.filter((fn) => fn !== handler)
      );
    },
    dispatch(type, event = {}) {
      const list = listeners.get(type) || [];
      const payload = {
        target: this,
        defaultPrevented: false,
        preventDefault() {
          this.defaultPrevented = true;
        },
        ...event,
      };
      for (const handler of list) {
        handler(payload);
      }
      return payload;
    },
    play() {
      this.played = true;
      return Promise.resolve();
    },
  };
}

function createFakeReelDocument({
  video = null,
  titleEl = null,
  watchEl = null,
  clipButtons = [],
  shareButtons = [],
  autoplayBtn = null,
  locationHref = "https://badges.divine.video/reel/diviner_of_the_day/2026-12-26",
  docTitle = "Creator · Diviner of the Day",
} = {}) {
  const docListeners = new Map();
  return {
    title: docTitle,
    location: { href: locationHref },
    activeElement: null,
    querySelector(selector) {
      if (selector === ".reel-stage-player") return video;
      if (selector === ".reel-stage-title") return titleEl;
      if (selector === ".reel-stage-watch") return watchEl;
      if (selector === ".reel-autoplay-btn") return autoplayBtn;
      if (selector === ".reel-share-btn") return shareButtons[0] || null;
      if (selector === ".reel-clip-btn") return clipButtons[0] || null;
      return null;
    },
    querySelectorAll(selector) {
      if (selector === ".reel-clip-btn") return clipButtons;
      if (selector === ".reel-share-btn") return shareButtons;
      return [];
    },
    addEventListener(type, handler) {
      if (!docListeners.has(type)) {
        docListeners.set(type, []);
      }
      docListeners.get(type).push(handler);
    },
    removeEventListener(type, handler) {
      const list = docListeners.get(type);
      if (!list) return;
      docListeners.set(
        type,
        list.filter((fn) => fn !== handler)
      );
    },
    dispatchKey(key, extra = {}) {
      const list = docListeners.get("keydown") || [];
      const event = {
        key,
        target: extra.target || null,
        metaKey: Boolean(extra.metaKey),
        ctrlKey: Boolean(extra.ctrlKey),
        altKey: Boolean(extra.altKey),
        defaultPrevented: false,
        preventDefault() {
          this.defaultPrevented = true;
        },
      };
      for (const handler of list) {
        handler(event);
      }
      return event;
    },
  };
}

test("URL validators accept safe URLs and reject javascript, control chars, or credentials", () => {
  assert.equal(isSafeHttpsUrl("https://media.divine.video/clip.mp4"), true);
  assert.equal(isSafeHttpsUrl("http://media.divine.video/clip.mp4"), false);
  assert.equal(isSafeHttpsUrl("javascript:alert(1)"), false);
  assert.equal(isSafeHttpsUrl("https://user:pass@media.divine.video/clip.mp4"), false);
  assert.equal(isSafeHttpsUrl(" https://media.divine.video/clip.mp4"), false);
  assert.equal(isSafeHttpsUrl("https://media.divine.video/clip.mp4\n"), false);

  assert.equal(isSafeHttpUrl("https://divine.video/video/abc"), true);
  assert.equal(isSafeHttpUrl("http://localhost:8787/video/abc"), true);
  assert.equal(isSafeHttpUrl("javascript:alert(1)"), false);
  assert.equal(isSafeHttpUrl("data:text/html,<script>alert(1)</script>"), false);
});

test("advanceIndex wraps forward and backward safely", () => {
  assert.equal(advanceIndex(0, 1, 3), 1);
  assert.equal(advanceIndex(2, 1, 3), 0);
  assert.equal(advanceIndex(0, -1, 3), 2);
  assert.equal(advanceIndex(1, -1, 3), 0);
  assert.equal(advanceIndex(0, 1, 1), 0);
  assert.equal(advanceIndex(0, 1, 0), 0);
  assert.equal(advanceIndex(0, 1, -2), 0);
});

test("shareReel uses navigator.share when present and handles AbortError silently", async () => {
  const calls = [];
  const nav = {
    async share(payload) {
      calls.push(payload);
    },
    clipboard: {
      async writeText() {
        throw new Error("should not call clipboard when share succeeds");
      },
    },
  };

  const result = await shareReel(
    {
      title: "Nate — Diviner of the Day",
      text: "Watch Nate's highlight reel",
      url: "https://badges.divine.video/reel/diviner_of_the_day/2026-12-26",
    },
    nav
  );
  assert.equal(result, "shared");
  assert.deepEqual(calls, [
    {
      title: "Nate — Diviner of the Day",
      text: "Watch Nate's highlight reel",
      url: "https://badges.divine.video/reel/diviner_of_the_day/2026-12-26",
    },
  ]);

  const abortNav = {
    async share() {
      const err = new Error("Share canceled");
      err.name = "AbortError";
      throw err;
    },
    clipboard: {
      async writeText() {
        throw new Error("should not copy after user AbortError");
      },
    },
  };

  const canceled = await shareReel(
    {
      title: "Nate",
      url: "https://badges.divine.video/reel/diviner_of_the_day/2026-12-26",
    },
    abortNav
  );
  assert.equal(canceled, "canceled");
});

test("shareReel falls back to navigator.clipboard.writeText and returns unsupported if neither exists", async () => {
  const copied = [];
  const clipboardNav = {
    clipboard: {
      async writeText(text) {
        copied.push(text);
      },
    },
  };

  const result = await shareReel(
    {
      title: "Nate",
      url: "https://badges.divine.video/reel/2026/1",
    },
    clipboardNav
  );
  assert.equal(result, "copied");
  assert.deepEqual(copied, ["https://badges.divine.video/reel/2026/1"]);

  const unsupported = await shareReel(
    {
      title: "Nate",
      url: "https://badges.divine.video/reel/2026/1",
    },
    {}
  );
  assert.equal(unsupported, "unsupported");

  const unsafeUrl = await shareReel(
    {
      title: "Bad",
      url: "javascript:alert(1)",
    },
    clipboardNav
  );
  assert.equal(unsafeUrl, "unsupported");
  assert.equal(copied.length, 1);
});

test("initReelPlayer loads clip 0, skips unsafe media URLs, loops when 1 clip, and switches on click/ended/keys", async () => {
  const video = createFakeElement("video");
  const titleEl = createFakeElement("p");
  const watchEl = createFakeElement("a", {
    href: "https://divine.video/@nate",
  });

  const btn0 = createFakeElement(
    "button",
    {
      "data-clip-index": "0",
      "data-media-url": "https://media.divine.video/clip1.mp4",
      "data-thumb-url": "https://media.divine.video/thumb1.jpg",
      "data-video-title": "First Loop",
      "data-watch-url": "https://divine.video/video/1111",
      "aria-pressed": "true",
    },
    { className: "reel-clip-btn reel-clip-btn--active", textContent: "1" }
  );

  const btnUnsafe = createFakeElement(
    "button",
    {
      "data-clip-index": "1",
      "data-media-url": "javascript:alert(1)",
      "data-thumb-url": "https://media.divine.video/bad.jpg",
      "data-video-title": "XSS Loop",
      "data-watch-url": "https://divine.video/video/bad",
      "aria-pressed": "false",
    },
    { className: "reel-clip-btn", textContent: "2" }
  );

  const btn2 = createFakeElement(
    "button",
    {
      "data-clip-index": "2",
      "data-media-url": "https://media.divine.video/clip2.mp4",
      "data-thumb-url": "javascript:alert(2)",
      "data-video-title": "Second Loop",
      "data-watch-url": "javascript:alert(3)",
      "aria-pressed": "false",
    },
    { className: "reel-clip-btn", textContent: "3" }
  );

  const btn3 = createFakeElement(
    "button",
    {
      "data-clip-index": "3",
      "data-media-url": "https://media.divine.video/clip3.mp4",
      "data-thumb-url": "https://media.divine.video/thumb3.jpg",
      "data-video-title": "Third Loop",
      "data-watch-url": "https://divine.video/video/3333",
      "aria-pressed": "false",
    },
    { className: "reel-clip-btn", textContent: "4" }
  );

  const doc = createFakeReelDocument({
    video,
    titleEl,
    watchEl,
    clipButtons: [btn0, btnUnsafe, btn2, btn3],
  });

  const controller = initReelPlayer(doc, {});
  assert.equal(controller.clipCount, 3);
  assert.equal(controller.getCurrentIndex(), 0);
  assert.equal(video.getAttribute("src"), "https://media.divine.video/clip1.mp4");
  assert.equal(
    video.getAttribute("poster"),
    "https://media.divine.video/thumb1.jpg"
  );
  assert.equal(video.loop, false);
  assert.equal(titleEl.textContent, "First Loop");
  assert.equal(watchEl.getAttribute("href"), "https://divine.video/video/1111");
  assert.equal(btn0.getAttribute("aria-pressed"), "true");
  assert.equal(btn0.classList.contains("reel-clip-btn--active"), true);

  // Clicking unsafe button must be ignored
  btnUnsafe.dispatch("click");
  assert.equal(video.getAttribute("src"), "https://media.divine.video/clip1.mp4");

  // Auto-advance on ended -> clip 2 (index 1 in validClips), which has unsafe thumb & watch URL
  video.dispatch("ended");
  assert.equal(controller.getCurrentIndex(), 1);
  assert.equal(video.getAttribute("src"), "https://media.divine.video/clip2.mp4");
  assert.equal(video.getAttribute("poster"), null);
  assert.equal(titleEl.textContent, "Second Loop");
  assert.equal(watchEl.getAttribute("href"), null);
  assert.equal(btn0.getAttribute("aria-pressed"), "false");
  assert.equal(btn0.classList.contains("reel-clip-btn--active"), false);
  assert.equal(btn2.getAttribute("aria-pressed"), "true");
  assert.equal(btn2.classList.contains("reel-clip-btn--active"), true);

  // Ended again -> clip 3 (index 2)
  video.dispatch("ended");
  assert.equal(controller.getCurrentIndex(), 2);
  assert.equal(video.getAttribute("src"), "https://media.divine.video/clip3.mp4");
  assert.equal(watchEl.getAttribute("href"), "https://divine.video/video/3333");

  // Ended at last clip wraps back to clip 0
  video.dispatch("ended");
  assert.equal(controller.getCurrentIndex(), 0);
  assert.equal(video.getAttribute("src"), "https://media.divine.video/clip1.mp4");

  // Clicking clip 3 button jumps directly to clip 3
  btn3.dispatch("click");
  assert.equal(controller.getCurrentIndex(), 2);
  assert.equal(video.getAttribute("src"), "https://media.divine.video/clip3.mp4");

  // Keyboard ArrowLeft moves backward to clip 2, ArrowRight wraps back
  doc.dispatchKey("ArrowLeft");
  assert.equal(controller.getCurrentIndex(), 1);
  doc.dispatchKey("ArrowRight");
  assert.equal(controller.getCurrentIndex(), 2);

  // Keyboard navigation is ignored when an input or textarea is focused
  const input = createFakeElement("input");
  doc.activeElement = input;
  doc.dispatchKey("ArrowLeft", { target: input });
  assert.equal(controller.getCurrentIndex(), 2);

  const textarea = createFakeElement("textarea");
  doc.activeElement = textarea;
  doc.dispatchKey("ArrowRight", { target: textarea });
  assert.equal(controller.getCurrentIndex(), 2);
});

test("initReelPlayer sets video.loop = true for single valid clip and wires autoplay toggle", () => {
  const singleVideo = createFakeElement("video");
  const singleBtn = createFakeElement(
    "button",
    {
      "data-clip-index": "0",
      "data-media-url": "https://media.divine.video/solo.mp4",
      "data-video-title": "Solo Loop",
      "data-watch-url": "https://divine.video/video/solo",
    },
    { className: "reel-clip-btn" }
  );

  const singleDoc = createFakeReelDocument({
    video: singleVideo,
    clipButtons: [singleBtn],
  });
  initReelPlayer(singleDoc, {});
  assert.equal(singleVideo.loop, true);
  singleVideo.dispatch("ended");
  assert.equal(
    singleVideo.getAttribute("src"),
    "https://media.divine.video/solo.mp4"
  );

  // Multi-clip autoplay toggle switches video.loop and prevents auto-advance on ended
  const multiVideo = createFakeElement("video");
  const autoplayBtn = createFakeElement(
    "button",
    { "aria-pressed": "true" },
    { className: "reel-autoplay-btn", textContent: "Auto-advance: On" }
  );
  const clipA = createFakeElement("button", {
    "data-media-url": "https://media.divine.video/a.mp4",
    "data-video-title": "A",
    "data-watch-url": "https://divine.video/video/a",
  });
  const clipB = createFakeElement("button", {
    "data-media-url": "https://media.divine.video/b.mp4",
    "data-video-title": "B",
    "data-watch-url": "https://divine.video/video/b",
  });
  const multiDoc = createFakeReelDocument({
    video: multiVideo,
    clipButtons: [clipA, clipB],
    autoplayBtn,
  });

  const ctrl = initReelPlayer(multiDoc, {});
  assert.equal(multiVideo.loop, false);
  autoplayBtn.dispatch("click");
  assert.equal(autoplayBtn.getAttribute("aria-pressed"), "false");
  assert.equal(autoplayBtn.textContent, "Auto-advance: Off");
  assert.equal(multiVideo.loop, true);
  multiVideo.dispatch("ended");
  assert.equal(ctrl.getCurrentIndex(), 0);
});

test("initReelPlayer wires .reel-share-btn cleanly even when <video> is absent and shows Link copied! feedback", async () => {
  const shareBtn = createFakeElement(
    "button",
    {
      "data-share-url": "https://badges.divine.video/reel/diviner_of_the_month/2026-06",
      "data-share-title": "imrdaviis — Diviner of the Month (2026-06) on Divine",
    },
    { className: "reel-share-btn", textContent: "Share reel" }
  );

  const copied = [];
  const doc = createFakeReelDocument({
    video: null,
    shareButtons: [shareBtn],
  });
  const nav = {
    clipboard: {
      async writeText(value) {
        copied.push(value);
      },
    },
  };

  let scheduledCallback = null;
  let scheduledDelay = null;
  initReelPlayer(doc, nav, {
    copyResetMs: 1500,
    setTimer(fn, ms) {
      scheduledCallback = fn;
      scheduledDelay = ms;
      return { unref() {} };
    },
  });

  await shareBtn.dispatch("click");
  // Wait a microtask for async click handler
  await Promise.resolve();
  await Promise.resolve();

  assert.deepEqual(copied, [
    "https://badges.divine.video/reel/diviner_of_the_month/2026-06",
  ]);
  assert.equal(shareBtn.textContent, "Link copied!");
  assert.equal(scheduledDelay, 1500);
  assert.equal(typeof scheduledCallback, "function");

  scheduledCallback();
  assert.equal(shareBtn.textContent, "Share reel");
});
