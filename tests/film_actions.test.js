import { test } from "node:test";
import assert from "node:assert/strict";
import { wireFilmActions } from "../public/films/share.js";

function controls(nav = {}, fetchMedia) {
  const share = { hidden:true, textContent:"Share video", addEventListener(event, callback) {
    assert.equal(event, "click");
    this.click = callback;
  }};
  const status = {};
  const selectors = {
    "a[download]": {href:"/films/file.mp4", download:"file.mp4"},
    "[data-send]":share, "[role=status]":status,
  };
  wireFilmActions({querySelector: key => selectors[key]}, nav, fetchMedia);
  return {share, status};
}

test("download is the only action when native file sharing is unavailable", () => {
  assert.ok(controls().share.hidden);
  assert.ok(controls({canShare(){ throw Error(); },share(){}}).share.hidden);
  assert.ok(controls({canShare:()=>false,share(){}}).share.hidden);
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
  assert.match(status.textContent,/Download/);
});
