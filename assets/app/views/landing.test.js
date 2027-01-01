import test from "node:test";
import assert from "node:assert/strict";

import {
  buildWinnerElement,
  extractVideoItem,
  formatPeriodLabel,
  initials,
  isSafeHttpUrl,
  isSafeHttpsUrl,
  isSafeReelUrl,
  loadMoreForButton,
  openVideoModal,
  wireCountdown,
} from "./landing.js";

function createFakeElement(tag) {
  const attrs = new Map();
  const children = [];
  const listeners = new Map();
  return {
    tag,
    className: "",
    textContent: "",
    dataset: {},
    style: {},
    disabled: false,
    removed: false,
    paused: false,
    loaded: false,
    played: false,
    focused: false,
    children,
    classList: {
      classes: new Set(),
      add(c) {
        this.classes.add(c);
      },
      remove(c) {
        this.classes.delete(c);
      },
      contains(c) {
        return this.classes.has(c);
      },
    },
    setAttribute(name, value) {
      attrs.set(name, String(value));
    },
    getAttribute(name) {
      return attrs.get(name) ?? null;
    },
    removeAttribute(name) {
      attrs.delete(name);
    },
    appendChild(child) {
      children.push(child);
      return child;
    },
    addEventListener(type, handler) {
      listeners.set(type, handler);
    },
    dispatch(type, event = {}) {
      const handler = listeners.get(type);
      if (handler) handler(event);
    },
    pause() {
      this.paused = true;
    },
    play() {
      this.played = true;
      return Promise.resolve();
    },
    load() {
      this.loaded = true;
    },
    focus() {
      this.focused = true;
    },
    remove() {
      this.removed = true;
    },
  };
}

function createFakeDocument(listBySlug = {}) {
  const docListeners = new Map();
  const body = createFakeElement("body");
  return {
    body,
    createElement(tag) {
      return createFakeElement(tag);
    },
    querySelector(selector) {
      const match = /^ol\.winners\[data-award-slug="([^"]+)"\]$/.exec(selector);
      return match ? listBySlug[match[1]] ?? null : null;
    },
    addEventListener(type, handler) {
      docListeners.set(type, handler);
    },
    removeEventListener(type) {
      docListeners.delete(type);
    },
    dispatchKey(key) {
      const handler = docListeners.get("keydown");
      if (handler) {
        handler({ key, preventDefault() {} });
      }
    },
  };
}

test("URL validators accept safe URLs and reject javascript or credentialed URLs", () => {
  assert.equal(isSafeHttpsUrl("https://media.divine.video/a.png"), true);
  assert.equal(isSafeHttpsUrl("http://media.divine.video/a.png"), false);
  assert.equal(isSafeHttpsUrl("javascript:alert(1)"), false);
  assert.equal(isSafeHttpsUrl("https://user:pass@media.divine.video/a.png"), false);
  assert.equal(isSafeHttpsUrl(" https://media.divine.video/a.png"), false);

  assert.equal(isSafeHttpUrl("https://divine.video/video/abc"), true);
  assert.equal(isSafeHttpUrl("http://localhost:8787/video/abc"), true);
  assert.equal(isSafeHttpUrl("javascript:alert(1)"), false);
  assert.equal(isSafeHttpUrl("data:text/html,<script>alert(1)</script>"), false);

  assert.equal(isSafeReelUrl("/reel/diviner_of_the_day/2026-04-12"), true);
  assert.equal(isSafeReelUrl("/reel/diviner_of_the_week/2026-W51"), true);
  assert.equal(isSafeReelUrl("/reel/2026/1"), true);
  assert.equal(isSafeReelUrl("https://badges.divine.video/reel/2026/1"), true);
  assert.equal(isSafeReelUrl("//evil.example/reel/2026/1"), false);
  assert.equal(isSafeReelUrl("/\\evil.example/reel/2026/1"), false);
  assert.equal(isSafeReelUrl("/reel/../admin"), false);
  assert.equal(isSafeReelUrl("/other/path"), false);
  assert.equal(isSafeReelUrl("javascript:alert(1)"), false);
  assert.equal(isSafeReelUrl("/reel/2026/1\nfoo"), false);
});

test("formatPeriodLabel appends win count only for repeat winners", () => {
  assert.equal(formatPeriodLabel("2026-12-26", 1), "2026-12-26");
  assert.equal(formatPeriodLabel("2026-W51", 4), "2026-W51 · 4 wins");
});

test("initials returns first non-whitespace character uppercased", () => {
  assert.equal(initials("  rabble"), "R");
  assert.equal(initials(""), "?");
});

test("buildWinnerElement builds safe DOM nodes and filters unsafe URLs", () => {
  const doc = createFakeDocument();
  const li = buildWinnerElement(doc, {
    period_key: "2026-12-20",
    winner_name: "<script>Nate</script>",
    winner_picture: "javascript:alert(1)",
    profile_url: "https://improvisingnate.divine.video",
    win_count: 3,
    top_videos: [
      {
        title: "Safe Clip",
        thumbnail: "https://media.divine.video/t1.jpg",
        video_url: "https://divine.video/video/aaa",
        media_url: "https://media.divine.video/v1.mp4",
      },
      {
        title: "Bad Clip",
        thumbnail: "javascript:alert(2)",
        video_url: "https://divine.video/video/bbb",
        media_url: "javascript:alert(3)",
      },
    ],
  });

  assert.equal(li.className, "winner winner--with-thumbs");
  const winnerId = li.children[0];
  const badge = winnerId.children[0];
  assert.equal(badge.children[0].className, "placeholder");

  const body = winnerId.children[1];
  assert.equal(body.children[0].textContent, "2026-12-20 · 3 wins");
  assert.equal(body.children[1].textContent, "<script>Nate</script>");
  assert.equal(
    body.children[1].getAttribute("href"),
    "https://improvisingnate.divine.video"
  );

  const thumbs = li.children[1];
  assert.equal(thumbs.className, "winner-thumbs");
  assert.equal(thumbs.children.length, 1);
  assert.equal(
    thumbs.children[0].getAttribute("href"),
    "https://divine.video/video/aaa"
  );
  assert.equal(
    thumbs.children[0].getAttribute("data-media-url"),
    "https://media.divine.video/v1.mp4"
  );
  const titleWrap = thumbs.children[0].children[2];
  assert.equal(titleWrap.className, "thumb-title");
  assert.equal(titleWrap.children[0].className, "thumb-title-text");
  assert.equal(titleWrap.children[0].textContent, "Safe Clip");

  const extracted = extractVideoItem(thumbs.children[0]);
  assert.equal(extracted.mediaUrl, "https://media.divine.video/v1.mp4");
  assert.equal(extracted.creatorName, "<script>Nate</script>");
  assert.equal(extracted.periodKey, "2026-12-20");
  assert.equal(extracted.reelUrl, "");
});

test("buildWinnerElement adds Share reel link and data-reel-url when awardSlug is provided", () => {
  const doc = createFakeDocument();
  const li = buildWinnerElement(
    doc,
    {
      period_key: "2026-W51",
      winner_name: "imrdaviis",
      winner_picture: null,
      profile_url: "https://imrdaviis.divine.video",
      win_count: 1,
      top_videos: [
        {
          title: "Hammer loop",
          thumbnail: "https://media.divine.video/t1.jpg",
          video_url: "https://divine.video/video/aaa",
          media_url: "https://media.divine.video/v1.mp4",
        },
      ],
    },
    "diviner_of_the_week"
  );

  const body = li.children[0].children[1];
  const reelLink = body.children.find((el) => el.className === "reel-pill-link");
  assert.ok(reelLink, "expected .reel-pill-link in winner body");
  assert.equal(reelLink.getAttribute("href"), "/reel/diviner_of_the_week/2026-W51");
  assert.equal(reelLink.textContent, "Share reel →");

  const card = li.children[1].children[0];
  assert.equal(
    card.getAttribute("data-reel-url"),
    "/reel/diviner_of_the_week/2026-W51"
  );
  const extracted = extractVideoItem(card);
  assert.equal(extracted.reelUrl, "/reel/diviner_of_the_week/2026-W51");

  card.setAttribute("data-reel-url", "//evil.example/reel/2026/1");
  assert.equal(extractVideoItem(card).reelUrl, "");
});

test("openVideoModal plays loops inline, navigates playlist, and cleans up on close", () => {
  const doc = createFakeDocument();
  const trigger = createFakeElement("a");
  const playlist = [
    {
      mediaUrl: "https://media.divine.video/v1.mp4",
      thumbUrl: "https://media.divine.video/t1.jpg",
      watchUrl: "https://divine.video/video/111",
      reelUrl: "/reel/diviner_of_the_day/2026-12-26",
      title: "First Loop",
      creatorName: "imrdaviis",
      creatorUrl: "https://imrdaviis.divine.video",
      periodKey: "2026-12-26",
    },
    {
      mediaUrl: "https://media.divine.video/v2.mp4",
      thumbUrl: "https://media.divine.video/t2.jpg",
      watchUrl: "https://divine.video/video/222",
      reelUrl: "javascript:alert(1)",
      title: "Second Loop",
      creatorName: "improvising nate",
      creatorUrl: "https://improvisingnate.divine.video",
      periodKey: "2026-12-25",
    },
  ];

  const modal = openVideoModal(doc, playlist, 0, trigger);
  assert.equal(doc.body.classList.contains("modal-open"), true);
  assert.equal(doc.body.children.length, 1);

  const dialog = modal.overlay.children[0];
  const stage = dialog.children[1];
  const foot = dialog.children[2];
  const actions = foot.children[1];
  const reelLink = actions.children.find((el) => el.className === "video-modal-reel");
  assert.ok(reelLink, "expected .video-modal-reel link in modal footer");
  assert.equal(reelLink.getAttribute("href"), "/reel/diviner_of_the_day/2026-12-26");
  assert.equal(reelLink.style.display, "");

  const video = stage.children[0];
  assert.equal(video.tag, "video");
  assert.equal(video.loop, true);
  assert.equal(video.src, "https://media.divine.video/v1.mp4");
  assert.equal(video.played, true);

  doc.dispatchKey("ArrowRight");
  assert.equal(modal.getCurrentIndex(), 1);
  assert.equal(video.src, "https://media.divine.video/v2.mp4");
  assert.equal(reelLink.getAttribute("href"), null);
  assert.equal(reelLink.style.display, "none");

  doc.dispatchKey("Escape");
  assert.equal(video.paused, true);
  assert.equal(video.loaded, true);
  assert.equal(modal.overlay.removed, true);
  assert.equal(doc.body.classList.contains("modal-open"), false);
  assert.equal(trigger.focused, true);
});

test("loadMoreForButton appends entries, updates offset, and removes container at end", async () => {
  const list = createFakeElement("ol");
  const doc = createFakeDocument({ diviner_of_the_day: list });
  const container = createFakeElement("div");
  const button = createFakeElement("button");
  button.dataset = {
    awardSlug: "diviner_of_the_day",
    nextOffset: "5",
    total: "12",
  };
  button.closest = (selector) => (selector === ".explore-more" ? container : null);

  let requestedUrl = "";
  const fetchPage1 = async (url) => {
    requestedUrl = url;
    return {
      ok: true,
      async json() {
        return {
          award_slug: "diviner_of_the_day",
          entries: [
            {
              period_key: "2026-12-10",
              winner_name: "creator6",
              winner_picture: null,
              profile_url: "https://creator6.divine.video",
              win_count: 1,
              top_videos: [],
            },
          ],
          next_offset: 6,
          total_unique: 12,
        };
      },
    };
  };

  await loadMoreForButton(button, doc, fetchPage1, 6);
  assert.equal(
    requestedUrl,
    "/api/awards/diviner_of_the_day/winners?offset=5&limit=6"
  );
  assert.equal(list.children.length, 1);
  const appendedBody = list.children[0].children[0].children[1];
  const appendedReel = appendedBody.children.find(
    (el) => el.className === "reel-pill-link"
  );
  assert.ok(appendedReel, "loadMoreForButton should include Share reel link");
  assert.equal(
    appendedReel.getAttribute("href"),
    "/reel/diviner_of_the_day/2026-12-10"
  );
  assert.equal(button.disabled, false);
  assert.equal(button.dataset.nextOffset, "6");
  assert.equal(button.textContent, "Explore more winners (6 of 12 shown) →");
  assert.equal(container.removed, false);

  const fetchFinalPage = async () => ({
    ok: true,
    async json() {
      return {
        award_slug: "diviner_of_the_day",
        entries: [
          {
            period_key: "2026-12-01",
            winner_name: "creator12",
            winner_picture: null,
            profile_url: "https://creator12.divine.video",
            win_count: 2,
            top_videos: [],
          },
        ],
        next_offset: null,
        total_unique: 12,
      };
    },
  });

  await loadMoreForButton(button, doc, fetchFinalPage, 6);
  assert.equal(list.children.length, 2);
  assert.equal(container.removed, true);
});

test("opening a creator loop pauses the countdown", () => {
  const doc = createFakeDocument();
  const countdown = createFakeElement("video");
  doc.querySelector = selector => selector === "#countdown" ? countdown : null;
  openVideoModal(doc, [{ mediaUrl: "https://media.divine.video/v1.mp4", title: "Loop" }]);
  assert.equal(countdown.paused, true);
});

test("countdown waits for a click and restores the play button at the end", () => {
  const video = createFakeElement("video");
  const button = createFakeElement("button");
  button.hidden = true;
  wireCountdown({ querySelector: selector => selector === "#countdown" ? video : button });
  assert.equal(button.hidden, false);
  assert.equal(video.played, false);
  button.dispatch("click");
  assert.equal(video.played, true);
  assert.equal(video.focused, true);
  video.dispatch("play");
  assert.equal(button.hidden, true);
  video.dispatch("ended");
  assert.equal(button.hidden, false);
});
