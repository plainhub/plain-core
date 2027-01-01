import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'

test('web generation emits only enum declarations and preserves client code', t => {
  const root = mkdtempSync(join(tmpdir(), 'plain-error-enums-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  const scripts = join(root, 'plain-core/scripts')
  const rust = join(root, 'plain-core/plain-rs/src')
  const web = join(root, 'plain-web/src/lib/api')
  for (const dir of [scripts, rust, web]) mkdirSync(dir, { recursive: true })
  const cli = join(scripts, 'gen-error-codes.mjs')
  copyFileSync(new URL('../../scripts/gen-error-codes.mjs', import.meta.url), cli)
  writeFileSync(join(rust, 'example.rs'), 'crate::feature_error! { ExampleErrorCode { TimedOut => "TIMED_OUT" } }')
  const parser = join(web, 'error-code-parser.ts')
  writeFileSync(parser, '// client-owned parser')
  execFileSync(process.execPath, [cli, '--web-only', '--write'])
  execFileSync(process.execPath, [cli, '--web-only'])
  assert.deepEqual(readdirSync(web).sort(), ['error-code-parser.ts', 'example-error-code.ts'])
  assert.equal(readFileSync(parser, 'utf8'), '// client-owned parser')
  assert.equal(readFileSync(join(web, 'example-error-code.ts'), 'utf8'), "export enum ExampleErrorCode {\n  TimedOut = 'TIMED_OUT',\n}\n")
})
