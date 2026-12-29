import { useEffect, useRef, useState } from 'react'
import { MediaHelp } from './Experiences'
import { Evidence } from './Evidence'
import { message, workspace, type SipFlow, type SipEvent, type AudioReview, type Job, type Mode, type Signaling, type Span, type Field } from './ipc'
import './signaling.css'

const issues: Record<string, string> = {
  invalid_start: '无法识别 SIP 起始行，请检查文件类型和报文边界。',
  invalid_header: 'SIP 头格式异常。',
  invalid_encoding: '部分文本含无效 UTF-8 字节，可查看十六进制原文。',
  header_limit: '头部超过 32 KiB 或 256 项。',
  truncated_headers: '头部不完整，缺少结束空行。',
  truncated_body: '剩余字节不足，正文被截断。',
  trailing_bytes: '声明的正文结束后还有数据，可切换连续模式查看。',
  conflicting_length: '多个 Content-Length 数值冲突，已停止分帧。',
  duplicate_length: '重复的 Content-Length 数值一致。',
  invalid_length: 'Content-Length 无效，无法确定正文边界。',
  unknown_boundary: '缺少 Content-Length。如确认文件只有一条报文，可切换为单条 SIP。',
  duplicate_type: 'Content-Type 重复，已跳过 SDP 解析。',
  encoded_body: '暂不支持该正文编码。',
  missing_body: 'SDP 正文为空。',
  invalid_sdp: 'SDP 字段缺失或格式异常。',
  invalid_media: '媒体描述不完整或端口无效。',
  sdp_limit: 'SDP 超出解析上限，部分内容未解析。',
  message_limit: '单条 SIP 报文超过 1 MiB。',
}

function Fields({rows, inspect, separator}: {
  rows: Field[]; inspect: (span: Span) => void; separator: string
}) {
  return <div className="signal-fields">
    {rows.map(field => <button key={field.span.start} onClick={() => inspect(field.span)}
      title={`查看原文字节 [${field.span.start}, ${field.span.end})`}>
      <b>{field.name}{separator}</b><span>{field.value}</span><small>原文 ↗</small>
    </button>)}
  </div>
}

function AudioSummary({review, fields, session, declaration, port, inspect}: {
  review: AudioReview; fields: Field[]; session: Field[]; declaration: Field
  port: number | null; inspect: (span: Span) => void
}) {
  function source(ref: AudioReview['connection']) {
    return ref && (ref.session ? session : fields)[ref.index]
  }
  const direction = source(review.direction_field)
  const address = source(review.connection)
  return <div className="audio-review">
    <button onClick={() => inspect(declaration.span)}>
      {port === 0 ? '音频端口为 0 · 核对拒绝或停用状态' : '音频端口 · ' + (port ?? '未知')}
    </button>
    {direction ? <button onClick={() => inspect(direction.span)}>
      {review.direction_field?.session ? '会话级' : '媒体级'} · {review.direction}
    </button> : <span>{review.direction}</span>}
    {address ? <button onClick={() => inspect(address.span)}>
      {review.connection?.session ? '会话连接' : '媒体连接'} · {address.value}
      {review.multiple_connections && '（多条，显示首条）'}
    </button> : <span>缺少连接地址</span>}
  </div>
}

let sequence = 0

export function SignalingView({caseId, job, close, showLogs, initialId = '', onMissing, showCalls}: {
  onMissing?: () => void
  showCalls?: () => void
  initialId?: string
  caseId: number; job: Job; close: () => void; showLogs: () => void
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [mode, setMode] = useState<Mode>(() => {
    if (initialId) return 'trace'
    if (/\.sdp$/i.test(job.name)) return 'sdp'
    return /\.log(?:[._-].*)?$/i.test(job.name) ? 'trace' : 'stream'
  })
  const [history, setHistory] = useState(['0'])
  const [data, setData] = useState<Signaling>()
  const [error, setError] = useState('')
  const [span, inspect] = useState<Span>()
  const [target, setTarget] = useState(initialId)
  const [flow, setFlow] = useState<SipFlow>()
  const [flowError, setFlowError] = useState('')
  const [selected, select] = useState<SipEvent>()
  const [filter, setFilter] = useState('')
  const offset = selected?.offset ?? (initialId && target ? undefined : history.at(-1)!)
  const scanning = !!target && !flow && !flowError
  const visible = flow?.events.filter(row => !filter || filter === 'T' + row.transaction || filter === 'D' + row.dialog) ?? []

  function resetFlow() {
    setTarget('')
    setFlow(undefined)
    setFlowError('')
    select(undefined)
    setFilter('')
  }

  useEffect(() => {
    if (!target) return
    const request = ++sequence
    let live = true
    workspace.sipFlow(request, caseId, job.artifact!, mode, target)
      .then(result => { if (live) {
        if (target === initialId && onMissing && !result.events.length && !result.stopped) {
          onMissing()
          return
        }
        setFlow(result)
        if (!result.events.some(row => row.start === data?.span.start)) select(result.events[0])
      } })
      .catch(reason => { if (live) setFlowError(message(reason)) })
    return () => {
      live = false
      void workspace.cancelSignaling(request).catch(() => {})
    }
  }, [target, caseId, job.artifact, mode])
  const sip = data?.sip
  const sdp = data?.sdp

  useEffect(() => { dialog.current?.showModal() }, [])
  useEffect(() => {
    if (offset === undefined) return
    const request = ++sequence
    let live = true
    setData(undefined)
    setError('')
    workspace.signaling(request, caseId, job.artifact!, mode, offset)
      .then(result => { if (live) setData(result) })
      .catch(reason => { if (live) setError(reason === 'no_sip' ? 'no_sip' : message(reason)) })
    return () => {
      live = false
      void workspace.cancelSignaling(request).catch(() => {})
    }
  }, [caseId, job.artifact, mode, offset])

  return <dialog className="signaling" ref={dialog} onCancel={event => {event.stopPropagation(); close()}}>
    <div className="line">
      <h2>SIP / SDP <small>· {job.name}</small></h2>
      <button onClick={close}>{offset !== undefined && !data && !error ? '取消读取' : '关闭'}</button>
    </div>
    <div className="line mode-bar">
      <select aria-label="报文边界" value={mode} onChange={event => {
        resetFlow()
        setHistory(['0'])
        setMode(event.target.value as Mode)
      }}>
        <option value="trace">FreeSWITCH 日志提取</option>
        <option value="stream">连续 SIP</option>
        <option value="single">单条 SIP</option>
        <option value="sdp">独立 SDP</option>
      </select>
      {(mode === 'stream' || mode === 'trace') && !target && error !== 'no_sip' && <div className="file-actions">
        <button disabled={history.length === 1} onClick={() => setHistory(history.slice(0, -1))}>上一条</button>
        <span>第 {history.length} 条</span>
        <button disabled={!data?.more} onClick={() => data && setHistory([...history, data.span.end])}>下一条</button>
      </div>}
    </div>
    {(mode === 'stream' || mode === 'trace') && (target || data) && <form className="sip-search"
      key={target || data?.span.start} onSubmit={event => {
        event.preventDefault()
        const id = String(new FormData(event.currentTarget).get('callId') ?? '').trim()
        if (id) setTarget(id)
      }}>
      <label>Call-ID<input name="callId" aria-label="追踪 Call-ID" defaultValue={target || sip?.call_id || ''}
        placeholder="输入完整 Call-ID" maxLength={512} required readOnly={!!target} /></label>
      {target ? <button type="button" key="return" onClick={resetFlow}>{scanning ? '取消扫描' : '返回逐条浏览'}</button> :
        <button key="search" className="primary">追踪 SIP 信令</button>}
    </form>}
    {scanning && <p role="status">正在当前文件中查找同一 Call-ID 的信令…</p>}
    {flowError && <p role="alert">{flowError}</p>}
    {flow && <section className="sip-flow" aria-label="SIP 信令流程">
      <div className="line">
        <small>识别到 SIP 报文 {flow.scanned} 条 · 匹配 {flow.events.length} 条 · 标识缺失或异常 {flow.skipped} 条 · 按原文顺序</small>
        <select aria-label="筛选信令" value={filter} onChange={e => {
          const value = e.target.value
          setFilter(value)
          select(flow.events.find(row => !value || value === 'T' + row.transaction || value === 'D' + row.dialog))
        }}>
          <option value="">全部报文</option>
          {[...new Set(flow.events.map(row => row.transaction))].map(t => t && <option key={'T'+t} value={'T'+t}>候选事务 T{t}</option>)}
          {[...new Set(flow.events.map(row => row.dialog))].map(d => d && <option key={'D'+d} value={'D'+d}>候选对话 D{d}</option>)}
        </select>
      </div>
      {flow.stopped && <p className="signal-warning">{flow.stopped === 'limit' ? '已达到 512 条匹配上限' :
        flow.stopped === 'message_limit' ? '报文超出解析上限' : '报文边界无法确认'}，仅展示已扫描部分。</p>}
      {!visible.length && <p>扫描范围内没有对应 Call-ID 的明文 SIP 报文，请核对日志是否包含 SIP 跟踪。</p>}
      <div className="sip-events" key={filter}>
        {visible.map(row => <button key={row.start} aria-pressed={data?.span.start === row.start}
          data-error={(row.status ?? 0) >= 400} onClick={() => select(row)}>
          <span>第 {row.ordinal} 条</span>
          <strong>{row.status ? '响应 ' + row.status : '请求 ' + row.method}</strong>
          <span>CSeq {row.cseq ?? '?'} {row.method}</span>
          <span>{row.transaction ? 'T' + row.transaction : '—'} · {row.dialog ? 'D' + row.dialog : '—'}</span>
          <span>{row.repeat_of && '重复第 ' + row.repeat_of + ' 条 '}{row.uncertain && '待核实'}</span>
        </button>)}
      </div>
      {!!visible.length && <small>T 为候选事务，D 为双方标签对应的候选对话。重复表示解析前的报文字节相同，需核对重传或重复记录。</small>}
    </section>}
    {error === 'no_sip' ? <section className="empty">
      <h2>未找到 SIP 报文</h2>
      <p>日志中未识别到明文 SIP 请求行或响应行。</p>
      <p>可用号码、UUID 或 Call-ID 查找通道日志，核对呼叫状态、音频描述和挂断原因。</p>
      <div className="file-actions">
        {showCalls && <button className="primary" onClick={showCalls}>打开通话追踪</button>}
        <button onClick={showLogs}>{initialId ? '返回通话日志' : '查看 FreeSWITCH 日志'}</button>
      </div>
    </section> : error && <p role="alert">{error}</p>}
    {offset !== undefined && !error && !data && <p role="status">{mode === 'trace' ? '正在校验原件并扫描日志中的 SIP 报文…' : '正在校验原件并读取报文…'}</p>}
    {sip?.issues.includes('invalid_start') && mode !== 'trace' &&
      <button onClick={() => { setMode('trace'); setHistory(['0']) }}>从 FreeSWITCH 日志中提取</button>}
    {data && (!target || visible.some(row => row.start === data.span.start)) && <section key={mode + offset} className="signal-content">
      {[...new Set([...(sip?.issues ?? []), ...(sdp?.issues ?? [])])].map(code =>
        <p className="signal-warning" key={code}>{issues[code] ?? code}</p>)}
      <div className="line">
        <strong>{sip?.start_line || (sip ? 'SIP' : 'SDP')}</strong>
          <button onClick={() => inspect(data.span)}>{sip && !sip.body ? '读取窗口' : '查看字节'} [{data.span.start}, {data.span.end})</button>
      </div>
      {sip && <>
        <dl>
          {Object.entries({'Call-ID': sip.call_id, CSeq: sip.cseq, 'Via branch': sip.branch,
            'From tag': sip.from_tag, 'To tag': sip.to_tag}).map(([key,value]) =>
              value && <div key={key}><dt>{key}</dt><dd>{value}</dd></div>)}
        </dl>
        <details open={!sdp}>
          <summary>SIP 头字段 · {sip.headers.length}</summary>
          <Fields rows={sip.headers} separator=":" inspect={inspect} />
        </details>
        {sip.body && sip.body.start !== sip.body.end &&
          <button onClick={() => inspect(sip.body!)}>查看正文 · {sip.content_type || '未知类型'} · {String(BigInt(sip.body.end) - BigInt(sip.body.start))} B</button>}
      </>}
      {sdp && <>
        <MediaHelp />
        <small>方向以这份 SDP 的发送方为准。实际收发需对照另一端协商结果和 RTP 证据。</small>
        <h3>SDP 会话</h3>
        <Fields rows={sdp.session} separator="=" inspect={inspect} />
        {sdp.media.map((media, i) => <section key={media.declaration.span.start}>
          <h3>媒体 {i + 1} · {media.kind}　{media.port ?? '未知端口'}　{media.protocol}</h3>
          {media.audio && <AudioSummary review={media.audio} fields={media.fields} session={sdp.session}
            declaration={media.declaration} port={media.port} inspect={inspect} />}
          <Fields rows={[media.declaration, ...media.fields]} separator="=" inspect={inspect} />
        </section>)}
      </>}
    </section>}
    {span && <Evidence job={job} caseId={caseId} span={span} close={() => inspect(undefined)} />}
  </dialog>
}
