import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  api, knownKeys, messageToHex,
  type AddressInfo, type BoardInfo, type Detected, type HistoryItem, type KeyStatus, type KeySummary,
  type SendResult, type SignReply, type SigningPath,
} from './api'

type LogLine = { t: string; text: string; kind: 'info' | 'raw' | 'err' }
type Page = 'portfolio' | 'send' | 'receive' | 'device'
type Op = HistoryItem & { key: number }

function useLog() {
  const [lines, setLines] = useState<LogLine[]>([])
  const push = useCallback((text: string, kind: LogLine['kind'] = 'info') => {
    const cleaned = kind === 'raw' ? text.replace(/\[console\]\s*/g, '').trim() : text
    if (!cleaned) return
    setLines((l) => [...l.slice(-300), { t: new Date().toLocaleTimeString(), text: cleaned, kind }])
  }, [])
  return { lines, push }
}

/** Runs one board operation at a time and reports progress. */
function useBusy(log: (t: string, k?: LogLine['kind']) => void) {
  const [busy, setBusy] = useState<string | null>(null)
  const run = useCallback(
    async <T,>(label: string, f: () => Promise<T>): Promise<T | undefined> => {
      setBusy(label)
      try {
        return await f()
      } catch (e) {
        log(String(e), 'err')
        return undefined
      } finally {
        setBusy(null)
      }
    },
    [log],
  )
  return { busy, run }
}

const btc = (s: number | null | undefined) => (s == null ? '–' : (s / 1e8).toFixed(8))
const sats = (s: number) => `${s.toLocaleString('en-US')} sat`
const shortAddr = (a: string) => `${a.slice(0, 10)}…${a.slice(-6)}`
const when = (t: number | null, confirmed: boolean) =>
  !confirmed ? 'Waiting for a block' : t ? new Date(t * 1000).toLocaleString('en-US', { dateStyle: 'medium', timeStyle: 'short' }) : 'Confirmed'

export default function App() {
  const { lines, push } = useLog()
  const { busy, run } = useBusy(push)
  const [page, setPage] = useState<Page>('portfolio')
  const [detected, setDetected] = useState<Detected | null>(null)
  const [info, setInfo] = useState<BoardInfo | null>(null)
  const [status, setStatus] = useState<KeyStatus | null>(null)
  const [selftest, setSelftest] = useState<boolean | null>(null)
  const [signed, setSigned] = useState<SignReply | null>(null)
  const [keys, setKeys] = useState<KeySummary[]>([])
  const [addresses, setAddresses] = useState<Record<string, AddressInfo>>({})
  const [ops, setOps] = useState<Op[]>([])
  const busyRef = useRef(busy)
  busyRef.current = busy

  const refreshAddresses = useCallback(async (list: KeySummary[]) => {
    const known = knownKeys.all()
    const next: Record<string, AddressInfo> = {}
    const all: Op[] = []
    for (const k of list) {
      const pk = known[k.fingerprint]
      if (!pk) continue
      try {
        const a = await api.address(pk)
        next[k.fingerprint] = a
        const h = await api.history(a.address)
        all.push(...h.map((x) => ({ ...x, key: k.index })))
      } catch (e) { push(`explorer: ${e}`, 'err') }
    }
    setAddresses((a) => ({ ...a, ...next }))
    all.sort((a, b) => (b.block_time ?? Infinity) - (a.block_time ?? Infinity))
    setOps(all)
  }, [push])

  const refreshStatus = useCallback(async () => {
    const r = await run('Reading the key and counter', api.status)
    if (r) {
      setStatus(r.status)
      knownKeys.remember(r.status.pubkey)
      push(r.raw, 'raw')
    }
    const k = await run('Listing keys', api.keys)
    if (k) {
      setKeys(k.keys)
      await refreshAddresses(k.keys)
    }
  }, [run, push, refreshAddresses])

  const refreshInfo = useCallback(async () => {
    const r = await run('Reading board info', api.boardInfo)
    if (r) {
      setInfo(r)
      push(`board ${r.detected.port}, Xous ${r.xous_version}, shrincs ${r.has_shrincs ? 'present' : 'missing'}`)
    }
  }, [run, push])

  useEffect(() => {
    let loadedFor: string | null = null
    const tick = async () => {
      if (busyRef.current) return
      try {
        const d = await api.detect()
        setDetected(d)
        if (d.mode === 'app' && d.port !== loadedFor) {
          loadedFor = d.port
          await refreshInfo()
          await refreshStatus()
        }
        if (d.mode !== 'app') loadedFor = null
      } catch { /* ignore */ }
    }
    tick()
    const id = setInterval(tick, 2000)
    return () => clearInterval(id)
  }, [refreshInfo, refreshStatus])

  const connected = detected?.mode === 'app'
  const accounts = keys.map((k) => ({ ...k, info: addresses[k.fingerprint] }))
  const activeAcc = accounts.find((a) => a.active)
  const total = accounts.reduce((s, a) => s + (a.info?.confirmed_sat ?? 0), 0)
  const pending = accounts.reduce((s, a) => s + (a.info?.unconfirmed_sat ?? 0), 0)
  const refreshWallet = () => refreshAddresses(keys)

  const onSelftest = async () => {
    const r = await run('Self-test on the Dabao', api.selftest)
    if (r) { setSelftest(r.pass); push(r.raw, 'raw') }
  }
  const onKeygen = async () => {
    const r = await run('Adding a key on the Dabao', api.keygen)
    if (r) { knownKeys.remember(r.pubkey); push(`new key (earlier keys kept): ${r.pubkey}`); await refreshStatus() }
  }
  const onUseKey = async (index: number) => {
    const r = await run(`Switching the Dabao to key #${index}`, () => api.useKey(index))
    if (r) { knownKeys.remember(r.pubkey); push(`key #${index} active`); await refreshStatus() }
  }
  const onFaucet = async (address: string) => {
    const txid = await run('Asking the SHRINCSnet faucet for test coins', () => api.faucet(address))
    if (txid) { push(`faucet sent coins: ${txid}`); setTimeout(refreshWallet, 4000) }
  }
  const onSend = async (to: string, amount: number | null, feerate: number) => {
    const r = await run('Signing on the Dabao', () => api.send(to, amount, feerate))
    if (r) { push(r.raw, 'raw'); push(`sent ${r.amount_sat} sat, txid ${r.txid}`); await refreshStatus(); setTimeout(refreshWallet, 3000) }
    return r
  }
  const onSignMessage = async (text: string, ctx: string, mode: SigningPath) => {
    const label = mode === 'slow' ? 'Counter committed. Pull the cable now to test (5 s)'
      : mode === 'stateless' ? 'Stateless signing (about 42 s)' : 'Signing on the Dabao'
    const hex = await messageToHex(text)
    const r = await run(label, () => api.sign(hex, ctx, mode))
    if (r) { setSigned(r); push(`signed ${r.sig_len} bytes, host verification ${r.host_verified ? 'OK' : 'FAILED'}`) }
    await refreshStatus()
  }

  return (
    <div className="shell">
      <aside className="nav">
        <div className="logo"><ChipIcon /> <span>Dabao<br /><small>SHRINCS signer</small></span></div>
        {(['portfolio', 'send', 'receive', 'device'] as Page[]).map((p) => (
          <button key={p} className={page === p ? 'on' : ''} onClick={() => setPage(p)}>
            <NavIcon name={p} />{p[0].toUpperCase() + p.slice(1)}
          </button>
        ))}
        <DeviceWidget detected={detected} status={status} busy={busy} />
      </aside>

      <main className="content">
        <header className="bar">
          <h1>{page[0].toUpperCase() + page.slice(1)}</h1>
          <div className="bar-r">
            {busy && <span className="busy"><i className="spin" />{busy}</span>}
            <span className="net">SHRINCSnet</span>
            <button className="ghost" disabled={!!busy || !connected} onClick={refreshStatus}>Sync</button>
          </div>
        </header>

        {page === 'portfolio' && (
          <Portfolio total={total} pending={pending} ops={ops} accounts={accounts} busy={!!busy || !connected}
            onUse={onUseKey} onSend={() => setPage('send')} onReceive={() => setPage('receive')} />
        )}
        {page === 'send' && (
          <SendFlow from={activeAcc} accounts={accounts} busy={!!busy} connected={connected} onSend={onSend} onDone={() => setPage('portfolio')} />
        )}
        {page === 'receive' && <ReceivePage accounts={accounts} busy={!!busy} onFaucet={onFaucet} onRefresh={refreshWallet} />}
        {page === 'device' && (
          <DevicePage detected={detected} info={info} status={status} selftest={selftest} keys={accounts} busy={!!busy || !connected}
            signed={signed} lines={lines} onSelftest={onSelftest} onInfo={refreshInfo} onKeygen={onKeygen} onUse={onUseKey} onSign={onSignMessage} />
        )}
      </main>
    </div>
  )
}

/* ---------- navigation ---------- */

function ChipIcon() {
  return (
    <svg viewBox="0 0 32 32" width="30" height="30" aria-hidden>
      <rect x="3" y="3" width="26" height="26" rx="6" fill="#111" />
      {[9, 14, 19].map((v) => <g key={v}><rect x={v} y="0.5" width="3" height="4" rx="1" fill="#111" /><rect x={v} y="27.5" width="3" height="4" rx="1" fill="#111" /></g>)}
      <rect x="9" y="9" width="14" height="14" rx="3" fill="#ffe600" />
    </svg>
  )
}

function NavIcon({ name }: { name: Page }) {
  const d: Record<Page, string> = {
    portfolio: 'M4 18V9m6 9V5m6 13v-6',
    send: 'M5 15L15 5M8 5h7v7',
    receive: 'M15 5L5 15M12 15H5V8',
    device: 'M6 4h8v12H6zM8 7h4',
  }
  return <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden><path d={d[name]} fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" /></svg>
}

function DeviceWidget({ detected, status, busy }: { detected: Detected | null; status: KeyStatus | null; busy: string | null }) {
  const st = detected?.mode === 'app' ? 'Connected' : detected?.mode === 'bootloader' ? 'Bootloader: press PROG' : 'Not connected'
  const cls = busy ? 'busy' : detected?.mode === 'app' ? 'on' : detected?.mode === 'bootloader' ? 'boot' : ''
  return (
    <div className="dev">
      <div className="dev-h"><i className={`led ${cls}`} /> <b>Dabao</b> <span>{detected?.serial ?? ''}</span></div>
      <div className="dev-s">{busy ? 'Working…' : st}</div>
      {status?.used != null && (
        <>
          <div className="mini-cells">
            {Array.from({ length: status.capacity ?? 32 }, (_, i) => <i key={i} className={i < (status.used ?? 0) ? 'used' : i === status.used ? 'next' : ''} />)}
          </div>
          <div className="dev-s">Key #{status.active_index} · {status.left} one-time keys left · counter {status.counter}</div>
        </>
      )}
    </div>
  )
}

/* ---------- portfolio ---------- */

type Account = KeySummary & { info?: AddressInfo }

function Portfolio(p: {
  total: number; pending: number; ops: Op[]; accounts: Account[]; busy: boolean
  onUse: (i: number) => void; onSend: () => void; onReceive: () => void
}) {
  return (
    <div className="page">
      <section className="panel hero">
        <div>
          <div className="lbl">Total balance</div>
          <div className="big">{btc(p.total)} <span>BTC</span></div>
          {p.pending !== 0 && <div className="pend">{p.pending > 0 ? '+' : ''}{sats(p.pending)} waiting for a block</div>}
        </div>
        <div className="row">
          <button className="primary" onClick={p.onSend}>Send</button>
          <button onClick={p.onReceive}>Receive</button>
        </div>
        <BalanceChart ops={p.ops} total={p.total + p.pending} />
      </section>

      <section className="panel">
        <h2>Accounts</h2>
        {p.accounts.length === 0 ? <Empty text="Connect the Dabao to load its keys." /> : (
          <div className="scroll">
            <table className="accts">
              <thead><tr><th>Account</th><th>Address</th><th>One-time keys left</th><th className="r">Balance</th><th /></tr></thead>
              <tbody>
                {p.accounts.map((a) => (
                  <tr key={a.index}>
                    <td><span className="coin">₿</span> SHRINCS key #{a.index}</td>
                    <td className="mono muted">{a.info ? shortAddr(a.info.address) : 'select once to see'}</td>
                    <td><span className="meter"><i style={{ width: `${(a.left / 32) * 100}%` }} /></span>{a.left}</td>
                    <td className="r strong">{a.info?.confirmed_sat != null ? `${btc(a.info.confirmed_sat)} BTC` : '–'}</td>
                    <td className="r">{a.active ? <span className="tag">On Dabao</span> : <button className="small-btn" disabled={p.busy} onClick={() => p.onUse(a.index)}>Use</button>}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section className="panel">
        <h2>Latest operations</h2>
        {p.ops.length === 0 ? <Empty text="No operations yet. Use Receive to get test coins." /> : (
          <ul className="ops">
            {p.ops.slice(0, 8).map((o) => (
              <li key={o.txid + o.key}>
                <span className={`op-i ${o.net_sat >= 0 ? 'in' : 'out'}`}>{o.net_sat >= 0 ? '↓' : '↑'}</span>
                <span><b>{o.net_sat >= 0 ? 'Received' : 'Sent'}</b><small>SHRINCS key #{o.key}</small></span>
                <span className="muted">{when(o.block_time, o.confirmed)}</span>
                <button className="mono link" title={o.explorer_url} onClick={() => navigator.clipboard.writeText(o.explorer_url)}>{o.txid.slice(0, 10)}…</button>
                <span className={`r strong ${o.net_sat >= 0 ? 'in' : ''}`}>{o.net_sat >= 0 ? '+' : '−'}{sats(Math.abs(o.net_sat))}</span>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  )
}

/** Balance over time, rebuilt backwards from the current balance and the operations. */
function BalanceChart({ ops, total }: { ops: Op[]; total: number }) {
  const pts = useMemo(() => {
    const sorted = [...ops].sort((a, b) => (b.block_time ?? Date.now() / 1000) - (a.block_time ?? Date.now() / 1000))
    let bal = total
    const out: { t: number; v: number }[] = [{ t: Date.now() / 1000, v: bal }]
    for (const o of sorted) {
      const t = o.block_time ?? Date.now() / 1000
      out.push({ t, v: bal })
      bal -= o.net_sat
      out.push({ t: t - 1, v: bal })
    }
    out.push({ t: (out[out.length - 1]?.t ?? Date.now() / 1000) - 3600, v: bal })
    return out.reverse()
  }, [ops, total])
  const W = 800, H = 120
  const t0 = pts[0].t, t1 = pts[pts.length - 1].t
  const vmax = Math.max(1, ...pts.map((p) => p.v))
  const x = (t: number) => ((t - t0) / Math.max(1, t1 - t0)) * W
  const y = (v: number) => H - 8 - (v / vmax) * (H - 20)
  const line = pts.map((p, i) => `${i ? 'L' : 'M'}${x(p.t).toFixed(1)},${y(p.v).toFixed(1)}`).join(' ')
  return (
    <svg className="chart" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-label="Balance over time">
      <path d={`${line} L${W},${H} L0,${H} Z`} className="area" />
      <path d={line} className="line" vectorEffect="non-scaling-stroke" />
    </svg>
  )
}

/* ---------- send ---------- */

const STEPS = ['Recipient', 'Amount', 'Sign on Dabao', 'Done']

function SendFlow(p: {
  from: Account | undefined; accounts: Account[]; busy: boolean; connected: boolean
  onSend: (to: string, amount: number | null, feerate: number) => Promise<SendResult | undefined>; onDone: () => void
}) {
  const [step, setStep] = useState(0)
  const [to, setTo] = useState('')
  const [amount, setAmount] = useState('')
  const [all, setAll] = useState(false)
  const [feerate, setFeerate] = useState('2')
  const [result, setResult] = useState<SendResult | null>(null)
  const [failed, setFailed] = useState(false)
  const balance = p.from?.info?.confirmed_sat ?? 0
  const pendingIn = p.from?.info?.unconfirmed_sat ?? 0
  const amountSat = all ? null : Math.round(Number(amount))
  const toOk = to.trim().startsWith('tb1') && to.trim().length > 20
  const amtOk = all || (Number.isFinite(amountSat) && (amountSat ?? 0) >= 330)
  const sign = async () => {
    setStep(2); setFailed(false)
    const r = await p.onSend(to.trim(), amountSat, Number(feerate))
    if (r) { setResult(r); setStep(3) } else setFailed(true)
  }
  if (!p.from) return <div className="page"><Empty text="Connect the Dabao to send." /></div>
  return (
    <div className="page narrow">
      <ol className="stepper">
        {STEPS.map((s, i) => <li key={s} className={i < step ? 'done' : i === step ? 'now' : ''}><i>{i < step ? '✓' : i + 1}</i>{s}</li>)}
      </ol>
      <section className="panel flow">
        {step === 0 && (
          <>
            <label>From</label>
            <div className="from">SHRINCS key #{p.from.index} · {btc(balance + pendingIn)} BTC</div>
            <label htmlFor="to">Recipient address</label>
            <input id="to" className="mono" placeholder="tb1z…" value={to} onChange={(e) => setTo(e.target.value)} />
            <div className="chips">
              {p.accounts.filter((a) => a.info && a.index !== p.from?.index).map((a) => (
                <button key={a.index} onClick={() => setTo(a.info!.address)}>SHRINCS key #{a.index}</button>
              ))}
            </div>
            <div className="foot"><button className="primary" disabled={!toOk} onClick={() => setStep(1)}>Continue</button></div>
          </>
        )}
        {step === 1 && (
          <>
            <label htmlFor="amt">Amount (sat)</label>
            <input id="amt" className="mono big-in" inputMode="numeric" disabled={all} placeholder="100000" value={all ? '' : amount} onChange={(e) => setAmount(e.target.value)} />
            <label className="check"><input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} /> Send everything (one coin, minus fee)</label>
            <label htmlFor="fee">Network fee rate (sat/vB)</label>
            <div className="fees">
              {['1', '2', '5'].map((f) => <button key={f} className={feerate === f ? 'on' : ''} onClick={() => setFeerate(f)}>{f === '1' ? 'Slow' : f === '2' ? 'Medium' : 'Fast'} · {f}</button>)}
              <input id="fee" className="mono" inputMode="decimal" value={feerate} onChange={(e) => setFeerate(e.target.value)} />
            </div>
            <dl className="sum">
              <dt>To</dt><dd className="mono">{shortAddr(to.trim())}</dd>
              <dt>Amount</dt><dd>{all ? 'everything' : amtOk ? sats(amountSat ?? 0) : '–'}</dd>
              <dt>Change</dt><dd>back to SHRINCS key #{p.from.index}</dd>
            </dl>
            <div className="foot">
              <button onClick={() => setStep(0)}>Back</button>
              <button className="primary" disabled={!amtOk || !p.connected || p.busy} onClick={sign}>Sign on Dabao</button>
            </div>
          </>
        )}
        {step === 2 && (
          <div className="signing">
            <BoardArt busy={!failed} connected={p.connected} />
            {failed ? (
              <>
                <h3 className="err">Not sent</h3>
                <p className="muted">The error is in the console on the Device page. No coins moved.</p>
                <div className="foot"><button onClick={() => setStep(1)}>Back</button></div>
              </>
            ) : (
              <>
                <h3>Signing on your Dabao</h3>
                <p className="muted">The board advances its one-way counter, signs with one SHRINCS one-time key, and checks its own
                  signature. This computer verifies it again before broadcasting.</p>
              </>
            )}
          </div>
        )}
        {step === 3 && result && (
          <div className="done">
            <div className="tick">✓</div>
            <h3>Transaction sent</h3>
            <p className="muted">Accepted by the SHRINCSnet node.</p>
            <dl className="sum">
              <dt>Amount</dt><dd>{sats(result.amount_sat)}</dd>
              {result.change_sat > 0 && <><dt>Change</dt><dd>{sats(result.change_sat)}</dd></>}
              <dt>Fee</dt><dd>{sats(result.fee_sat)}</dd>
              <dt>Signed with</dt><dd>one-time key {result.leaf}, counter {result.counter_before} → {result.counter_after}, {result.signature_len} B in {result.sign_ms} ms</dd>
              <dt>Transaction</dt><dd className="mono">{result.txid}</dd>
            </dl>
            <div className="foot">
              <button onClick={() => navigator.clipboard.writeText(result.explorer_url)}>Copy explorer link</button>
              <button className="primary" onClick={p.onDone}>Done</button>
            </div>
          </div>
        )}
      </section>
    </div>
  )
}

/* ---------- receive ---------- */

function ReceivePage(p: { accounts: Account[]; busy: boolean; onFaucet: (a: string) => void; onRefresh: () => void }) {
  const withAddr = p.accounts.filter((a) => a.info)
  const [sel, setSel] = useState<number | null>(null)
  const acc = withAddr.find((a) => a.index === sel) ?? withAddr.find((a) => a.active) ?? withAddr[0]
  const [svg, setSvg] = useState('')
  useEffect(() => { if (acc?.info) api.qr(acc.info.address).then(setSvg).catch(() => setSvg('')) }, [acc?.info?.address])
  if (!acc?.info) return <div className="page"><Empty text="Connect the Dabao to see your receiving address." /></div>
  return (
    <div className="page narrow">
      <section className="panel">
        <label htmlFor="acc">Account to credit</label>
        <select id="acc" value={acc.index} onChange={(e) => setSel(Number(e.target.value))}>
          {withAddr.map((a) => <option key={a.index} value={a.index}>SHRINCS key #{a.index}{a.active ? ' (on Dabao)' : ''}</option>)}
        </select>
        <div className="recv">
          <div className="qr" dangerouslySetInnerHTML={{ __html: svg }} />
          <div>
            <div className="lbl">Address</div>
            <div className="addr">{acc.info.address}</div>
            <p className="muted small">A P2MR output (BIP 360) locked by <code>&lt;key #{acc.index}&gt; OP_CHECKSHRINCS</code>. Only this Dabao can spend it.
              The Dabao has no screen, so compare the address here with the one shown in your sending wallet.</p>
            <div className="row">
              <button className="primary" onClick={() => navigator.clipboard.writeText(acc.info!.address)}>Copy address</button>
              <button disabled={p.busy} onClick={() => p.onFaucet(acc.info!.address)}>Get test coins</button>
              <button disabled={p.busy} onClick={p.onRefresh}>Refresh</button>
            </div>
          </div>
        </div>
      </section>
    </div>
  )
}

/* ---------- device ---------- */

function DevicePage(p: {
  detected: Detected | null; info: BoardInfo | null; status: KeyStatus | null; selftest: boolean | null; keys: Account[]; busy: boolean
  signed: SignReply | null; lines: LogLine[]
  onSelftest: () => void; onInfo: () => void; onKeygen: () => void; onUse: (i: number) => void
  onSign: (text: string, ctx: string, mode: SigningPath) => void
}) {
  const [armed, setArmed] = useState(false)
  useEffect(() => { if (!armed) return; const id = setTimeout(() => setArmed(false), 4000); return () => clearTimeout(id) }, [armed])
  const s = p.status
  return (
    <div className="page">
      <section className="panel devhero">
        <BoardArt busy={false} connected={p.detected?.mode === 'app'} />
        <dl>
          <dt>Firmware</dt><dd className="mono">{p.info?.xous_version ?? '–'}</dd>
          <dt>Port</dt><dd className="mono">{p.detected?.port ?? '–'}</dd>
          <dt>SHRINCS</dt><dd>{p.info ? (p.info.has_shrincs ? 'BIP 363, spec v0.2.0' : 'missing: flash the SHRINCS build') : '–'}</dd>
          <dt>Self-test</dt><dd>{p.selftest == null ? 'not run' : p.selftest ? <span className="ok">matches the reference</span> : <span className="err">failed</span>}</dd>
          <dt>Counter</dt><dd>{s?.mode || '–'}{s?.counter != null ? `, value ${s.counter}` : ''}</dd>
          <dt>Active key</dt><dd>{s?.active_index != null ? `#${s.active_index} of ${s.key_count}` : '–'}</dd>
        </dl>
        <div className="row">
          <button disabled={p.busy} onClick={p.onSelftest}>Run self-test</button>
          <button disabled={p.busy} onClick={p.onInfo}>Read info</button>
          <button disabled={p.busy} onClick={() => { if (armed) { setArmed(false); p.onKeygen() } else setArmed(true) }}>{armed ? 'Click again to add a key' : 'Add a key'}</button>
        </div>
      </section>
      <SignCard busy={p.busy || !s?.pubkey} result={p.signed} onSign={p.onSign} />
      <section className="panel">
        <h2>Console</h2>
        <Console lines={p.lines} />
      </section>
    </div>
  )
}

function SignCard(p: { busy: boolean; result: SignReply | null; onSign: (text: string, ctx: string, mode: SigningPath) => void }) {
  const [text, setText] = useState('hello from open silicon')
  const [ctx, setCtx] = useState('bitcoin/tapscript')
  const [mode, setMode] = useState<SigningPath>('stateful')
  const r = p.result
  return (
    <section className="panel">
      <h2>Sign a message</h2>
      <div className="three">
        <div><label htmlFor="msg">Message (text is hashed; 0x… is raw hex)</label><input id="msg" className="mono" value={text} onChange={(e) => setText(e.target.value)} /></div>
        <div><label htmlFor="ctx">Context</label><input id="ctx" className="mono" value={ctx} onChange={(e) => setCtx(e.target.value)} /></div>
        <div><label htmlFor="path">Signing path</label>
          <select id="path" value={mode} onChange={(e) => setMode(e.target.value as SigningPath)}>
            <option value="stateful">Stateful, one-time key</option>
            <option value="slow">Stateful, 5 s pause (pulled-cable demo)</option>
            <option value="stateless">Stateless, no counter</option>
          </select>
        </div>
      </div>
      <div className="row" style={{ marginTop: 12 }}><button className="primary" disabled={p.busy} onClick={() => p.onSign(text, ctx.trim(), mode)}>Sign on Dabao</button></div>
      {r && (
        <div className="sigres">
          <span className="ok">✓ Verified on the Dabao</span>
          <span className={r.host_verified ? 'ok' : 'err'}>{r.host_verified ? '✓ Verified on this computer' : 'Host verification failed'}</span>
          <span>{r.info.stateless ? `stateless, ${r.sig_len} B` : `one-time key ${r.info.leaf}, ${r.sig_len} B, counter ${r.info.counter_before} → ${r.info.counter_after}`} · {r.info.sign_ms} ms</span>
          <button className="small-btn" onClick={() => navigator.clipboard.writeText(r.signature)}>Copy signature</button>
        </div>
      )}
    </section>
  )
}

function Console({ lines }: { lines: LogLine[] }) {
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => { ref.current?.scrollTo(0, ref.current.scrollHeight) }, [lines])
  return (
    <div className="log" ref={ref}>
      {lines.map((l, i) => <div key={i} className={l.kind}>[{l.t}] {l.text.length > 1600 ? l.text.slice(0, 1600) + ' …' : l.text}</div>)}
    </div>
  )
}

/** The Dabao, laid out from its KiCad positions (baochip/dabao, production/positions.csv): USB-C at one end,
 *  PROG (SW2) next to it, the Baochip-1x in the middle rotated 45° with the 48 MHz crystal beside it, two
 *  regulators, RESET (SW1) at the far end, 20 castellated I/O pads. The board has no LED, so activity is shown
 *  as an outline around the chip (yellow when connected, pulsing while it works). */
function BoardArt({ connected, busy }: { connected: boolean; busy: boolean }) {
  const pins = Array.from({ length: 10 }, (_, i) => 100 + i * 30)
  const ring = busy ? 'b-ring busy' : connected ? 'b-ring on' : 'b-ring'
  return (
    <svg className="board" viewBox="0 0 460 250" role="img" aria-label="Dabao board">
      <rect x="40" y="66" width="388" height="160" rx="14" className="b-shadow" />
      <rect x="30" y="52" width="388" height="160" rx="14" className="b-pcb" />
      {pins.map((x) => (
        <g key={x}>
          <circle cx={x} cy="60" r="6" className="b-pad" /><circle cx={x} cy="60" r="2.6" className="b-hole" />
          <circle cx={x} cy="204" r="6" className="b-pad" /><circle cx={x} cy="204" r="2.6" className="b-hole" />
        </g>
      ))}
      {/* USB-C (J1) */}
      <rect x="8" y="110" width="52" height="44" rx="10" className="b-usb" />
      <rect x="16" y="122" width="34" height="20" rx="8" className="b-usb-in" />
      {/* PROG (SW2), next to the USB connector */}
      <rect x="104" y="80" width="26" height="34" rx="4" className="b-btn-base" />
      <circle cx="117" cy="97" r="8" className="b-btn" />
      <text x="117" y="134" className="b-silk mid">PROG</text>
      {/* USB switch and regulator near the connector (U5, U6) */}
      <rect x="96" y="160" width="16" height="12" rx="2" className="b-part" />
      <rect x="122" y="158" width="12" height="18" rx="2" className="b-part" />
      {/* Baochip-1x (U1), rotated 45° */}
      <g transform="rotate(45 222 132)">
        <rect x="187" y="97" width="70" height="70" rx="12" className={ring} />
        <rect x="193" y="103" width="58" height="58" rx="6" className="b-chip" />
      </g>
      <text x="222" y="136" className="b-chip-t">BAO1X</text>
      {/* 48 MHz crystal (Y2) beside the chip, regulator (U4) after it */}
      <rect x="208" y="62" width="28" height="11" rx="3" className="b-xtal" />
      <rect x="286" y="84" width="18" height="12" rx="2" className="b-part" />
      {/* RESET (SW1), at the far end */}
      <rect x="356" y="118" width="34" height="28" rx="4" className="b-btn-base" />
      <circle cx="373" cy="132" r="8" className="b-btn" />
      <text x="373" y="166" className="b-silk mid">RESET</text>
      <text x="300" y="186" className="b-silk big">dabao</text>
    </svg>
  )
}

function Empty({ text }: { text: string }) {
  return <div className="empty">{text}</div>
}
