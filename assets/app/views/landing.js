export function isSafeHttpsUrl(value) {
  if (typeof value !== "string" || !value || value !== value.trim()) {
    return false;
  }
  if (/[\u0000-\u001F\u007F]/.test(value)) {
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

export function isSafeHttpUrl(value) {
  if (typeof value !== "string" || !value || value !== value.trim()) {
    return false;
  }
  if (/[\u0000-\u001F\u007F]/.test(value)) {
    return false;
  }
  try {
    const parsed = new URL(value);
    return (
      (parsed.protocol === "https:" || parsed.protocol === "http:") &&
      Boolean(parsed.hostname) &&
      !parsed.username &&
      !parsed.password
    );
  } catch {
    return false;
  }
}

export function isSafeReelUrl(value) {
  if (typeof value !== "string" || !value || value !== value.trim()) {
    return false;
  }
  if (/[\u0000-\u001F\u007F\s]/.test(value)) {
    return false;
  }
  if (value.startsWith("/")) {
    if (
      value.startsWith("//") ||
      value.startsWith("/\\") ||
      value.includes("\\") ||
      value.includes("..")
    ) {
      return false;
    }
    return /^\/reel\/[A-Za-z0-9_-]+\/[A-Za-z0-9_-]+$/.test(value);
  }
  return isSafeHttpUrl(value);
}

function buildAwardReelPath(awardSlug, periodKey) {
  const slug = typeof awardSlug === "string" ? awardSlug.trim() : "";
  const period = typeof periodKey === "string" ? periodKey.trim() : "";
  if (!slug || !period) {
    return "";
  }
  const candidate = `/reel/${slug}/${period}`;
  return isSafeReelUrl(candidate) ? candidate : "";
}

export function initials(name) {
  if (typeof name !== "string") {
    return "?";
  }
  for (const ch of Array.from(name)) {
    if (!/\s/.test(ch)) {
      return ch.toUpperCase();
    }
  }
  return "?";
}

export function formatPeriodLabel(periodKey, winCount) {
  const key = String(periodKey || "");
  return Number(winCount) > 1 ? `${key} · ${Number(winCount)} wins` : key;
}

export function buildWinnerElement(doc, entry, awardSlug = "") {
  const li = doc.createElement("li");
  const reelUrl = buildAwardReelPath(awardSlug, entry.period_key);
  const validVideos = Array.isArray(entry.top_videos)
    ? entry.top_videos
        .slice(0, 3)
        .filter(
          (video) =>
            video &&
            isSafeHttpsUrl(video.thumbnail) &&
            isSafeHttpUrl(video.video_url)
        )
    : [];

  li.className = validVideos.length > 0 ? "winner winner--with-thumbs" : "winner";

  const winnerId = doc.createElement("div");
  winnerId.className = "winner-id";

  const badge = doc.createElement("div");
  badge.className = "badge";
  if (isSafeHttpsUrl(entry.winner_picture)) {
    const img = doc.createElement("img");
    img.setAttribute("src", entry.winner_picture);
    img.setAttribute("alt", "");
    img.setAttribute("loading", "lazy");
    badge.appendChild(img);
  } else {
    const placeholder = doc.createElement("span");
    placeholder.className = "placeholder";
    placeholder.textContent = initials(entry.winner_name);
    badge.appendChild(placeholder);
  }
  winnerId.appendChild(badge);

  const body = doc.createElement("div");
  body.className = "body";

  const period = doc.createElement("span");
  period.className = "period";
  period.textContent = formatPeriodLabel(entry.period_key, entry.win_count);
  body.appendChild(period);

  const nameLink = doc.createElement("a");
  nameLink.className = "name";
  if (isSafeHttpUrl(entry.profile_url)) {
    nameLink.setAttribute("href", entry.profile_url);
  }
  nameLink.textContent = String(entry.winner_name || "");
  body.appendChild(nameLink);

  if (reelUrl) {
    const reelLink = doc.createElement("a");
    reelLink.className = "reel-pill-link";
    reelLink.setAttribute("href", reelUrl);
    reelLink.textContent = "Share reel →";
    body.appendChild(reelLink);
  }

  winnerId.appendChild(body);
  li.appendChild(winnerId);

  if (validVideos.length > 0) {
    const thumbs = doc.createElement("div");
    thumbs.className = "winner-thumbs";
    thumbs.setAttribute(
      "aria-label",
      `Top videos from ${String(entry.period_key || "")}`
    );

    for (const video of validVideos) {
      const trimmedTitle =
        typeof video.title === "string" ? video.title.trim() : "";
      const label =
        trimmedTitle ||
        `Watch top video from ${String(entry.period_key || "")}`;

      const card = doc.createElement("a");
      card.className = "thumb-card";
      card.setAttribute("href", video.video_url);
      card.setAttribute("title", label);
      card.setAttribute("aria-label", label);
      if (isSafeHttpsUrl(video.media_url)) {
        card.setAttribute("data-media-url", video.media_url);
        card.setAttribute("data-thumb-url", video.thumbnail);
        card.setAttribute("data-video-title", trimmedTitle);
        card.setAttribute("data-creator-name", String(entry.winner_name || ""));
        if (isSafeHttpUrl(entry.profile_url)) {
          card.setAttribute("data-creator-url", entry.profile_url);
        }
        card.setAttribute("data-period-key", String(entry.period_key || ""));
        if (reelUrl) {
          card.setAttribute("data-reel-url", reelUrl);
        }
      }

      const img = doc.createElement("img");
      img.setAttribute("src", video.thumbnail);
      img.setAttribute("alt", "");
      img.setAttribute("loading", "lazy");
      card.appendChild(img);

      const play = doc.createElement("span");
      play.className = "thumb-play";
      play.setAttribute("aria-hidden", "true");
      play.textContent = "▶";
      card.appendChild(play);

      if (trimmedTitle) {
        const titleWrap = doc.createElement("span");
        titleWrap.className = "thumb-title";
        const titleText = doc.createElement("span");
        titleText.className = "thumb-title-text";
        titleText.textContent = trimmedTitle;
        titleWrap.appendChild(titleText);
        card.appendChild(titleWrap);
      }

      thumbs.appendChild(card);
    }

    li.appendChild(thumbs);
  }

  return li;
}

export function extractVideoItem(card) {
  if (!card || !card.getAttribute) {
    return null;
  }
  const mediaUrl = card.getAttribute("data-media-url") || "";
  if (!isSafeHttpsUrl(mediaUrl)) {
    return null;
  }
  const thumbUrl = card.getAttribute("data-thumb-url") || "";
  const watchUrl = card.getAttribute("href") || "";
  const creatorUrl = card.getAttribute("data-creator-url") || "";
  const reelUrl = card.getAttribute("data-reel-url") || "";
  return {
    mediaUrl,
    thumbUrl: isSafeHttpsUrl(thumbUrl) ? thumbUrl : "",
    watchUrl: isSafeHttpUrl(watchUrl) ? watchUrl : "",
    reelUrl: isSafeReelUrl(reelUrl) ? reelUrl : "",
    title: card.getAttribute("data-video-title") || "",
    creatorName: card.getAttribute("data-creator-name") || "",
    creatorUrl: isSafeHttpUrl(creatorUrl) ? creatorUrl : "",
    periodKey: card.getAttribute("data-period-key") || "",
  };
}

export function collectPlaylistForCard(card, doc) {
  const scope =
    (card.closest &&
      card.closest(".award, .spotlight, .roster-section")) ||
    doc;
  const selector = "a.thumb-card[data-media-url], a.reel-card[data-media-url]";
  const nodes = scope.querySelectorAll ? Array.from(scope.querySelectorAll(selector)) : [card];
  const items = [];
  let startIndex = 0;
  for (const node of nodes) {
    const item = extractVideoItem(node);
    if (!item) {
      continue;
    }
    if (node === card) {
      startIndex = items.length;
    }
    items.push(item);
  }
  if (items.length === 0) {
    const fallback = extractVideoItem(card);
    if (fallback) {
      items.push(fallback);
    }
  }
  return { items, startIndex };
}

export function openVideoModal(doc, playlist, startIndex = 0, triggerEl = null) {
  if (!Array.isArray(playlist) || playlist.length === 0) {
    return null;
  }
  doc.querySelector?.("#countdown")?.pause();
  const existing = doc.querySelector && doc.querySelector(".video-modal");
  if (existing && existing._closeModal) {
    existing._closeModal();
  }

  let currentIndex =
    ((startIndex % playlist.length) + playlist.length) % playlist.length;

  const overlay = doc.createElement("div");
  overlay.className = "video-modal";
  overlay.setAttribute("role", "dialog");
  overlay.setAttribute("aria-modal", "true");
  overlay.setAttribute("aria-label", "Video player");

  const dialog = doc.createElement("div");
  dialog.className = "video-modal-dialog";

  const head = doc.createElement("div");
  head.className = "video-modal-head";

  const meta = doc.createElement("div");
  meta.className = "video-modal-meta";

  const creatorLink = doc.createElement("a");
  creatorLink.className = "video-modal-creator";
  creatorLink.setAttribute("target", "_blank");
  creatorLink.setAttribute("rel", "noopener noreferrer");
  meta.appendChild(creatorLink);

  const periodPill = doc.createElement("span");
  periodPill.className = "video-modal-period";
  meta.appendChild(periodPill);

  const countLabel = doc.createElement("span");
  countLabel.className = "video-modal-count";
  meta.appendChild(countLabel);

  head.appendChild(meta);

  const closeBtn = doc.createElement("button");
  closeBtn.className = "video-modal-close";
  closeBtn.setAttribute("type", "button");
  closeBtn.setAttribute("aria-label", "Close video player");
  closeBtn.textContent = "×";
  head.appendChild(closeBtn);
  dialog.appendChild(head);

  const stage = doc.createElement("div");
  stage.className = "video-modal-stage";

  const video = doc.createElement("video");
  video.className = "video-modal-player";
  video.setAttribute("controls", "");
  video.setAttribute("autoplay", "");
  video.setAttribute("loop", "");
  video.setAttribute("playsinline", "");
  video.controls = true;
  video.autoplay = true;
  video.loop = true;
  video.playsInline = true;
  stage.appendChild(video);

  let prevBtn = null;
  let nextBtn = null;
  if (playlist.length > 1) {
    prevBtn = doc.createElement("button");
    prevBtn.className = "video-modal-nav video-modal-nav--prev";
    prevBtn.setAttribute("type", "button");
    prevBtn.setAttribute("aria-label", "Previous video");
    prevBtn.textContent = "‹";
    stage.appendChild(prevBtn);

    nextBtn = doc.createElement("button");
    nextBtn.className = "video-modal-nav video-modal-nav--next";
    nextBtn.setAttribute("type", "button");
    nextBtn.setAttribute("aria-label", "Next video");
    nextBtn.textContent = "›";
    stage.appendChild(nextBtn);
  }
  dialog.appendChild(stage);

  const foot = doc.createElement("div");
  foot.className = "video-modal-foot";

  const titleEl = doc.createElement("p");
  titleEl.className = "video-modal-title";
  foot.appendChild(titleEl);

  const actions = doc.createElement("div");
  actions.className = "video-modal-actions";

  const reelLink = doc.createElement("a");
  reelLink.className = "video-modal-reel";
  reelLink.textContent = "Share reel →";
  actions.appendChild(reelLink);

  const openLink = doc.createElement("a");
  openLink.className = "video-modal-open";
  openLink.setAttribute("target", "_blank");
  openLink.setAttribute("rel", "noopener noreferrer");
  openLink.textContent = "Open on divine.video ↗";
  actions.appendChild(openLink);

  foot.appendChild(actions);

  dialog.appendChild(foot);
  overlay.appendChild(dialog);

  const renderCurrent = () => {
    const item = playlist[currentIndex];
    creatorLink.textContent = item.creatorName || "Divine creator";
    if (item.creatorUrl) {
      creatorLink.setAttribute("href", item.creatorUrl);
    } else if (creatorLink.removeAttribute) {
      creatorLink.removeAttribute("href");
    }

    periodPill.textContent = item.periodKey || "";
    periodPill.style && (periodPill.style.display = item.periodKey ? "" : "none");

    countLabel.textContent =
      playlist.length > 1 ? `${currentIndex + 1} / ${playlist.length}` : "";

    titleEl.textContent = item.title || "Watch loop";
    const safeReelUrl = isSafeReelUrl(item.reelUrl) ? item.reelUrl : "";
    if (safeReelUrl) {
      reelLink.setAttribute("href", safeReelUrl);
      reelLink.style && (reelLink.style.display = "");
    } else {
      if (reelLink.removeAttribute) {
        reelLink.removeAttribute("href");
      }
      reelLink.style && (reelLink.style.display = "none");
    }
    if (item.watchUrl) {
      openLink.setAttribute("href", item.watchUrl);
      openLink.style && (openLink.style.display = "");
    } else {
      if (openLink.removeAttribute) {
        openLink.removeAttribute("href");
      }
      openLink.style && (openLink.style.display = "none");
    }

    if (item.thumbUrl) {
      video.setAttribute("poster", item.thumbUrl);
    } else if (video.removeAttribute) {
      video.removeAttribute("poster");
    }
    video.setAttribute("src", item.mediaUrl);
    video.src = item.mediaUrl;
    if (typeof video.play === "function") {
      const result = video.play();
      if (result && typeof result.catch === "function") {
        result.catch(() => {});
      }
    }
  };

  const step = (delta) => {
    currentIndex =
      (currentIndex + delta + playlist.length) % playlist.length;
    renderCurrent();
  };

  const onKeyDown = (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      close();
    } else if (event.key === "ArrowLeft" && playlist.length > 1) {
      event.preventDefault();
      step(-1);
    } else if (event.key === "ArrowRight" && playlist.length > 1) {
      event.preventDefault();
      step(1);
    }
  };

  const close = () => {
    if (typeof video.pause === "function") {
      video.pause();
    }
    if (video.removeAttribute) {
      video.removeAttribute("src");
    }
    if (typeof video.load === "function") {
      video.load();
    }
    if (doc.removeEventListener) {
      doc.removeEventListener("keydown", onKeyDown);
    }
    if (doc.body && doc.body.classList) {
      doc.body.classList.remove("modal-open");
    }
    if (overlay.remove) {
      overlay.remove();
    }
    if (triggerEl && typeof triggerEl.focus === "function") {
      triggerEl.focus();
    }
  };

  overlay._closeModal = close;

  if (closeBtn.addEventListener) {
    closeBtn.addEventListener("click", close);
  }
  if (prevBtn && prevBtn.addEventListener) {
    prevBtn.addEventListener("click", () => step(-1));
  }
  if (nextBtn && nextBtn.addEventListener) {
    nextBtn.addEventListener("click", () => step(1));
  }
  if (overlay.addEventListener) {
    overlay.addEventListener("click", (event) => {
      if (event.target === overlay) {
        close();
      }
    });
  }
  if (doc.addEventListener) {
    doc.addEventListener("keydown", onKeyDown);
  }

  if (doc.body && doc.body.appendChild) {
    doc.body.appendChild(overlay);
    if (doc.body.classList) {
      doc.body.classList.add("modal-open");
    }
  }

  renderCurrent();
  if (typeof closeBtn.focus === "function") {
    closeBtn.focus();
  }

  return { overlay, close, step, getCurrentIndex: () => currentIndex };
}

export function wireVideoLightbox(doc) {
  doc.addEventListener("click", (event) => {
    if (
      event.defaultPrevented ||
      event.button !== 0 ||
      event.metaKey ||
      event.ctrlKey ||
      event.shiftKey ||
      event.altKey
    ) {
      return;
    }
    const target = event.target;
    const card =
      target && target.closest
        ? target.closest("a.thumb-card[data-media-url], a.reel-card[data-media-url]")
        : null;
    if (!card) {
      return;
    }
    const { items, startIndex } = collectPlaylistForCard(card, doc);
    if (items.length === 0) {
      return;
    }
    event.preventDefault();
    openVideoModal(doc, items, startIndex, card);
  });
}

export async function loadMoreForButton(button, doc, fetchImpl, pageSize = 6) {
  const slug = button.dataset.awardSlug;
  const offset = Number.parseInt(button.dataset.nextOffset || "0", 10);
  if (!slug || Number.isNaN(offset) || button.disabled) {
    return;
  }

  const list = doc.querySelector(`ol.winners[data-award-slug="${slug}"]`);
  if (!list) {
    return;
  }

  button.disabled = true;
  button.textContent = "Loading more winners…";

  try {
    const response = await fetchImpl(
      `/api/awards/${encodeURIComponent(slug)}/winners?offset=${offset}&limit=${pageSize}`,
      { headers: { accept: "application/json" } }
    );
    if (!response.ok) {
      throw new Error(`HTTP ${response.status}`);
    }
    const payload = await response.json();
    const entries = Array.isArray(payload.entries) ? payload.entries : [];
    for (const entry of entries) {
      list.appendChild(buildWinnerElement(doc, entry, slug));
    }

    const total = Number(payload.total_unique) || offset + entries.length;
    const nextOffset =
      typeof payload.next_offset === "number" ? payload.next_offset : null;

    if (nextOffset === null || entries.length === 0) {
      const container = button.closest ? button.closest(".explore-more") : null;
      if (container && container.remove) {
        container.remove();
      } else if (button.remove) {
        button.remove();
      }
    } else {
      button.dataset.nextOffset = String(nextOffset);
      button.dataset.total = String(total);
      button.disabled = false;
      button.textContent = `Explore more winners (${nextOffset} of ${total} shown) →`;
    }
  } catch {
    button.disabled = false;
    button.textContent = "Couldn't load more — try again →";
  }
}

export function wireExploreMore(doc, fetchImpl = globalThis.fetch) {
  const buttons = doc.querySelectorAll(".load-more-btn");
  for (const button of buttons) {
    button.addEventListener("click", () => {
      void loadMoreForButton(button, doc, fetchImpl);
    });
  }
}

export function wireCountdown(doc) {
  const video = doc.querySelector("#countdown");
  const button = doc.querySelector(".countdown-play");
  if (!video || !button) return;

  button.hidden = false;
  button.addEventListener("click", () => {
    video.focus();
    video.play().catch(() => {
      // Let the native controls report errors and handle retries.
      button.hidden = true;
    });
  });
  video.addEventListener("play", () => { button.hidden = true; });
  video.addEventListener("ended", () => { button.hidden = false; });
}

if (typeof document !== "undefined") {
  wireCountdown(document);
  wireExploreMore(document);
  wireVideoLightbox(document);
}
