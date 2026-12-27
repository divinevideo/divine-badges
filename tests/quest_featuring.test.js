import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import test from 'node:test';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const schema = read('../migrations/0010_quests.sql');
const update = read('../src/quests/set_featuring.sql');

test('withdrawal wins in either order, including retries and the last valid second', t => {
  const db = new DatabaseSync(':memory:');
  t.after(() => db.close());
  db.exec(schema);
  const first = 'a'.repeat(64);
  const second = 'b'.repeat(64);
  const insert = db.prepare(`INSERT INTO quest_accounts
    (pubkey, cohort, tz, enroll_tz, join_date, joined_at, deadline, max_day, created_at, updated_at)
    VALUES (?, 'quest', 'UTC', 'UTC', '2026-11-20', '', '', 30, '', '')`);
  insert.run(first);
  insert.run(second);
  const write = db.prepare(update);
  const save = (key, optIn, receivedAt) => write.run({
    '?1': Number(optIn), '?2': '2026-12-20T00:00:00Z', '?3': key,
    '?4': receivedAt, '?5': 120,
  }).changes;
  const load = () => db.prepare('SELECT * FROM quest_accounts WHERE pubkey = ?').get(first);
  const start = db.prepare('SELECT unixepoch() AS now').get().now;

  assert.equal(save(first, true, start), 1);
  assert.equal(save(first, true, start), 1);
  assert.equal(load().featuring_opt_in, 1);
  assert.equal(save(first, false, start), 1);
  assert.equal(save(first, false, start), 1);
  const withdrawn = load().featuring_withdrawn_at;
  assert.ok(withdrawn >= start);
  db.prepare("UPDATE quest_accounts SET updated_at = '2030-01-01' WHERE pubkey = ?").run(first);
  for (const receivedAt of [start - 1, withdrawn, withdrawn + 1, withdrawn + 120]) {
    assert.equal(save(first, true, receivedAt), 0);
    assert.equal(load().featuring_opt_in, 0);
  }
  assert.equal(save(second, true, withdrawn), 1);
  assert.equal(save(first, true, withdrawn + 121), 1);
  assert.equal(load().featuring_opt_in, 1);
});
