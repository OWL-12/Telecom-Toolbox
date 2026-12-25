import { useEffect, useRef, useState } from 'react'
import { message, workspace, type Case, type Job } from './ipc'
import { Evidence } from './Evidence'
import { Logs } from './Logs'
import { SignalingView } from './SignalingView'

const states = {
  copying: '复制中', verifying: '校验中', cancelling: '取消中', failed: '失败',
  completed: '已导入', duplicate: '已复用', cancelled: '已取消',
}
const running = (job: Job) => ['copying', 'verifying', 'cancelling'].includes(job.state)
const sizeLabel = (bytes: string) => {
  const value = Number(bytes)
  if (value < 1024) return bytes + ' B'
  if (value < 1048576) return (value / 1024).toFixed(1) + ' KB'
  return (value / 1048576).toFixed(1) + ' MB'
}

function Pager({ history, rows, change }: {
  history: number[]; rows: {id: number}[]; change: (next: number[]) => void
}) {
  if (!history.length && rows.length < 100) return null
  return <nav>
    <button disabled={!history.length} onClick={() => change(history.slice(0, -1))}>上一页</button>
    <button disabled={rows.length < 100} onClick={() => change([...history, rows.at(-1)!.id])}>下一页</button>
  </nav>
}

export function App() {
  const [cases, setCases] = useState<Case[]>([])
  const [selected, setSelected] = useState<number>()
  const [archived, setArchived] = useState(false)
  const [history, setHistory] = useState<number[]>([])
  const [revision, refresh] = useState(0)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const dialog = useRef<HTMLDialogElement>(null)
  const current = cases.find(item => item.id === selected) ?? cases[0]
  const reload = () => refresh(value => value + 1)

  useEffect(() => {
    let live = true
    workspace.cases(archived, history.at(-1)).then(items => {
      if (live) setCases(items)
    }).catch(reason => { if (live) setError(message(reason)) })
    return () => { live = false }
  }, [archived, history, revision])

  async function mutate(action: () => Promise<void>) {
    setBusy(true)
    setError('')
    try {
      await action()
      reload()
    } catch (reason) {
      setError(message(reason))
    } finally {
      setBusy(false)
    }
  }

  function navigate(archive: boolean, page: number[] = []) {
    setCases([])
    setArchived(archive)
    setHistory(page)
    setSelected(undefined)
    setError('')
  }

  return <div className="workspace">
    <header>
      <span className="mark" aria-hidden="true"><i /><i /><i /><i /><i /></span>
      Telecom Toolbox
      <span className="status">离线模式</span>
    </header>
    <aside>
      <button className="primary" onClick={() => dialog.current?.showModal()}>＋　新建案例</button>
      <nav>{['我的案例', '已归档'].map((label, i) =>
        <button key={label} aria-pressed={archived === Boolean(i)} onClick={() => navigate(Boolean(i))}>{label}</button>)}</nav>
      <section className="cases">
        {cases.map(item => <button key={item.id} className="case" aria-pressed={current?.id === item.id}
          onClick={() => { setSelected(item.id); setError('') }}>
          <span className="folder" /><span>{item.title}</span><small>{item.files}</small>
        </button>)}
        {!cases.length && <p>{archived ? '暂无归档案例' : '暂无案例'}</p>}
      </section>
      <Pager history={history} rows={cases} change={page => navigate(archived, page)} />
    </aside>
    <main>
      {error && <p role="alert">{error}</p>}
      {current ? <>
        <div className="line">
          <h1>{current.title}</h1>
          <button disabled={busy} onClick={() => mutate(async () => {
            await workspace.archive(current.id, !archived)
            navigate(archived)
          })}>{archived ? '恢复案例' : '归档案例'}</button>
        </div>
        <Imports key={current.id} item={current} updated={reload} />
      </> : <div className="empty">
        <div className="papers" aria-hidden="true"><span /></div>
        <h1>{archived ? '暂无归档案例' : '创建第一个案例'}</h1>
        <p>{archived ? '归档后的案例可在这里查看和恢复。' : '按案例整理日志、信令和抓包文件，所有数据保存在本机。'}</p>
        <button className="primary" onClick={() => archived ? navigate(false) : dialog.current?.showModal()}>
          {archived ? '返回我的案例' : '创建案例'}</button>
      </div>}
    </main>
    <dialog ref={dialog}>
      <form onSubmit={event => {
        event.preventDefault()
        const form = event.currentTarget
        const title = String(new FormData(form).get('title')).trim()
        if (!title) return
        void mutate(async () => {
          const id = await workspace.create(title)
          navigate(false)
          setSelected(id)
          form.reset()
          dialog.current?.close()
        })
      }}>
        <h2>新建案例</h2>
        <label>案例名称<input name="title" required maxLength={80} pattern=".*\S.*" autoFocus placeholder="例如：呼叫建立超时" /></label>
        {error && <p role="alert">{error}</p>}
        <div className="actions"><button type="button" onClick={() => dialog.current?.close()}>取消</button>
          <button disabled={busy} className="primary">创建</button></div>
      </form>
    </dialog>
  </div>
}

function Imports({item, updated}: {item: Case; updated: () => void}) {
  const [jobs, setJobs] = useState<Job[]>([])
  const [history, setHistory] = useState<number[]>([])
  const [error, setError] = useState('')
  const [picking, setPicking] = useState(false)
  const [preview, setPreview] = useState<Job>()
  const [logs, setLogs] = useState<Job>()
  const [signaling, setSignaling] = useState<Job>()
  const active = jobs.some(running)
  const update = useRef(updated)
  update.current = updated
  useEffect(() => {
    let live = true
    let timer: ReturnType<typeof setTimeout>
    async function poll() {
      try {
        const page = await workspace.jobs(item.id, history.at(-1))
        if (!live) return
        setJobs(page)
        if (page.some(running)) timer = setTimeout(poll, 400)
        else update.current()
      } catch (reason) {
        if (live) setError(message(reason))
      }
    }
    void poll()
    return () => { live = false; clearTimeout(timer) }
  }, [history, item.id])

  async function choose() {
    setPicking(true)
    setError('')
    try {
      if (await workspace.importFile(item.id) !== null) setHistory([])
    } catch (reason) {
      setError(message(reason))
    } finally {
      setPicking(false)
    }
  }

  return <>
    <div className="line toolbar">
      <h2>导入记录 <small>· {item.files} 份独立文件</small></h2>
      {!item.archived && <button className="primary" disabled={picking || active} onClick={choose}>＋ 导入文件</button>}
    </div>
    {error && <p role="alert">{error}</p>}
    <section className="records">
      {!jobs.length && <div className="empty"><div className="papers"><span /></div>
        <h2>暂无文件</h2><p>导入时会在本机保存一份经过校验的副本。</p></div>}
      {jobs.map(job => <article key={job.id}>
        <div className="file">
          <strong>{job.name}</strong>
          <small>{sizeLabel(job.size)}　·　{new Date(job.created * 1000).toLocaleString('zh-CN')}</small>
          {running(job) && <progress value={Number(job.progress)} max={Number(job.size) || 1} />}
          {job.error && job.state !== 'cancelled' && <p role="alert">{message(job.error)}</p>}
        </div>
        <span className={job.error ? 'muted' : 'success'}>{states[job.state]}</span>
        {running(job) ? <button disabled={job.state === 'cancelling'}
          onClick={() => workspace.cancel(job.id).catch(reason => setError(message(reason)))}>取消</button> :
          job.artifact && <div className="file-actions">
            <button disabled={!!job.error} onClick={() => setPreview(job)}>预览</button>
            {!/\.pcap(ng)?$/i.test(job.name) && <>
              <button disabled={!!job.error} onClick={() => setSignaling(job)}>SIP / SDP</button>
              <button className="primary" disabled={!!job.error} onClick={() => setLogs(job)}>解析日志</button>
            </>}
          </div>}
      </article>)}
    </section>
    {!active && <Pager history={history} rows={jobs} change={setHistory} />}
    {preview && <Evidence caseId={item.id} job={preview} close={() => setPreview(undefined)} />}
    {logs && <Logs caseId={item.id} job={logs} close={() => setLogs(undefined)} />}
    {signaling && <SignalingView caseId={item.id} job={signaling} close={() => setSignaling(undefined)} />}
  </>
}
