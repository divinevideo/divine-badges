import {
  BADGE_AWARD,
  BADGE_DEFINITION,
  DIVINE_RELAY,
  PROFILE_BADGES,
  PROFILE_BADGES_D,
  RELAY_LIST_METADATA,
} from "/app/nostr/constants.js?v=2026-04-14-3";
import {
  discoverReadRelays,
  newestFirst,
  relayPublish,
  relayQueryMany,
  relayQueryManyDetailed,
} from "/app/nostr/relay.js?v=2026-04-20-1";
import {
  publishSignedToWriteRelays,
  publishSucceeded,
  readLocalRelays,
  summarizePublishResult,
} from "/app/nostr/publish.js?v=2026-04-20-1";
import {
  beginDivineOAuth,
  bootstrapSession,
  clearStoredSession,
} from "/app/auth/session.js?v=2026-07-03-1";
import {
  buildPublicCreatorSummary,
  loadCreatorProfile,
  loadDivineProfile,
} from "/app/auth/profile.js?v=2026-04-20-1";
import {
  buildAcceptedBadgeRecords,
  buildAcceptProfileBadgesEvent,
  buildAwardedBadgeRecords,
  buildCreatedBadgeActions,
  buildHideProfileBadgesEvent,
  coordinateFromBadgeDefinition,
  coordinatePathFromBadge,
  findTag,
} from "/app/nostr/badges.js?v=2026-04-20-2";
import { resolveProfileId } from "/app/nostr/identity.js?v=2026-04-14-3";
import {
  clearStatus,
  esc,
  replaceView,
  showStatus,
} from "/app/views/common.js?v=2026-04-14-3";
import { renderSafeMarkdown } from "/app/views/markdown.js?v=2026-04-20-1";

const DIVINE_API_BASE = "https://api.divine.video";
const BADGE_META = {
  "diviner-of-the-day": { name: "Diviner of the Day", emoji: "D" },
  "diviner-of-the-week": { name: "Diviner of the Week", emoji: "W" },
  "diviner-of-the-month": { name: "Diviner of the Month", emoji: "M" },
  "diviner-of-the-year-2026": { name: "Diviner of the Year 2026", emoji: "🏆" },
  "top-10-diviner-2026": { name: "Top 10 Diviner 2026", emoji: "★" },
};

let signer = null;
let signerPubkey = null;

function getView() {
  const view = document.getElementById("view");
  if (!view) {
    throw new Error("missing #view");
  }
  return view;
}

function getAuthChip() {
  const chip = document.getElementById("auth-chip");
  if (!(chip instanceof HTMLButtonElement)) {
    throw new Error("missing #auth-chip");
  }
  return chip;
}

function routeProfileId() {
  return decodeURIComponent(window.location.pathname.replace(/^\/p\//, ""));
}

function renderLoggedOutChip() {
  const chip = getAuthChip();
  chip.innerHTML = '<span class="name">Log in</span>';
  chip.onclick = async () => {
    window.location.href = await beginDivineOAuth();
  };
}

function renderLoggedInChip(profile) {
  const chip = getAuthChip();
  const avatar = profile.avatarUrl
    ? `<span class="avatar"><img src="${esc(profile.avatarUrl)}" alt=""></span>`
    : `<span class="avatar">${esc(profile.initials)}</span>`;
  chip.innerHTML = `${avatar}<span class="name">${esc(profile.displayName)}</span>`;
  chip.onclick = () => {
    signer = null;
    signerPubkey = null;
    clearStoredSession();
    renderLoggedOutChip();
    window.location.reload();
  };
}

async function restoreOptionalSession() {
  try {
    const restored = await bootstrapSession();
    if (!restored) {
      renderLoggedOutChip();
      return null;
    }
    signer = restored;
    signerPubkey = await restored.getPublicKey();
    renderLoggedInChip(await loadDivineProfile(signerPubkey, DIVINE_API_BASE));
    return restored;
  } catch {
    renderLoggedOutChip();
    return null;
  }
}

async function loadPublicProfile(pubkey, readRelays = []) {
  let payload = null;
  try {
    const response = await fetch(`${DIVINE_API_BASE}/api/users/${pubkey}`);
    if (response.ok) {
      payload = await response.json();
    }
  } catch {
    payload = null;
  }
  const creator = await loadCreatorProfile(pubkey, {
    relays: readRelays,
    apiBase: DIVINE_API_BASE,
    fetchDivineFn: async () => payload,
  });
  const existingProfile = payload?.profile || {};
  const mergedProfile = {
    ...existingProfile,
    display_name: existingProfile.display_name || creator.displayName || null,
    name: existingProfile.name || creator.displayName || null,
    picture: existingProfile.picture || creator.avatarUrl || null,
    nip05: existingProfile.nip05 || creator.nip05 || null,
    about: existingProfile.about || creator.about || null,
  };
  return {
    ...(payload || {}),
    pubkey,
    profile: mergedProfile,
  };
}

async function loadBadgeState(pubkey) {
  const profileReadRelays = await discoverReadRelays({
    pubkeys: [pubkey],
    seedRelays: [DIVINE_RELAY],
    relayListKind: RELAY_LIST_METADATA,
  });
  const [awardEvents, profileBadgesDetailed, createdBadges] = await Promise.all([
    relayQueryMany(profileReadRelays, [{ kinds: [BADGE_AWARD], "#p": [pubkey] }]),
    relayQueryManyDetailed(profileReadRelays, [
      {
        kinds: [PROFILE_BADGES],
        authors: [pubkey],
        "#d": [PROFILE_BADGES_D],
        limit: 1,
      },
    ]),
    relayQueryMany(profileReadRelays, [{ kinds: [BADGE_DEFINITION], authors: [pubkey] }]),
  ]);
  const anyProfileBadgesOk = profileBadgesDetailed.relays.some(
    (relay) => relay.status === "ok"
  );
  const newestProfileEvent = newestFirst(profileBadgesDetailed.events)[0] || null;
  let profileBadgesStatus;
  let profileEvent;
  if (!anyProfileBadgesOk) {
    profileBadgesStatus = "unknown";
    profileEvent = null;
  } else if (!newestProfileEvent) {
    profileBadgesStatus = "empty";
    profileEvent = {
      kind: PROFILE_BADGES,
      pubkey,
      tags: [["d", PROFILE_BADGES_D]],
      content: "",
      created_at: 0,
    };
  } else {
    profileBadgesStatus = "loaded";
    profileEvent = newestProfileEvent;
  }
  const coordinates = new Set(awardEvents.map((award) => findTag(award.tags, "a")).filter(Boolean));
  const acceptedCoordinates = profileEvent?.tags
    ?.filter((tag) => tag[0] === "a")
    .map((tag) => tag[1]) || [];
  acceptedCoordinates.forEach((coordinate) => coordinates.add(coordinate));
  const authors = [...new Set([...coordinates].map((coordinate) => coordinate.split(":")[1]))];
  const identifiers = [...new Set([...coordinates].map((coordinate) => coordinate.split(":")[2]))];
  const definitionReadRelays = await discoverReadRelays({
    pubkeys: authors,
    seedRelays: profileReadRelays,
    relayListKind: RELAY_LIST_METADATA,
  });
  const referencedDefinitions =
    authors.length && identifiers.length
      ? await relayQueryMany(definitionReadRelays, [
          {
            kinds: [BADGE_DEFINITION],
            authors,
            "#d": identifiers,
          },
        ])
      : [];
  const definitionsByCoordinate = new Map();
  for (const badge of newestFirst([...createdBadges, ...referencedDefinitions])) {
    definitionsByCoordinate.set(coordinateFromBadgeDefinition(badge), badge);
  }
  const badgeDefinitions = [...definitionsByCoordinate.values()];
  return {
    pubkey,
    profileEvent,
    profileBadgesStatus,
    awarded: buildAwardedBadgeRecords(awardEvents, badgeDefinitions),
    accepted: buildAcceptedBadgeRecords(profileEvent, awardEvents, badgeDefinitions),
    created: newestFirst(createdBadges),
  };
}

function renderCreatedBadgeActionsMarkup(actions) {
  const parts = [];
  if (actions.view) {
    parts.push(
      `<a class="secondary" href="${esc(actions.view.href)}">${esc(actions.view.label)}</a>`
    );
  }
  if (actions.edit) {
    parts.push(
      `<a class="secondary" href="${esc(actions.edit.href)}">${esc(actions.edit.label)}</a>`
    );
  }
  if (actions.award) {
    parts.push(
      `<a class="primary" href="${esc(actions.award.href)}">${esc(actions.award.label)}</a>`
    );
  }
  if (actions.share) {
    parts.push(
      `<button type="button" class="secondary" data-action="copy-link" data-share-href="${esc(
        actions.share.href
      )}">${esc(actions.share.label)}</button>`
    );
  }
  return parts.join("");
}

function wireCreatedBadgeActionHandlers(root) {
  if (!root) return;
  root.querySelectorAll('button[data-action="copy-link"]').forEach((button) => {
    button.onclick = async () => {
      const relative = button.dataset.shareHref || "";
      const absolute = typeof window !== "undefined" && window.location
        ? `${window.location.origin}${relative}`
        : relative;
      const originalLabel = button.textContent;
      try {
        if (navigator?.clipboard?.writeText) {
          await navigator.clipboard.writeText(absolute);
        } else {
          throw new Error("clipboard unavailable");
        }
        button.textContent = "Copied!";
      } catch {
        button.textContent = "Copy failed";
      }
      setTimeout(() => {
        button.textContent = originalLabel;
      }, 1000);
    };
  });
}

function badgeCardMarkup(record, actions = "") {
  const coordinate = record.coordinate || coordinateFromBadgeDefinition(record.badge);
  const badgeId = coordinate.split(":")[2];
  const meta = BADGE_META[badgeId] || {
    name: findTag(record.badge.tags, "name") || badgeId || "Badge",
    emoji: "★",
  };
  const description = findTag(record.badge.tags, "description");
  const period = findTag(record.award?.tags || [], "period");
  const issuer = findTag(record.badge.tags, "name") ? "Divine badge" : "Badge";
  const badgePath = coordinatePathFromBadge(record.badge);
  return `
    <li class="badge">
      <div class="med">${esc(meta.emoji)}</div>
      <div class="info">
        <a class="name" href="${esc(badgePath)}">${esc(meta.name)}</a>
        ${period ? `<div class="period">${esc(period)}</div>` : ""}
        <div class="issuer">${esc(issuer)}</div>
        ${description ? `<div class="description">${renderSafeMarkdown(description)}</div>` : ""}
      </div>
      <div class="actions">${actions}</div>
    </li>
  `;
}

function renderProfileHeader(payload, pubkey, badgeState, isOwner) {
  const summary = buildPublicCreatorSummary({ pubkey, payload, badgeState });
  const avatar = summary.avatarUrl
    ? `<img src="${esc(summary.avatarUrl)}" alt="">`
    : esc(summary.initials);
  const subItems = [
    summary.subline,
    badgeState.created.length ? `${badgeState.created.length} created` : null,
    isOwner ? "Your badge profile" : null,
  ].filter(Boolean);
  return `
    <section class="profile-hero">
      <div class="identity-row">
        <div class="profile-avatar">${avatar}</div>
        <div>
          <div class="profile-kicker">${esc(summary.kicker)}</div>
          <div class="profile-name">${esc(summary.displayName)}</div>
          ${subItems.length ? `<div class="profile-sub">${subItems.map((item) => `<span>${esc(item)}</span>`).join("")}</div>` : ""}
        </div>
      </div>
      <p class="profile-bio">${esc(summary.about || "Public badge history and Divine creator stats, pulled into one place.")}</p>
      <div class="stats-grid">
        ${summary.stats
          .map(
            (stat) => `
              <div class="stat-card">
                <div class="stat-label">${esc(stat.label)}</div>
                <div class="stat-value">${esc(stat.value)}</div>
              </div>
            `
          )
          .join("")}
      </div>
    </section>
  `;
}

function renderTabs(state, canEdit) {
  return `
    <div class="tabs">
      <div class="tab-buttons">
        <button class="tab-button active" data-tab="accepted">Accepted (${state.accepted.length})</button>
        <button class="tab-button" data-tab="awarded">Awarded (${state.awarded.length})</button>
        <button class="tab-button" data-tab="created">Created (${state.created.length})</button>
      </div>
      <div class="tab-panel" id="tab-panel"></div>
    </div>
  `;
}

function mountTabInteractions(pubkey, state, canEdit) {
  const panel = document.getElementById("tab-panel");
  const buttons = [...document.querySelectorAll(".tab-button")];
  const acceptedIds = new Set(state.accepted.map((record) => record.award.id));

  const renderTab = (tab) => {
    buttons.forEach((button) => {
      button.classList.toggle("active", button.dataset.tab === tab);
    });
    if (tab === "accepted") {
      panel.innerHTML = state.accepted.length
        ? `<ul class="badges">${state.accepted.map((record) => badgeCardMarkup(record)).join("")}</ul>`
        : '<div class="empty">No accepted badges on this profile yet.</div>';
      return;
    }
    if (tab === "created") {
      if (!state.created.length) {
        panel.innerHTML = '<div class="empty">No created badges here yet.</div>';
        return;
      }
      panel.innerHTML = `<ul class="badges">${state.created
        .map((badge) => {
          const actions = buildCreatedBadgeActions({ badge, isOwner: canEdit });
          return badgeCardMarkup(
            {
              badge,
              coordinate: coordinateFromBadgeDefinition(badge),
              award: null,
            },
            renderCreatedBadgeActionsMarkup(actions)
          );
        })
        .join("")}</ul>`;
      wireCreatedBadgeActionHandlers(panel);
      return;
    }
    panel.innerHTML = state.awarded.length
      ? `<ul class="badges">${state.awarded
          .map((record) => {
            if (!canEdit) {
              return badgeCardMarkup(record);
            }
            const accepted = acceptedIds.has(record.award.id);
            return badgeCardMarkup(
              record,
              `
                <button data-action="accept" data-coordinate="${esc(record.coordinate)}" data-award-id="${esc(
                  record.award.id
                )}" ${accepted ? "disabled" : ""}>Accept</button>
                <button data-action="hide" data-award-id="${esc(record.award.id)}" ${
                  accepted ? "" : "disabled"
                }>Hide</button>
              `
            );
          })
          .join("")}</ul>`
      : '<div class="empty">No awarded badges here yet.</div>';

    panel.querySelectorAll("button[data-action]").forEach((button) => {
      button.onclick = async () => {
        if (state.profileBadgesStatus === "unknown") {
          showStatus(
            getView(),
            "err",
            "Your profile_badges list could not be loaded from any relay. Check relay settings at /relays and try again."
          );
          return;
        }
        button.disabled = true;
        try {
          const createdAt = Math.floor(Date.now() / 1000);
          const event =
            button.dataset.action === "accept"
              ? buildAcceptProfileBadgesEvent({
                  pubkey,
                  profileEvent: state.profileEvent,
                  badgeCoordinate: button.dataset.coordinate,
                  awardId: button.dataset.awardId,
                  relayUrl: DIVINE_RELAY,
                  createdAt,
                })
              : buildHideProfileBadgesEvent({
                  pubkey,
                  profileEvent: state.profileEvent,
                  awardId: button.dataset.awardId,
                  createdAt,
                });
          const outcome = await publishSignedToWriteRelays({
            pubkey,
            unsignedEvent: event,
            signer,
            localRelays: readLocalRelays(),
          });
          if (publishSucceeded(outcome)) {
            if (outcome.result.failed.length > 0) {
              const failedUrls = outcome.result.failed
                .map((entry) => entry.relayUrl)
                .join(", ");
              showStatus(
                getView(),
                "info",
                `${summarizePublishResult(outcome)} (failed: ${failedUrls}). Reload to refresh badge state.`
              );
              button.disabled = false;
            } else {
              window.location.reload();
            }
          } else {
            showStatus(
              getView(),
              "err",
              `Could not update badges: ${summarizePublishResult(outcome)}`
            );
            button.disabled = false;
          }
        } catch (error) {
          showStatus(getView(), "err", `Could not update badges: ${error.message || error}`);
          button.disabled = false;
        }
      };
    });
  };

  buttons.forEach((button) => {
    button.onclick = () => renderTab(button.dataset.tab);
  });
  renderTab("accepted");
}

export async function mountProfilePage() {
  const root = getView();
  replaceView(root, '<p class="status info">Loading profile…</p>');
  await restoreOptionalSession();

  try {
    const routeId = routeProfileId();
    const pubkey = await resolveProfileId(routeId);
    const readRelays = await discoverReadRelays({
      pubkeys: [pubkey],
      seedRelays: [DIVINE_RELAY],
      relayListKind: RELAY_LIST_METADATA,
    });
    const [profilePayload, badgeState] = await Promise.all([
      loadPublicProfile(pubkey, readRelays),
      loadBadgeState(pubkey),
    ]);
    const isOwner = signerPubkey === pubkey;
    replaceView(
      root,
      `${renderProfileHeader(profilePayload, pubkey, badgeState, isOwner)}
       ${renderTabs(badgeState, isOwner)}`
    );
    mountTabInteractions(pubkey, badgeState, isOwner);
    clearStatus();
  } catch (error) {
    replaceView(
      root,
      `<div class="empty">Could not load this badge profile.</div>`
    );
    showStatus(root, "err", error.message || String(error));
  }
}
