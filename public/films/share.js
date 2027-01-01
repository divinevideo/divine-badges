export function wireFilmActions(root, nav = navigator, fetchMedia = fetch) {
  const link = root.querySelector("a[download]");
  const share = root.querySelector("[data-send]");
  const status = root.querySelector("[role=status]");
  const url = new URL(root.dataset.page, root.ownerDocument.baseURI).href;
  const caption = root.dataset.caption + "\n" + url;
  const manual = root.querySelector("textarea");

  for (const button of root.querySelectorAll("[data-copy]")) {
    button.hidden = false;
    button.addEventListener("click", async () => {
      const isLink = button.dataset.copy === "link";
      const value = isLink ? url : caption;
      manual.hidden = true;
      try {
        await nav.clipboard.writeText(value);
        status.textContent = isLink ? "Link copied" : "Caption copied";
      } catch {
        manual.hidden = false;
        manual.value = value;
        manual.select();
        status.textContent = "Select and copy the text below.";
      }
    });
  }

  if (!link || !share || !nav.share || !nav.canShare || typeof File === "undefined") return;
  const file = blob => new File([blob], link.download, { type: "video/mp4" });
  try {
    if (!nav.canShare({ files: [file("test")] })) return;
  } catch {
    return;
  }

  // Keep the native share sheet on a fresh tap, even on slow connections.
  share.hidden = false;
  let ready;
  const label = share.textContent;
  function reset() {
    ready = undefined;
    share.textContent = label;
  }
  share.addEventListener("click", async () => {
    share.disabled = true;
    try {
      if (!ready) {
        status.textContent = "Preparing the MP4…";
        const response = await fetchMedia(link.href);
        if (!response.ok || response.headers.get("Content-Type")?.split(";")[0] !== "video/mp4") {
          throw new Error("Video unavailable");
        }
        const video = file(await response.blob());
        if (!video.size || !nav.canShare({ files: [video] })) throw new Error("Unsupported file");
        ready = video;
        share.textContent = "Share now";
        status.textContent = "Video ready. Tap Share now to choose an app.";
      } else {
        status.textContent = "";
        await nav.share({ files: [ready] });
        reset();
      }
    } catch (error) {
      if (error.name !== "AbortError") {
        reset();
        status.textContent = "Use Download MP4 and attach the file in your app.";
      }
    } finally {
      share.disabled = false;
    }
  });
}

if (typeof document !== "undefined") {
  for (const group of document.querySelectorAll(".film-actions")) wireFilmActions(group);
}
