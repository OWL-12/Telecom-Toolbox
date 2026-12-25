import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { loadKnowledge, loadKnowledgeFile, lookupHangupCause, selectRules } from './load.mjs';

const packPath = new URL('../../knowledge/freeswitch/pack.json', import.meta.url);
const raw = await readFile(packPath, 'utf8');
const pack = JSON.parse(raw);
const fixture = new URL('../../fixtures/freeswitch/knowledge-baseline/', import.meta.url);
const log = await readFile(new URL('input.log', fixture), 'utf8');
const expected = JSON.parse(await readFile(new URL('expected.json', fixture), 'utf8'));

// Synthetic producer grammar only. Actual FreeSWITCH parsing belongs in Rust.
const linePattern = /^(?:(?<uuid>[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}) )?(?<timestamp>\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}:\d{2}(?:\.\d{1,6})?(?:Z|[+-]\d{2}:\d{2})?) \[(?<level>[A-Z]+)\] (?<file>[\w.-]+):(?<sourceLine>\d+) (?<message>.*)$/i;
const observations = [];
let startByte = 0;
for (const [index, rawLine] of log.match(/[^\n]+\n?/g).entries()) {
  const fields = linePattern.exec(rawLine.trimEnd())?.groups;
  assert.ok(fields, 'Invalid fixture line ' + (index + 1));
  const explicitZone = /(?:Z|[+-]\d{2}:\d{2})$/.test(fields.timestamp);
  const fact = /^(state|hangup|sip_status)=([A-Z0-9_]+)$/.exec(fields.message);
  observations.push({
    ...fields,
    uuid: fields.uuid?.toLowerCase() ?? null,
    timeMs: explicitZone ? Date.parse(fields.timestamp) : null,
    line: index + 1,
    startByte,
    endByte: startByte + Buffer.byteLength(rawLine.replace(/\r?\n$/, '')),
    kind: fact?.[1],
    value: fact?.[2],
  });
  startByte += Buffer.byteLength(rawLine);
}

// Exercise ordered conditions against observations from a single synthetic source.
function witness(rule, records) {
  const { sequence, max_span_ms } = rule.match_conditions;
  const fits = (record, condition) => record.kind === condition.kind && record.value === condition.value;
  for (const [index, first] of records.entries()) {
    if (!first.uuid || !Number.isFinite(first.timeMs) || !fits(first, sequence[0])) continue;
    const evidence = [first];
    for (const candidate of records.slice(index + 1)) {
      if (evidence.length === sequence.length) break;
      if (candidate.uuid !== first.uuid || !Number.isFinite(candidate.timeMs)
        || candidate.timeMs < evidence.at(-1).timeMs || candidate.timeMs - first.timeMs > max_span_ms) continue;
      if (fits(candidate, sequence[evidence.length])) evidence.push(candidate);
    }
    if (evidence.length === sequence.length) return evidence.map(record => record.line);
  }
  return null;
}

test('loads the offline pack and resolves the provenance index', async () => {
  assert.deepEqual(await loadKnowledgeFile(packPath), { ok: true, pack });
  const catalog = JSON.parse(await readFile(new URL('../../docs/knowledge/sources.yaml', import.meta.url), 'utf8'));
  assert.equal(catalog.sources.length, 11);
  assert.deepEqual(Object.keys(pack.sources), catalog.sources.map(source => source.id));
  for (const source of catalog.sources) {
    assert.deepEqual(pack.sources[source.id], { url: source.url, title: source.title });
    await readFile(new URL(source.local_path, new URL('../../docs/knowledge/', import.meta.url)));
  }
});

test('parses fixture source location and exact byte range', () => {
  const row = observations[0];
  assert.equal(row.file, 'switch_channel.c');
  assert.equal(row.sourceLine, '100');
  assert.equal(Buffer.from(log).subarray(row.startByte, row.endByte).toString(), log.split(/\r?\n/)[0]);
});

test('preserves a log with no UUID as an uncorrelated record', () => {
  assert.equal(observations[expected.missing_uuid_line - 1].uuid, null);
});

test('keeps fractional timestamps and distinguishes explicit offsets from local time', () => {
  assert.equal(observations[0].timestamp, '2026-01-01T00:00:00.123456Z');
  assert.equal(observations[2].timeMs, null);
  assert.equal(observations[3].timeMs, Date.parse('2026-01-01T00:00:03Z'));
});

test('extracts multiple supported log levels', () => {
  assert.deepEqual(observations.map(row => row.level), expected.levels);
  const levels = pack.log_patterns.find(pattern => pattern.kind === 'levels').values;
  assert.ok(observations.every(row => levels.includes(row.level)));
});

test('retains unrecognized hangup values without inventing a code', () => {
  const id = observations.at(-1).value;
  assert.equal(id, expected.unknown_cause);
  assert.deepEqual(lookupHangupCause(pack, id), { kind: 'unknown', id });
  const { cause } = lookupHangupCause(pack, 'RECOVERY_ON_TIMER_EXPIRE');
  assert.equal(cause.q850, 102);
  assert.equal(cause.sip_mappings[0].direction, 'cause_to_sip');
});

test('requires ordered same-channel observations within the time window', () => {
  const rules = selectRules(pack, '1.10.12', { includeDraft: true });
  assert.equal(rules.length, 2);
  for (const rule of rules) {
    assert.deepEqual(witness(rule, observations), expected.matches[rule.rule_id]);
    assert.equal(witness(rule, observations.slice(0, 3)), null);
    assert.equal(witness(rule, observations.toReversed()), null);
    assert.equal(witness(rule, observations.map(row => ({ ...row, uuid: null }))), null);
    assert.equal(witness(rule, observations.map(row => row.line === 5
      ? { ...row, timeMs: row.timeMs + 180000 } : row)), null);
  }
});

test('rejects malformed JSON, invalid rule fields and unknown source IDs', () => {
  assert.equal(loadKnowledge('{').ok, false);
  const candidate = structuredClone(pack);
  candidate.rules[0].source_refs = ['missing'];
  candidate.rules[0].confidence_level = 0.99;
  candidate.rules[0].match_conditions.sequence[0].value = 'CS_UNKNOWN';
  const result = loadKnowledge(JSON.stringify(candidate));
  assert.equal(result.ok, false);
  assert.deepEqual(result.errors.map(error => error.path), [
    '/rules/0/source_refs', '/rules/0/match_conditions', '/rules/0/confidence_level',
  ]);
});

test('rejects duplicate rule IDs', () => {
  const candidate = structuredClone(pack);
  candidate.rules.push(candidate.rules[0]);
  assert.match(loadKnowledge(JSON.stringify(candidate)).errors[0].message, /Duplicate identifier/);
});

test('gates rules by FreeSWITCH version and review status', () => {
  assert.deepEqual(selectRules(pack, '1.10.12'), []);
  for (const candidate of ['1.9.99', '1.10.11', '1.10.13', '1.11.0', 'unknown', '1.10.12-beta']) {
    assert.deepEqual(selectRules(pack, candidate, { includeDraft: true }), []);
  }
  const future = structuredClone(pack);
  future.rules[0].applicable_versions.max_inclusive = '1.11.2';
  assert.equal(selectRules(future, '1.11.0', { includeDraft: true }).length, 1);
});

test('rejects an unsupported schema and oversized package without throwing', () => {
  assert.equal(loadKnowledge(JSON.stringify({ ...pack, schema_version: 2 })).ok, false);
  assert.equal(loadKnowledge(' '.repeat(1024 * 1024 + 1)).ok, false);
});

test('reports a missing local package without throwing', async () => {
  const result = await loadKnowledgeFile(new URL('missing.json', fixture));
  assert.deepEqual(result, { ok: false, errors: [{ path: '$', message: 'ENOENT' }] });
});


test('checks the synthetic fixture size and SHA-256', async () => {
  const manifest = JSON.parse(await readFile(new URL('manifest.json', fixture), 'utf8'));
  const bytes = Buffer.from(log);
  assert.equal(bytes.length, manifest.size_bytes);
  assert.equal(createHash('sha256').update(bytes).digest('hex'), manifest.sha256);
});
