// Run the installed adapter and binary against an in-memory Harness event. No model calls.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { pathToFileURL } from 'node:url'

const bin = resolve(process.argv[2] || 'target/debug/skill-router' + (process.platform === 'win32' ? '.exe' : ''))
const root = mkdtempSync(join(tmpdir(), "新 User's router-"))
const home = join(root, '.dsh')
const skill = join(home, 'skills', 'sundial')
const original = { ...process.env }
const install = mode => JSON.parse(execFileSync(bin, ['--agent', 'dsh', mode], { encoding: 'utf8', cwd: root }))

try {
  Object.assign(process.env, {
    HOME: root, USERPROFILE: root, DSH_HOME: home,
    DSH_AGENTS_HOME: join(root, '.agents'), SKILL_ROUTER_OFFLINE: '1',
  })
  mkdirSync(skill, { recursive: true })
  writeFileSync(join(skill, 'SKILL.md'), '---\nname: sundial\ndescription: Read sundials\n---\nPRIVATE_BODY')
  const { target } = install('--install')
  const module = join(home, 'skill-router', 'bin', 'dsh.mjs')
  const { apply } = await import(pathToFileURL(module).href)
  let beforeStep
  let remote, visible = true
  apply({
    on: (event, fn) => { assert.equal(event, 'agent/pre-step'); beforeStep = fn },
    workingDirectory: { host: () => remote, ensure: async () => root },
    skills: { snapshot: async () => ({ skills: [{ name: 'sundial', invocation: { modelInvocable: visible, userInvocable: true } }] }) },
  })
  const signal = new AbortController().signal
  const agent = { session: {} }
  const message = (text, kind = 'user') => ({ id: 'request', role: 'user', source: { kind }, content: [{ type: 'text', text }] })
  const submit = async (input, decision = { kind: 'enter', messages: [input] }) => {
    let calls = 0
    const modelSelection = Object.freeze({ provider: 'local', model: 'session-selected' })
    const result = await beforeStep({ agent, messages: [input], signal, modelSelection }, async () => {
      calls++
      return decision
    })
    assert.equal(calls, 1)
    return result
  }
  const request = message('$sundial')
  const denied = { kind: 'reject' }
  assert.equal(await submit(request, denied), denied)
  assert.equal((await submit(message('$sundial', 'tool'))).messages.length, 1)
  assert.equal((await submit(request, { kind: 'enter', messages: [] })).messages.length, 0)
  const invoked = message('installed', 'skill-invocation')
  assert.equal((await submit(request, { kind: 'enter', messages: [request, invoked] })).messages.length, 2)
  remote = { id: 'external' }
  assert.equal((await submit(request)).messages.length, 1)
  remote = undefined
  visible = false
  assert.equal((await submit(request)).messages.length, 1)
  visible = true
  const first = await submit(message('Read sundials'))
  assert.equal(first.messages.length, 2)
  assert.equal(first.messages[1].source.kind, 'skill-router')
  assert.match(first.messages[1].content[0].text, /active catalog/)
  assert.doesNotMatch(first.messages[1].content[0].text, /sundial/)
  assert.equal((await submit(message('Read sundials'))).messages.length, 1)
  const named = await submit(request)
  assert.equal(named.messages[0], request)
  assert.match(named.messages[1].content[0].text, /sundial/)
  assert.doesNotMatch(named.messages[1].content[0].text, /active catalog|PRIVATE_BODY/)
  assert.equal(install('--uninstall').removed, true)
  assert.ok(!existsSync(target) && !existsSync(module))
  assert.equal((await submit(request)).messages.length, 1)
  console.log('DSH adapter and native binary passed')
} finally {
  process.env = original
  rmSync(root, { recursive: true, force: true })
}
