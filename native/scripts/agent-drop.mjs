// Starts an agent through npm's .cmd as Vestra does, kills only that shell, and lists what stays.
import { spawn, execFileSync } from 'node:child_process'
const [, , bin, ...args] = process.argv
const query = "ConvertTo-Json -Compress @(Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -ne $PID -and $_.CommandLine -match 'node_modules' -and $_.CommandLine -notmatch 'agent-drop' } | Select-Object ProcessId,ParentProcessId,Name,WorkingSetSize)"
const list = () => JSON.parse(execFileSync('powershell', ['-NoProfile', '-Command', query]).toString() || '[]')
const show = (label) => { const rows = list(); console.log(label, rows.length, 'proc', Math.round(rows.reduce((sum, row) => sum + Number(row.WorkingSetSize), 0) / 1048576), 'MiB', rows.map((row) => row.Name).join(' ')) }
const pause = (ms) => new Promise((done) => setTimeout(done, ms))
const child = spawn('cmd.exe', ['/d', '/c', bin, ...args], { stdio: ['pipe', 'pipe', 'pipe'] })
child.stderr.on('data', () => {})
const app = args.length > 0
child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: app ? { clientInfo: { name: 'vestra', title: 'Vestra', version: '0' } } : { protocolVersion: 1, clientCapabilities: {} } })}\n`)
await Promise.race([new Promise((done) => child.stdout.once('data', done)), pause(30000).then(() => console.log('no answer in 30 s'))])
await pause(1000)
show('running  ')
child.kill()
child.stdin.destroy(); child.stdout.destroy(); child.stderr.destroy()
await pause(2000); show('after 2s ')
await pause(10000); show('after 12s')
process.exit()
