import { useEffect, useRef, useState } from 'react'
import { Evidence } from './Evidence'
import { message, workspace, type Job, type Mode, type Signaling, type Span, type Field } from './ipc'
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

let sequence = 0

export function SignalingView({caseId, job, close}: {caseId: number; job: Job; close: () => void}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [mode, setMode] = useState<Mode>(/\.sdp$/i.test(job.name) ? 'sdp' : 'stream')
  const [history, setHistory] = useState(['0'])
  const [data, setData] = useState<Signaling>()
  const [error, setError] = useState('')
  const [span, inspect] = useState<Span>()
  const offset = history.at(-1)!
  const sip = data?.sip
  const sdp = data?.sdp

  useEffect(() => { dialog.current?.showModal() }, [])
  useEffect(() => {
    const request = ++sequence
    let live = true
    setData(undefined)
    setError('')
    workspace.signaling(request, caseId, job.artifact!, mode, offset)
      .then(result => { if (live) setData(result) })
      .catch(reason => { if (live) setError(message(reason)) })
    return () => {
      live = false
      void workspace.cancelSignaling(request).catch(() => {})
    }
  }, [caseId, job.artifact, mode, offset])

  return <dialog className="signaling" ref={dialog} onCancel={close}>
    <div className="line">
      <h2>SIP / SDP <small>· {job.name}</small></h2>
      <button onClick={close}>{!data && !error ? '取消读取' : '关闭'}</button>
    </div>
    <div className="line mode-bar">
      <select aria-label="报文边界" value={mode} onChange={event => {
        setHistory(['0'])
        setMode(event.target.value as Mode)
      }}>
        <option value="stream">连续 SIP</option>
        <option value="single">单条 SIP</option>
        <option value="sdp">独立 SDP</option>
      </select>
      {mode === 'stream' && <div className="file-actions">
        <button disabled={history.length === 1} onClick={() => setHistory(history.slice(0, -1))}>上一条</button>
        <span>第 {history.length} 条</span>
        <button disabled={!data?.more} onClick={() => data && setHistory([...history, data.span.end])}>下一条</button>
      </div>}
    </div>
    {error && <p role="alert">{error}</p>}
    {!error && !data && <p role="status">正在校验原件并读取报文…</p>}
    {data && <section key={mode + offset} className="signal-content">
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
        <h3>SDP 会话</h3>
        <Fields rows={sdp.session} separator="=" inspect={inspect} />
        {sdp.media.map((media, i) => <section key={media.declaration.span.start}>
          <h3>媒体 {i + 1} · {media.kind}　{media.port ?? '未知端口'}　{media.protocol}</h3>
          <Fields rows={[media.declaration, ...media.fields]} separator="=" inspect={inspect} />
        </section>)}
      </>}
    </section>}
    {span && <Evidence job={job} caseId={caseId} span={span} close={() => inspect(undefined)} />}
  </dialog>
}
