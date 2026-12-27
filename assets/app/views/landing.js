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

export function buildWinnerElement(doc, entry) {
  const li = doc.createElement("li");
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
      list.appendChild(buildWinnerElement(doc, entry));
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

if (typeof document !== "undefined") {
  wireExploreMore(document);
}
