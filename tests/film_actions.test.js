import { test } from "node:test";
import assert from "node:assert/strict";
import { wireFilmActions } from "../public/films/share.js";

function controls(nav = {}, fetchMedia) {
  function button(copy) {
    return { hidden: true, dataset: {copy}, addEventListener(event, callback) {
      assert.equal(event, "click");
      this.click = callback;
    }};
  }
  const share = {...button(), textContent:"Share video"};
  const caption = button("caption");
  const link = button("link");
  const status = {};
  const manual = {select() {this.selected = true;}};
  const selectors = {
    "a[download]": {href:"/films/file.mp4", download:"file.mp4"},
    "[data-send]":share, "[role=status]":status, textarea:manual,
  };
  wireFilmActions({
    dataset:{page:"/reel/2026/2", caption:"Thanks, creator!"},
    ownerDocument:{baseURI:"https://badges.divine.video/2026"},
    querySelector: key => selectors[key],
    querySelectorAll: () => [link,caption],
  }, nav, fetchMedia);
  return {share, caption, link, status, manual};
}

test("copy a creator link or caption including the correct URL, without fetching video", async () => {
  const copied = [];
  const {link, caption, share} = controls({clipboard:{writeText:text=>copied.push(text)}});
  assert.ok(share.hidden);
  await link.click();
  await caption.click();
  const url = "https://badges.divine.video/reel/2026/2";
  assert.deepEqual(copied, [url, "Thanks, creator!\n"+url]);
});

test("manual copy works if clipboard or file sharing is blocked", async () => {
  const {manual, caption, share} = controls({canShare(){ throw Error(); },share(){}});
  assert.ok(share.hidden);
  await caption.click();
  assert.ok(manual.selected);
  assert.equal(manual.hidden,false);
  assert.match(manual.value,/Thanks, creator!/);
});

test("prepare once on demand, retry after cancellation and release after sharing", async () => {
  let fetches = 0;
  const sent = [];
  const {share} = controls({canShare:()=>true, share({files}){
    sent.push(files[0]);
    if(sent.length===1) throw new DOMException("Cancelled","AbortError");
  }}, async url=>{
    assert.equal(url,"/films/file.mp4");
    fetches++;
    return new Response("data",{headers:{"Content-Type":"video/mp4"}});
  });
  assert.equal(fetches,0);
  await share.click();
  assert.equal(share.textContent,"Share now");
  assert.equal(sent.length,0);
  await share.click();
  await share.click();
  assert.equal(fetches,1);
  assert.equal(sent.length,2);
  assert.equal(sent[0].name,"file.mp4");
  assert.equal(sent[0].type,"video/mp4");
  assert.equal(await sent[0].text(),"data");
  assert.equal(share.textContent,"Share video");
});

test("a missing MP4 never opens a share sheet",async () => {
  const {status,share} = controls({canShare:()=>true,share:assert.fail},async()=>new Response("html"));
  await share.click();
  assert.equal(share.disabled,false);
  assert.match(status.textContent,/Download MP4/);
});
