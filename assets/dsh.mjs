// DeepSeek Harness adapter. Only the current agent's own step can see the hint.
import { execFile } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { fileURLToPath } from 'node:url'

export const name = 'skill-router'
export const inject = ['agents', 'skills', 'workingDirectory']
const binary = fileURLToPath(new URL(process.platform === 'win32' ? './skill-router.exe' : './skill-router', import.meta.url))

function route(payload, signal) {
  const input = JSON.stringify(payload)
  if (Buffer.byteLength(input) > 2_097_152) return
  // Keep credentials, model settings and the user's words out of argv and the child environment.
  const env = {}
  for (const key of ['HOME', 'USERPROFILE', 'DSH_HOME', 'DSH_AGENTS_HOME', 'SystemRoot', 'TEMP', 'TMP', 'LOCALAPPDATA', 'SKILL_ROUTER_OFFLINE']) {
    if (process.env[key] !== undefined) env[key] = process.env[key]
  }
  return new Promise(resolve => {
    const child = execFile(binary, ['--agent', 'dsh', '--hook'], {
      env, signal, windowsHide: true, timeout: 1200, maxBuffer: 8192,
    }, (error, stdout) => {
      if (error) return resolve()
      try {
        const result = JSON.parse(stdout)
        if (result && Object.getPrototypeOf(result) === Object.prototype && !Object.keys(result).length) return resolve('')
        const out = result.hookSpecificOutput
        if (out?.hookEventName === 'UserPromptSubmit' && typeof out.additionalContext === 'string') {
          return resolve(out.additionalContext)
        }
      } catch { /* Keep the native decision on malformed output. */ }
      resolve()
    })
    child.stdin.on('error', () => resolve())
    child.stdin.end(input)
  })
}

export function apply(ctx) {
  const guided = new WeakSet()
  ctx.on('agent/pre-step', async ({ agent, messages, signal }, next) => {
    // A rejected or rewritten user message must never be reintroduced by the adapter.
    const decision = await next()
    if (decision.kind !== 'enter' || signal?.aborted) return decision
    try {
      if (ctx.workingDirectory.host(agent.session) !== undefined) return decision
      if (decision.messages.some(m => m.source?.kind === 'skill-invocation')) return decision
      const ids = new Set(messages.filter(m => m.source?.kind === 'user').map(m => m.id))
      const prompt = decision.messages
        .filter(m => ids.has(m.id) && m.role === 'user' && m.source?.kind === 'user')
        .flatMap(m => m.content.filter(b => b.type === 'text').map(b => b.text)).join('\n')
      if (!prompt.trim()) return decision
      const cwd = await ctx.workingDirectory.ensure(agent, signal)
      const { skills } = await ctx.skills.snapshot({ cwd, scope: agent, signal })
      const visible_skills = skills.filter(s => s.invocation.modelInvocable && s.invocation.userInvocable).map(s => s.name)
      if (!visible_skills.length) return decision
      const hint = await route({ hook_event_name: 'UserPromptSubmit', cwd, prompt, visible_skills }, signal)
      if (signal?.aborted || typeof hint !== 'string') return decision
      const text = [guided.has(agent) ? '' : '__ROUTER_POLICY__', hint].filter(Boolean).join('\n')
      if (!text) return decision
      guided.add(agent)
      const context = {
        id: randomUUID(), role: 'user', source: { kind: 'skill-router', form: 'context' },
        content: [{ type: 'text', text }],
      }
      return { ...decision, messages: [...decision.messages, context] }
    } catch {
      return decision
    }
  })
}
