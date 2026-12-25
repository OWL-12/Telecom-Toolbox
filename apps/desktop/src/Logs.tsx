import { useEffect, useRef, useState } from 'react'
import { Evidence } from './Evidence'
import { message, workspace, type Job, type LogEvent, type LogPage, type LogQuery } from './ipc'
import './logs.css'

const levels = ['CONSOLE', 'ALERT', 'CRIT', 'ERR', 'WARNING', 'NOTICE', 'INFO', 'DEBUG']
const warnings: Record<string, string> = {
  invalid_encoding: '编码异常', limit_exceeded: '行长超限',
  invalid_time: '时间无效', unrecognized: '未识别',
}
const coverage = { scanning: '部分已读', complete: '已读完', partial: '存在解析缺口', empty: '无可识别事件' }
const defaults: LogQuery = { level: '', uuid: '', keyword: '', merge: true, gbk: false, offset_minutes: null }
let nextSession = 0

export function Logs({ caseId, job, close }: { caseId: number; job: Job; close: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [draft, setDraft] = useState(defaults)
  const [query, setQuery] = useState(defaults)
  const [page, setPage] = useState<LogPage>()
  const [index, setIndex] = useState(0)
  const [error, setError] = useState('')
  const [evidence, setEvidence] = useState<LogEvent>()
  const session = useRef<Promise<number> | null>(null)

  useEffect(() => { dialog.current?.showModal() }, [])
  useEffect(() => {
    const id = ++nextSession
    session.current = workspace.openLogs(id, caseId, job.artifact!, query).then(() => id)
    return () => { void workspace.closeLogs(id).catch(() => {}) }
  }, [caseId, job.artifact, query])

  useEffect(() => {
    let live = true
    setError('')
    setPage(undefined)
    session.current!.then(id => workspace.logPage(id, index))
      .then(value => { if (live) setPage(value) })
      .catch(reason => { if (live) setError(message(reason)) })
    return () => { live = false }
  }, [index, query])

  function apply(filters: LogQuery) {
    setDraft(filters)
    setIndex(0)
    setQuery({ ...filters })
  }

  return <dialog ref={dialog} className="logs" onCancel={close}>
    <div className="line">
      <h2>FreeSWITCH 日志 <small> / {job.name}</small></h2>
      <button onClick={close}>{!page && !error ? '取消读取' : '关闭'}</button>
    </div>
    <form onSubmit={event => { event.preventDefault(); apply(draft) }}>
      <select aria-label="日志级别" value={draft.level} onChange={e => setDraft({...draft, level: e.target.value})}>
        <option value="">全部级别</option>
        {levels.map(level => <option key={level}>{level}</option>)}
        <option value="UNKNOWN">未识别</option>
      </select>
      <input aria-label="通道 UUID" placeholder="通道 UUID 或片段" maxLength={36} value={draft.uuid}
        onChange={e => setDraft({...draft, uuid: e.target.value})} />
      <input aria-label="正文关键词" placeholder="正文关键词" maxLength={128} value={draft.keyword}
        onChange={e => setDraft({...draft, keyword: e.target.value})} />
      <button className="primary">筛选</button>
      <button type="button" onClick={() => apply(defaults)}>重置</button>
      <div className="options">
        <select aria-label="文件编码" value={draft.gbk ? 'GBK' : 'UTF-8'}
          onChange={e => setDraft({...draft, gbk: e.target.value === 'GBK'})}>
          <option>UTF-8</option><option>GBK</option>
        </select>
        <select aria-label="无时区时间的偏移" value={draft.offset_minutes ?? ''}
          onChange={e => setDraft({...draft, offset_minutes: e.target.value ? Number(e.target.value) : null})}>
          <option value="">保留未知时区</option>
          {Array.from({length: 113}, (_, i) => (i - 56) * 15).map(minutes =>
            <option key={minutes} value={minutes}>缺省 UTC{minutes < 0 ? '−' : '+'}{Math.floor(Math.abs(minutes) / 60)}:{String(Math.abs(minutes) % 60).padStart(2, '0')}</option>)}
        </select>
        <label><input type="checkbox" checked={draft.merge}
          onChange={e => setDraft({...draft, merge: e.target.checked})} />合并缩进续行</label>
      </div>
    </form>
    {error && <p role="alert">{error}</p>}
    {!error && !page && <p role="status">正在校验原件并读取日志…</p>}
    {page && <>
      <div className="summary">
        {coverage[page.coverage]} · 已扫描 {page.lines} 行 · 已识别 {page.recognized} 条 · {page.issues} 个问题
        {page.issues > 1000 && '（仅显示前 1000 条问题明细）'}
      </div>
      <section key={index} className="event-list">
        {!page.events.length && <p>本页没有匹配记录。</p>}
        {page.events.map(row => <div className="event" key={row.start}>
          <button title={`字节 [${row.start}, ${row.end})`} onClick={() => setEvidence(row)}>
            行 {row.line}{row.last_line > row.line && '–' + row.last_line}
          </button>
          <div>
            <div className="metadata">
              <b data-level={row.level}>{row.level ?? '未识别'}</b>
              <time title={row.utc_ns ? 'UTC 纳秒 ' + row.utc_ns : undefined}>{row.timestamp}
                {row.timestamp && !row.utc_ns && !row.issues.includes('invalid_time') && ' · 时区未知'}</time>
              <span>{row.location}</span>
              {row.uuid && <button title="仅查看此通道" onClick={() => apply({...query, uuid: row.uuid!})}>{row.uuid}</button>}
            </div>
            <div className="payload">{row.message}{row.shortened && '…'}</div>
            {row.issues.map(issue => <small key={issue}>{warnings[issue]}　</small>)}
          </div>
        </div>)}
      </section>
      <div className="line">
        <small>第 {index + 1} 页 · 点击行号查看原文</small>
        <div className="file-actions">
          <button disabled={index === 0} onClick={() => setIndex(index - 1)}>上一页</button>
          <button disabled={!page.more} onClick={() => setIndex(index + 1)}>下一页</button>
        </div>
      </div>
    </>}
    {evidence && <Evidence caseId={caseId} job={job} span={evidence} close={() => setEvidence(undefined)} />}
  </dialog>
}
