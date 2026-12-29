import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { SignalingView } from './SignalingView'
import { Evidence } from './Evidence'
import { CallFlow, LegSummary } from './CallFlow'
import { CallFindings } from './CallFindings'
import { message, workspace, type Anchor, type CallEvent, type CallList, type CallQuery, type CallSummary, type Job, type LogEvent } from './ipc'
import { CallReport } from './CallReport'
import { HealthView } from './HealthView'
import './calls.css'

let sequence = 0

const issueLabels: Record<string, string> = {
  USER_BUSY: '用户忙', timeout: '呼叫超时线索', MEDIA_TIMEOUT: '媒体超时', bridge: '出现桥接失败',
  NO_ANSWER: '无人接听', NO_USER_RESPONSE: '用户无响应', RECOVERY_ON_TIMER_EXPIRE: '计时器到期',
  status_408: '通道状态 408', ORIGINATOR_CANCEL: '发起方取消', warning: '通道告警或错误',
  non_normal: '已知原因且非 NORMAL_CLEARING', unknown: '挂断原因未识别',
}

function title(call: CallSummary) {
  const route = call.legs.find(leg => leg.target)
  return route ? route.caller + ' → ' + route.target : call.legs.map(leg => leg.channel || leg.uuid).join(' ↔ ')
}

function Pages({page, total, size, change}: {page: number; total: number; size: number; change: (i: number) => void}) {
  return <div className="line">
    <small>第 {page + 1} / {Math.max(1, Math.ceil(total / size))} 页</small>
    <div className="file-actions">
      <button disabled={!page} onClick={() => change(page - 1)}>上一页</button>
      <button disabled={(page + 1) * size >= total} onClick={() => change(page + 1)}>下一页</button>
    </div>
  </div>
}

export function Calls({caseId, job, close, logs, initialHealth = false}: {initialHealth?: boolean; caseId: number; job: Job; close: () => void; logs: (phone: string) => void}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [id] = useState(() => ++sequence)
  const [overview, setOverview] = useState(initialHealth)
  const [report, setReport] = useState(false)
  const [input, setInput] = useState('')
  const [date, setDate] = useState('')
  const [until, setUntil] = useState('')
  const [minute, setMinute] = useState('')
  const [search, setSearch] = useState<{query: CallQuery; page: number}>({query: {number: '', minute: ''}, page: 0})
  const [list, setList] = useState<CallList>()
  const [call, select] = useState<CallSummary>()
  const priority = call?.findings?.find(item => item.focus)
  const [keys, setKeys] = useState(true)
  const [sipId, trace] = useState('')
  const [logFallback, setLogFallback] = useState('')
  function showSignalLog() {
    const origin = call?.legs.flatMap(leg => leg.sip_ids ?? []).find(([value]) => value === sipId)
    setLogFallback(sipId)
    trace('')
    setPanel('events')
    setKeys(true)
    setPage(origin?.[2] ?? 0)
    pick(origin?.[1].line)
  }
  const [panel, setPanel] = useState<'events' | 'diagnosis'>('events')
  const [expanded, setExpanded] = useState(false)
  const [line, pick] = useState<number>()
  const [page, setPage] = useState(0)
  const [events, setEvents] = useState<CallEvent[]>()
  const listView = useRef<HTMLElement>(null)
  const listOffset = useRef(0)
  const highlighted = useRef<HTMLDivElement>(null)
  const [error, setError] = useState('')
  const [span, inspect] = useState<Pick<LogEvent, 'start' | 'end'>>()
  const phone = /^\+?\d{1,32}$/.test(search.query.number) ? search.query.number.replace(/^\+/, '') : ''

  useEffect(() => {
    if (!call && listView.current) listView.current.scrollTop = listOffset.current
  }, [call, list])

  useEffect(() => {
    if (!keys && panel === 'events' && line !== undefined) {
      highlighted.current?.scrollIntoView?.({block: 'center'})
    }
  }, [events, keys, panel, line])

  function applyIssue(issue: string) {
    setSearch({query: {number: input.trim(), minute, date, until, ...(issue && {issue})}, page: 0})
  }

  function clearTime(number: string, issue?: string) {
    setDate('')
    setMinute('')
    setUntil('')
    setInput(number)
    setSearch({query: {number, minute: '', ...(issue && {issue})}, page: 0})
  }

  function switchView(flow: boolean, target?: CallEvent) {
    setPanel('events')
    if (flow === keys) return
    if (flow && !target && line !== undefined) {
      const step = call?.legs.flatMap(leg => leg.execution ?? []).find(item => item.anchor.line === line)
      if (step && !events?.some(([, row, pages]) => row.line === line && pages)) {
        setPage(step.flow_page ?? 0)
        setKeys(true)
        setExpanded(true)
        return
      }
    }
    const active = target ?? events?.find(([, row]) => row.line === line) ?? events?.find(event => event[2])
    pick(active?.[1].line)
    setPage(active?.[2]?.[flow ? 1 : 0] ?? 0)
    setKeys(flow)
  }

  function jump(anchor: Anchor, flow = true) {
    setPanel('events')
    pick(anchor.line)
    setKeys(flow)
    setPage(anchor.page)
  }

  useEffect(() => {
    dialog.current?.showModal()
    return () => { void workspace.closeCalls(id).catch(() => {}) }
  }, [id])
  useEffect(() => {
    let live = true
    listOffset.current = 0
    setList(undefined)
    setError('')
    workspace.callList(id, caseId, job.artifact!, search.query, search.page)
      .then(data => { if (live) setList(data) })
      .catch(err => { if (live) setError(message(err)) })
    return () => { live = false }
  }, [caseId, job.artifact, id, search])

  useEffect(() => {
    setError('')
    setEvents(undefined)
    if (!call) return
    let live = true
    workspace.callEvents(id, call.id, keys, page)
      .then(data => { if (live) setEvents(data) })
      .catch(err => { if (live) setError(message(err)) })
    return () => { live = false }
  }, [call, id, keys, page])

  return <dialog className="logs calls" ref={dialog} onCancel={close}>
    <div className="line">
      {call && <button onClick={() => select(undefined)}>返回列表</button>}
      <h2>{call ? title(call) : overview ? '健康分析' : '通话追踪'} <small> / {job.name}</small></h2>
      {!call && <button onClick={() => setOverview(!overview)}>{overview ? '查看通话列表' : '健康分析'}</button>}
      <button onClick={close}>{!list && !error ? '取消扫描' : '关闭'}</button>
    </div>
    {error && <p role="alert">{error}</p>}
    {!call ? <>
      {!overview && <form autoComplete="off" onSubmit={e => {e.preventDefault(); applyIssue(search.query.issue ?? '')}}>
        <input aria-label="查询通话" placeholder="号码、完整 UUID 或 Call-ID" maxLength={256}
          value={input} onChange={e => setInput(e.target.value)} />
        <label>报障日期<input type="date" value={date} onChange={e => setDate(e.target.value)} /></label>
        <label>报障时间<input type="time" value={minute} onChange={e => setMinute(e.target.value)} /></label>
        <label>{until && minute && until < minute ? '至次日' : '至'}<input aria-label="结束时间" type="time" value={until} onChange={e => setUntil(e.target.value)} /></label>
        <select aria-label="异常类型" value={search.query.issue ?? ''} onChange={e => applyIssue(e.target.value)}>
          <option value="">全部类型</option>
          {Object.entries(issueLabels).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
          {Array.from(new Set([...(list?.health.causes ?? []).map(c => c.label), search.query.issue]))
            .filter(key => key && key !== '原因未识别' && !issueLabels[key])
            .map(key => <option key={key} value={key}>{key}</option>)}
        </select>
        <button className="primary" disabled={!list && !error}>查询通话</button>
        <button type="button" disabled={!list} onClick={() => clearTime('')}>全部</button>
        <button type="button" onClick={() => logs(phone)}>{phone ? '在文件日志中查此号码' : '查看文件日志'}</button>
        <small>{search.query.issue ? <>
          {search.query.issue === 'timeout' && '呼叫超时线索包含 NO_ANSWER、NO_USER_RESPONSE、RECOVERY_ON_TIMER_EXPIRE 和通道状态 408。'}
          同组任一通道匹配即列出，原因取各通道末次挂断。时间按通道活动范围筛选，命中不代表整通失败。
        </> : '按日志原时间筛选 · 只填日期查全天，只填开始时间查该分钟 · 号码直接匹配优先，同类按时间从新到旧'}</small>
      </form>}
      {!list && !error && <p role="status">{search.query.rebuild ? '正在重新扫描日志并重建索引…' : '正在校验原件并读取本地索引，首次使用时将自动构建…'}</p>}
      {(list || error) && <div className="line">
        {list ? <small>{list.cache === 'reused' ? '已复用本地索引' : list.cache === 'memory' ? '索引写入失败，仅本次可用' : '已建立本地索引'} · {overview ? '全文件' : '共 ' + list.total + ' 组候选通话'} · 文件中 {list.skipped} 条记录未关联 · 解析异常 {list.issues} 项</small> : <small>可尝试从原件重新建立本地索引</small>}
        <button onClick={() => setSearch({query: {...search.query, rebuild: true}, page: 0})}>重建索引</button>
      </div>}
      {list && overview && <HealthView data={list.health} inspect={inspect} filter={query => {
        setInput(query.number)
        setDate(query.date ?? '')
        setMinute(query.minute)
        setUntil(query.until ?? '')
        setOverview(false)
        setSearch({query, page: 0})
      }} />}
      {list && !overview && <>
        <section className="event-list" ref={listView}>
          {!list.total && <p>没有匹配的通道。{phone && '可在文件日志中查找此号码，包括未关联通道的记录。'}
            {(search.query.minute || search.query.date || search.query.until) && <button onClick={() => clearTime(search.query.number, search.query.issue)}>清除时间限制</button>}
          </p>}
          {list.items.map(item => <button key={item.id} className="call-row" onClick={() => {
            listOffset.current = listView.current?.scrollTop ?? 0
            setPanel('events')
            setExpanded(false)
            const anchor = item.issue_hit?.anchor ?? item.body_hit
            pick(anchor?.line)
            setKeys(!!item.issue_hit || (!item.body_hit && item.keys > 0))
            setPage(anchor?.page ?? 0)
            setLogFallback('')
            select(item)
          }}>
            <span><strong>{title(item)}</strong><small>{item.legs.map(leg => leg.first || '时间未知').join(' / ')} · {item.legs.length} 个通道 · {item.count} 条记录</small></span>
            <span>{item.legs.map(leg => leg.cause || '挂断原因未知').join(' / ')}
              <small>{item.legs.some(l => l.ambiguous) ? '关联待核实' : item.legs.some(l => l.answered) ? '有应答记录' : '未识别到应答'}</small>
            </span>
            <b>{item.issue_hit ? <span className="issue-hit">
              通道 {item.issue_hit.leg + 1} · {item.issue_hit.label} · 行 {item.issue_hit.anchor.line} ›
              {item.issue_hit.later_success && <small>同通道后续有桥接成功记录</small>}
            </span> : item.body_hit ? '正文命中 · 行 ' + item.body_hit.line : '查看过程 ›'}{item.findings?.length ? <small>诊断提示 {item.findings.length}</small> : null}</b>
          </button>)}
        </section>
        <Pages page={search.page} total={list.total} size={25} change={page => setSearch({query: {...search.query, rebuild: false}, page})} />
      </>}
    </> : <>
      {logFallback && <div className="signal-context" role="status">
        <div><strong>正在查看 FreeSWITCH 通道日志</strong> · 未匹配到该 Call-ID 的明文报文
          <small>当前通话各通道的事件按原文排列，状态码来自日志。点击节点查看对应记录。</small>
          <code>{logFallback}</code>
        </div>
        <button onClick={() => setLogFallback('')}>收起提示</button>
      </div>}
      <LegSummary call={call} jump={jump} trace={trace} source={anchor => jump(anchor, false)} />
      <div className="file-actions timeline-tools">
        {keys ? <>
          <strong>通话时间线</strong>
          <label><input type="checkbox" checked={expanded} onChange={e => setExpanded(e.target.checked)} />展开执行细节</label>
          <button onClick={() => switchView(false)}>完整日志 · {call.count}</button>
        </> : call.keys > 0 && <button onClick={() => switchView(true)}>返回时间线</button>}
        <small>{call.legs.some(l => l.ambiguous) ? '通道关联待核实' :
          call.legs.length > 1 ? 'Peer UUID 关联 · 原文行序' : '单通道 · 原文行序'}</small>
        {(!priority || panel === 'diagnosis') && <button aria-expanded={panel === 'diagnosis'} onClick={() => setPanel(panel === 'diagnosis' ? 'events' : 'diagnosis')}>
          {panel === 'diagnosis' ? '收起诊断' : '诊断提示 · ' + (call.findings?.length ?? 0)}
        </button>}
        <button onClick={() => setReport(true)}>诊断报告</button>
      </div>
      {panel !== 'diagnosis' && priority?.focus && <button className="focus-link" onClick={() => setPanel('diagnosis')}>
        <strong>优先排查 · 通道 {priority.leg + 1}</strong>
        <span>{priority.focus.stage} · 行 {priority.focus.primary.line}</span>
        <span>诊断提示 · {call.findings?.length}</span>
        <span>查看依据与经验 ›</span>
      </button>}
      <div className="timeline-body" data-diagnosis={panel === 'diagnosis'}>
      {keys && events ? <CallFlow key={page} call={call} events={events} line={line}
        page={page} expanded={expanded} source={anchor => jump(anchor, false)}
        pick={next => {setPanel('events'); pick(next)}} inspect={inspect} context={() => switchView(false)} /> :
      <section className="event-list" key={String(keys) + page}>
        {!events && !error && <p role="status">正在读取通话记录…</p>}
        {events?.length === 0 && <p>未识别到关键事件，可切换到全部关联日志。</p>}
        {events?.map(([kind, row, pages]) => <div className="event" key={row.start}
          ref={row.line === line ? highlighted : undefined} aria-current={row.line === line}>
          <button onClick={() => inspect(row)}>行 {row.line}</button>
          <div className="call-entry">
            <div className="metadata">
              <strong>{kind}</strong>
              <span>{row.uuid ? '通道 ' + (call.legs.findIndex(l => l.uuid === row.uuid) + 1) : '正文引用'}</span>
              <time>{row.timestamp || '无时间戳'}</time>
              {row.level && <b data-level={row.level}>{row.level}</b>}{row.location}
              {pages && <button onClick={() => switchView(true, [kind, row, pages])}>在流程图中定位</button>}
            </div>
            <div className="payload">{phone ? row.message.split(/([0-9]+)/).map((part, i) =>
              part === phone ? <mark key={i}>{part}</mark> : part) : row.message}{row.shortened && '…（点击行号查看全文）'}</div>
            {row.issues.length > 0 && <small>此记录有解析异常，请核对原文</small>}
          </div>
        </div>)}
      </section>}
      {panel === 'diagnosis' && <CallFindings call={call} jump={jump} source={anchor => jump(anchor, false)} />}
      </div>
      {panel === 'events' && <Pages page={page} total={keys ? call.keys : call.count} size={50} change={next => {pick(undefined); setPage(next)}} />}
    </>}
    {report && call && createPortal(<CallReport id={id} call={call.id} close={() => setReport(false)} />, document.body)}
    {sipId && createPortal(<SignalingView job={job} caseId={caseId} initialId={sipId}
      close={() => trace('')} showLogs={showSignalLog} onMissing={showSignalLog} />, document.body)}
    {span && <Evidence caseId={caseId} job={job} span={span} close={() => inspect(undefined)} />}
  </dialog>
}
