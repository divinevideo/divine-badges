import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import test from 'node:test';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');

test('scheduled and admin publication share one claim and preserve receipts', t => {
  const db = new DatabaseSync(':memory:');
  t.after(() => db.close());
  db.exec(read('../migrations/0009_showcase_publications.sql'));
  const statement = db.prepare(read('../src/claim_showcase.sql'));
  const claim = (time, scheduled = true, push = true) => statement.run({
    '?1': '2026', '?2': '2027-01-01T' + time + ':00+00:00',
    '?3': Number(scheduled), '?4': Number(push),
  }).changes;

  assert.equal(claim('09:35'), 1);
  assert.equal(claim('09:35'), 0);
  assert.equal(claim('09:36', false), 0);
  db.exec("UPDATE showcase_publications SET top10_award_event_id = 'group'");
  assert.equal(claim('10:00'), 0);
  assert.equal(claim('10:00', false), 1);
  db.exec(`UPDATE showcase_publications SET year_award_event_id = 'winner',
    top10_award_event_id = 'group', discord_sent_at = 'sent'`);
  assert.equal(claim('10:35', true, false), 0);
  assert.equal(claim('10:35'), 1);
  assert.equal(db.prepare('SELECT year_award_event_id FROM showcase_publications').get().year_award_event_id, 'winner');
  db.exec("UPDATE showcase_publications SET winner_push_sent_at = 'sent'");
  assert.equal(claim('11:35'), 1);
  db.exec("UPDATE showcase_publications SET broadcast_push_sent_at = 'sent'");
  assert.equal(claim('12:35'), 0);
  assert.equal(claim('12:35', false), 1);
});
