import { execFileSync } from 'node:child_process'
import assert from 'node:assert/strict'

const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--no-deps', '--locked', '--format-version', '1']))
const allowed = new Map([
  ['domain', []],
  ['application', ['domain']],
  ['storage-sqlite', ['domain', 'application']],
  ...['parser-freeswitch', 'parser-sip', 'parser-sdp', 'parser-pcap', 'correlation', 'diagnostics', 'report']
    .map(name => [name, ['domain']]),
])

for (const member of metadata.packages) {
  if (member.name === 'telecom-toolbox') continue
  assert.ok(allowed.has(member.name), 'Declare dependency policy for ' + member.name)
  for (const dependency of member.dependencies) {
    if (dependency.path) {
      assert.ok(allowed.get(member.name).includes(dependency.name), member.name + ' -> ' + dependency.name)
    }
    assert.doesNotMatch(dependency.name, /^tauri($|-)/)
  }
}
