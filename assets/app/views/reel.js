function hasSafeHttpScheme(value, allowHttp) {
  if (typeof value !== "string" || !value || value !== value.trim()) {
    return false;
  }
  if (/[\u0000-\u001F\u007F]/.test(value)) {
    return false;
  }
  try {
    const parsed = new URL(value);
    const schemeAllowed =
      parsed.protocol === "https:" ||
      (allowHttp && parsed.protocol === "http:");
    return (
      schemeAllowed &&
      Boolean(parsed.hostname) &&
      !parsed.username &&
      !parsed.password
    );
  } catch {
    return false;
  }
}

export function isSafeHttpsUrl(value) {
  return hasSafeHttpScheme(value, false);
}

export function isSafeHttpUrl(value) {
  return hasSafeHttpScheme(value, true);
}

export function advanceIndex(current, delta, total) {
  const count = Number(total);
  if (!Number.isFinite(count) || count <= 0) {
    return 0;
  }
  const cur = Number.isFinite(Number(current)) ? Math.trunc(Number(current)) : 0;
  const step = Number.isFinite(Number(delta)) ? Math.trunc(Number(delta)) : 0;
  return (((cur + step) % count) + count) % count;
}

export async function shareReel(options = {}, nav = globalThis.navigator) {
  const { title = "", text = "", url = "" } = options || {};
  if (!isSafeHttpUrl(url)) {
    return "unsupported";
  }

  const payload = {
    title: typeof title === "string" ? title : "",
    text: typeof text === "string" ? text : "",
    url,
  };

  if (nav && typeof nav.share === "function") {
    try {
      await nav.share(payload);
      return "shared";
    } catch (error) {
      if (error && error.name === "AbortError") {
        return "canceled";
      }
    }
  }

  if (nav && nav.clipboard && typeof nav.clipboard.writeText === "function") {
    try {
      await nav.clipboard.writeText(url);
      return "copied";
    } catch {
      return "unsupported";
    }
  }

  return "unsupported";
}

function readAttr(el, attrName, datasetKey) {
  if (!el) return "";
  if (typeof el.getAttribute === "function") {
    const attrVal = el.getAttribute(attrName);
    if (typeof attrVal === "string") {
      return attrVal;
    }
  }
  if (el.dataset && typeof el.dataset[datasetKey] === "string") {
    return el.dataset[datasetKey];
  }
  return "";
}

function queryAll(doc, selector) {
  if (typeof doc.querySelectorAll === "function") {
    return Array.from(doc.querySelectorAll(selector));
  }
  if (typeof doc.querySelector === "function") {
    const single = doc.querySelector(selector);
    return single ? [single] : [];
  }
  return [];
}

function isEditableTarget(target, activeElement) {
  for (const el of [target, activeElement]) {
    if (!el) continue;
    const tag = String(el.tagName || el.tag || "").toUpperCase();
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
      return true;
    }
    if (el.isContentEditable) {
      return true;
    }
  }
  return false;
}

function wireShareButtons(doc, nav, options = {}) {
  const copyResetMs =
    typeof options.copyResetMs === "number" && options.copyResetMs > 0
      ? options.copyResetMs
      : 2000;
  const setTimer =
    typeof options.setTimer === "function"
      ? options.setTimer
      : globalThis.setTimeout;
  const clearTimer =
    typeof options.clearTimer === "function"
      ? options.clearTimer
      : globalThis.clearTimeout;

  const shareButtons = queryAll(doc, ".reel-share-btn");
  for (const btn of shareButtons) {
    if (!btn || typeof btn.addEventListener !== "function") {
      continue;
    }
    const originalLabel = btn.textContent || "Share reel";
    let resetTimer = null;

    btn.addEventListener("click", async () => {
      const shareUrl =
        readAttr(btn, "data-share-url", "shareUrl") ||
        (doc.location && doc.location.href) ||
        "";
      const shareTitle =
        readAttr(btn, "data-share-title", "shareTitle") ||
        doc.title ||
        "Diviner Highlight Reel";
      const shareText = readAttr(btn, "data-share-text", "shareText") || "";

      const outcome = await shareReel(
        { title: shareTitle, text: shareText, url: shareUrl },
        nav
      );

      if (outcome === "copied") {
        if (resetTimer !== null && typeof clearTimer === "function") {
          clearTimer(resetTimer);
        }
        btn.textContent = "Link copied!";
        if (typeof setTimer === "function") {
          resetTimer = setTimer(() => {
            btn.textContent = originalLabel;
            resetTimer = null;
          }, copyResetMs);
          if (resetTimer && typeof resetTimer.unref === "function") {
            resetTimer.unref();
          }
        }
      }
    });
  }
}

export function initReelPlayer(
  doc = typeof document !== "undefined" ? document : null,
  nav = typeof navigator !== "undefined" ? navigator : undefined,
  options = {}
) {
  if (!doc) {
    return null;
  }

  wireShareButtons(doc, nav, options);

  const video =
    typeof doc.querySelector === "function"
      ? doc.querySelector(".reel-stage-player")
      : null;
  if (!video) {
    return {
      clipCount: 0,
      getCurrentIndex: () => 0,
      selectClip: () => {},
    };
  }

  const titleEl =
    typeof doc.querySelector === "function"
      ? doc.querySelector(".reel-stage-title")
      : null;
  const watchEl =
    typeof doc.querySelector === "function"
      ? doc.querySelector(".reel-stage-watch")
      : null;
  const autoplayBtn =
    typeof doc.querySelector === "function"
      ? doc.querySelector(".reel-autoplay-btn")
      : null;

  const validClips = [];
  for (const button of queryAll(doc, ".reel-clip-btn")) {
    const mediaUrl = readAttr(button, "data-media-url", "mediaUrl");
    if (!isSafeHttpsUrl(mediaUrl)) {
      continue;
    }
    const rawThumb = readAttr(button, "data-thumb-url", "thumbUrl");
    const rawTitle = readAttr(button, "data-video-title", "videoTitle");
    const rawWatch = readAttr(button, "data-watch-url", "watchUrl");
    validClips.push({
      button,
      mediaUrl,
      thumbUrl: isSafeHttpsUrl(rawThumb) ? rawThumb : "",
      title: rawTitle,
      watchUrl: isSafeHttpUrl(rawWatch) ? rawWatch : "",
    });
  }

  let currentIndex = 0;
  let autoAdvance = true;

  const syncLoopAttr = () => {
    const shouldLoop = validClips.length === 1 || !autoAdvance;
    video.loop = shouldLoop;
    if (shouldLoop) {
      video.setAttribute?.("loop", "");
    } else {
      video.removeAttribute?.("loop");
    }
  };

  const selectClip = (index, shouldPlay = false) => {
    if (validClips.length === 0) {
      return;
    }
    currentIndex = advanceIndex(index, 0, validClips.length);
    const clip = validClips[currentIndex];

    video.setAttribute?.("src", clip.mediaUrl);
    video.src = clip.mediaUrl;
    if (clip.thumbUrl) {
      video.setAttribute?.("poster", clip.thumbUrl);
    } else {
      video.removeAttribute?.("poster");
    }
    syncLoopAttr();

    for (let i = 0; i < validClips.length; i += 1) {
      const entry = validClips[i];
      const active = i === currentIndex;
      entry.button.setAttribute?.("aria-pressed", active ? "true" : "false");
      if (entry.button.classList) {
        if (active) {
          entry.button.classList.add("reel-clip-btn--active");
        } else {
          entry.button.classList.remove("reel-clip-btn--active");
        }
      }
    }

    if (titleEl) {
      titleEl.textContent = clip.title || "";
    }

    if (watchEl) {
      if (clip.watchUrl) {
        watchEl.setAttribute?.("href", clip.watchUrl);
      } else {
        watchEl.removeAttribute?.("href");
      }
    }

    if (shouldPlay && typeof video.play === "function") {
      const playPromise = video.play();
      if (playPromise && typeof playPromise.catch === "function") {
        playPromise.catch(() => {});
      }
    }
  };

  if (validClips.length > 0) {
    selectClip(0, false);
  } else {
    const currentSrc = readAttr(video, "src", "src") || video.src || "";
    if (currentSrc && !isSafeHttpsUrl(currentSrc)) {
      video.removeAttribute?.("src");
      video.src = "";
    }
  }

  for (let i = 0; i < validClips.length; i += 1) {
    validClips[i].button.addEventListener?.("click", () => {
      selectClip(i, true);
    });
  }

  video.addEventListener?.("ended", () => {
    if (validClips.length > 1 && autoAdvance) {
      selectClip(advanceIndex(currentIndex, 1, validClips.length), true);
    }
  });

  if (autoplayBtn && typeof autoplayBtn.addEventListener === "function") {
    autoplayBtn.addEventListener("click", () => {
      autoAdvance = !autoAdvance;
      autoplayBtn.setAttribute?.("aria-pressed", autoAdvance ? "true" : "false");
      autoplayBtn.textContent = autoAdvance
        ? "Auto-advance: On"
        : "Auto-advance: Off";
      syncLoopAttr();
    });
  }

  if (typeof doc.addEventListener === "function") {
    doc.addEventListener("keydown", (event) => {
      if (
        !event ||
        event.defaultPrevented ||
        event.metaKey ||
        event.ctrlKey ||
        event.altKey ||
        validClips.length <= 1 ||
        isEditableTarget(event.target, doc.activeElement)
      ) {
        return;
      }
      if (event.key === "ArrowLeft") {
        event.preventDefault?.();
        selectClip(advanceIndex(currentIndex, -1, validClips.length), true);
      } else if (event.key === "ArrowRight") {
        event.preventDefault?.();
        selectClip(advanceIndex(currentIndex, 1, validClips.length), true);
      }
    });
  }

  return {
    clipCount: validClips.length,
    getCurrentIndex: () => currentIndex,
    selectClip: (idx) => selectClip(idx, false),
  };
}

if (typeof document !== "undefined") {
  initReelPlayer(
    document,
    typeof navigator !== "undefined" ? navigator : undefined
  );
}
