import { open } from 'node:fs/promises';

const text = value => typeof value === 'string' && value.trim().length > 0;
const record = value => value !== null && typeof value === 'object' && !Array.isArray(value);
const oneOf = (...choices) => value => choices.includes(value);
const list = predicate => value => Array.isArray(value) && value.length > 0 && value.every(predicate);
const identifier = value => text(value) && /^[a-z0-9][a-z0-9._-]*$/i.test(value);
const version = value => {
  if (!text(value) || !/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(value)) return null;
  const parts = value.split('.').map(Number);
  return parts.every(Number.isSafeInteger) ? parts : null;
};

function compare(left, right) {
  for (let index = 0; index < left.length; index++) {
    if (left[index] !== right[index]) return left[index] - right[index];
  }
  return 0;
}

function validRange(range) {
  if (!record(range)) return false;
  const min = version(range.min_inclusive);
  const max = version(range.max_inclusive);
  return min !== null && max !== null && compare(min, max) <= 0;
}

export function supportsVersion(range, candidate) {
  const current = version(candidate);
  return current !== null && validRange(range)
    && compare(version(range.min_inclusive), current) <= 0
    && compare(current, version(range.max_inclusive)) <= 0;
}

function validatePack(pack) {
  const errors = [];
  const check = (condition, path, message) => {
    if (!condition) errors.push({ path, message });
    return condition;
  };
  if (!check(record(pack), '$', 'Expected a knowledge pack object')) return errors;
  if (!check(pack.schema_version === 1, '/schema_version', 'Unsupported schema version')) return errors;
  check(version(pack.pack_version) !== null, '/pack_version', 'Expected major.minor.patch');
  if (!check(pack.component === 'freeswitch', '/component', 'Unsupported component')) return errors;
  const sources = record(pack.sources) ? pack.sources : {};
  check(Object.keys(sources).length > 0, '/sources', 'Expected a nonempty source catalog');
  for (const [id, source] of Object.entries(sources)) {
    check(identifier(id) && record(source) && text(source.title) && text(source.url)
      && /^https:\/\/[a-z0-9.-]+(?:\/|$)/i.test(source.url), '/sources/' + id, 'Invalid source title or HTTPS URL');
  }
  const refs = list(id => identifier(id) && Object.hasOwn(sources, id));
  const ids = new Set();
  const visitedEdges = new Set();
  const positiveInt = value => Number.isSafeInteger(value) && value > 0;
  const statusCode = value => Number.isInteger(value) && value >= 100 && value <= 699;
  const state = value => Array.isArray(pack.channel_states)
    && pack.channel_states.some(item => item?.id === value && item.kind === 'state');
  const cause = value => Array.isArray(pack.hangup_causes)
    && pack.hangup_causes.some(item => item?.id === value);
  const condition = item => record(item) && text(item.value) && (
    (item.kind === 'state' && state(item.value))
    || (item.kind === 'hangup' && cause(item.value))
    || (item.kind === 'sip_status' && /^\d{3}$/.test(item.value) && statusCode(Number(item.value)))
  );
  const verified = oneOf('verified', 'draft');
  const expected = {
    log_patterns: { kind: oneOf('levels','format','uuid','timestamp','source_location','channel_state','hangup','anomaly'),
      description: text, status: verified },
    hangup_causes: { q850: value => Number.isInteger(value) && value >= 0 && value <= 127,
      explanation: text, common_scenarios: list(text), troubleshooting_steps: list(text), sip_mappings: mappings =>
        Array.isArray(mappings) && mappings.every(mapping => record(mapping)
          && statusCode(mapping.sip_status) && oneOf('cause_to_sip', 'sip_to_cause')(mapping.direction)
          && text(mapping.context) && validRange(mapping.applicable_versions) && refs(mapping.source_refs)) },
    channel_states: { description: text, kind: oneOf('state', 'sentinel'), applicable_versions: validRange },
    channel_transitions: { from: state, to: state, applicable_versions: validRange },
    state_anomalies: { description: text, applicable_versions: validRange },
    rules: { rule_version: positiveInt, title: text, category: identifier,
      severity: oneOf('info', 'warning', 'error'), status: verified,
      match_conditions: match => record(match) && match.correlation_key === 'channel_uuid'
        && positiveInt(match.max_span_ms) && list(condition)(match.sequence),
      explanation: text, possible_causes: list(text), troubleshooting_steps: list(text),
      applicable_versions: validRange, confidence_level: oneOf('limited', 'moderate', 'strong') },
  };
  for (const [collection, fields] of Object.entries(expected)) {
    if (!check(Array.isArray(pack[collection]), '/' + collection, 'Expected an array')) continue;
    for (const [index, item] of pack[collection].entries()) {
      const path = '/' + collection + '/' + index;
      if (!check(record(item), path, 'Expected an object')) continue;
      if (collection === 'channel_transitions') {
        const edge = JSON.stringify([item.from, item.to, item.applicable_versions]);
        check(!visitedEdges.has(edge), path, 'Duplicate state transition');
        visitedEdges.add(edge);
      } else {
        const key = collection === 'rules' ? 'rule_id' : 'id';
        if (check(identifier(item[key]), path + '/' + key, 'Invalid identifier')) {
          check(!ids.has(item[key]), path + '/' + key, 'Duplicate identifier: ' + item[key]);
          ids.add(item[key]);
        }
      }
      check(refs(item.source_refs), path + '/source_refs', 'Expected known source IDs');
      for (const [field, accepts] of Object.entries(fields)) {
        check(accepts(item[field]), path + '/' + field, 'Missing or invalid ' + field);
      }
      if (collection === 'log_patterns' && item.kind === 'levels') {
        check(list(identifier)(item.values), path + '/values', 'Expected log levels');
      }
    }
  }
  return errors;
}

const MAX_PACK_BYTES = 1024 * 1024;

export function loadKnowledge(json) {
  try {
    if (Buffer.byteLength(json) > MAX_PACK_BYTES) {
      return { ok: false, errors: [{ path: '$', message: 'Knowledge pack exceeds 1 MiB' }] };
    }
    const pack = JSON.parse(json);
    const errors = validatePack(pack);
    return errors.length === 0 ? { ok: true, pack } : { ok: false, errors };
  } catch (error) {
    return { ok: false, errors: [{ path: '$', message: error.message }] };
  }
}

export async function loadKnowledgeFile(path) {
  try {
    const file = await open(path, 'r');
    try {
      const stream = file.createReadStream({ start: 0, end: MAX_PACK_BYTES, autoClose: false });
      const chunks = [];
      for await (const chunk of stream) chunks.push(chunk);
      const bytes = Buffer.concat(chunks);
      if (bytes.length > MAX_PACK_BYTES) {
        return { ok: false, errors: [{ path: '$', message: 'Knowledge pack exceeds 1 MiB' }] };
      }
      return loadKnowledge(new TextDecoder('utf-8', { fatal: true }).decode(bytes));
    } finally {
      await file.close();
    }
  } catch (error) {
    return { ok: false, errors: [{ path: '$', message: error.code ?? error.message }] };
  }
}

export function selectRules(pack, freeswitchVersion, { includeDraft = false } = {}) {
  return pack.rules.filter(rule => supportsVersion(rule.applicable_versions, freeswitchVersion)
    && (rule.status === 'verified' || includeDraft));
}

export function lookupHangupCause(pack, id) {
  const cause = pack.hangup_causes.find(item => item.id === id);
  return cause ? { kind: 'known', cause } : { kind: 'unknown', id };
}

