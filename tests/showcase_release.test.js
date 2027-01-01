import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";

test("live releases share a lease and cron retries only safe unfinished steps", () => {
  const db = new DatabaseSync(":memory:");
  db.exec(readFileSync("migrations/0009_showcase_publications.sql", "utf8"));
  const source = readFileSync("src/repository.rs", "utf8");
  const sql = source.match(/CLAIM_SHOWCASE_RELEASE_SQL: &str =\s*"([^"]+)"/)[1]
    .replace(/\\\s+/g, " ").replace(/\?\d/g, "?");
  const stmt = db.prepare(sql);
  const claim = (minute, manual = 0, enabled = 1) =>
    stmt.run("2026", new Date(Date.UTC(2027, 0, 1, 0, minute)).toISOString(), manual, enabled).changes;
  assert.equal(claim(0), 1);
  assert.equal(claim(0), 0);
  assert.equal(claim(15, 1), 0);
  assert.equal(claim(30), 1);
  db.exec("UPDATE showcase_publications SET top10_award_event_id = 'sent'");
  assert.equal(claim(60), 0, "ambiguous Discord delivery needs operator recovery");
  assert.equal(claim(60, 1), 1);
  assert.equal(claim(61), 0);
  db.exec("UPDATE showcase_publications SET discord_sent_at = 'sent'");
  assert.equal(claim(90, 0, 0), 0);
  assert.equal(claim(90), 1);
  db.exec("UPDATE showcase_publications SET winner_push_sent_at = 'sent'");
  assert.equal(claim(120), 1);
  db.exec("UPDATE showcase_publications SET broadcast_push_sent_at = 'sent'");
  assert.equal(claim(150), 0);
  db.close();
});
