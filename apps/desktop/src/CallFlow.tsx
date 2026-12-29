import { Execution } from './Execution'
import { Fragment, useEffect, useRef } from 'react'
import type { Anchor, CallEvent, CallSummary, LogEvent } from './ipc'

function clock(time?: string | null) {
  return time?.replace(/^\d{4}-\d\d-\d\d[T ]/, '') || '无时间戳'
}

function duration(ms: number) {
  if (ms < 1000) return ms + ' ms'
  const seconds = (ms % 60000) / 1000
  return (ms >= 60000 ? Math.floor(ms / 60000) + ' 分 ' : '') + seconds + ' 秒'
}

export function LegSummary({call, jump, trace, source}: {
  call: CallSummary; jump: (anchor: Anchor) => void
  trace: (id: string) => void; source: (anchor: Anchor) => void
}) {
  return <section className="leg-summary" aria-label="通道摘要">
    {call.legs.map((leg, i) => <div key={leg.uuid} data-lane={i}>
      <div className="leg-name">
        <strong>通道 {i + 1}</strong>
        <span title={leg.channel || leg.uuid}>{leg.channel || leg.uuid}</span>
        <small>{leg.closed ? '已关闭' : '关闭未知'}</small>
      </div>
      {leg.answered_ms != null && <small>应答至挂断 · {duration(leg.answered_ms)}</small>}
      {leg.hangup && <small>{leg.cause || '挂断原因未知'}</small>}
      <details><summary>通道详情</summary>
      <div className="leg-links">
        <button disabled={!leg.answer} onClick={() => leg.answer && jump(leg.answer)}>
          {leg.answer ? '应答 ' + clock(leg.answer.time) : '应答未知'}
        </button>
        <button disabled={!leg.hangup} title={leg.cause} onClick={() => leg.hangup && jump(leg.hangup)}>
          {leg.hangup ? '挂断 ' + (leg.cause || clock(leg.hangup.time)) : '挂断未知'}
        </button>
        <button disabled={!leg.warning} title="定位首条告警或错误" onClick={() => leg.warning && jump(leg.warning)}>
          告警及错误 {leg.warnings}
        </button>
      </div>
      {leg.first_hangup && <button onClick={() => source(leg.first_hangup!.anchor)}>
        首次{leg.first_hangup.label} · 行 {leg.first_hangup.anchor.line}
      </button>}
      {!!leg.stages?.length && <div className="stage-track" aria-label={'通道 ' + (i + 1) + ' 关键阶段'}>
        {leg.stages.map(({name, anchor, elapsed_ms}, index) =>
          <button key={anchor.line} data-stage={name} title={clock(anchor.time) + ' · 行 ' + anchor.line}
            onClick={() => jump(anchor)}>
            {name}
            <small>{index === 0 ? clock(anchor.time) : elapsed_ms === null ? '间隔未知' : '+' + duration(elapsed_ms)}</small>
          </button>)}
      </div>}
      {leg.sip_ids?.map(([id, anchor]) => <div className="sip-link" key={id}>
        <button onClick={() => trace(id)}>追踪 SIP</button>
        <code title={id}>{id}</code>
        <button onClick={() => source(anchor)}>来源行 {anchor.line}</button>
      </div>)}
      {leg.more_sip_ids && <small>仅列出前 4 个 Call-ID，其他标识请核对关联日志。</small>}
      <small>通道标识与时间范围</small>
        <code>{leg.uuid}</code>
        <small>{leg.first || '未知'} 至 {leg.last || '未知'}</small>
        {leg.linked_at && <small>Peer UUID 见行 {leg.linked_at}</small>}
      </details>
    </div>)}
  </section>
}

type Props = {
  call: CallSummary
  events: CallEvent[]
  page: number
  expanded: boolean
  source: (anchor: Anchor) => void
  context: () => void
  line?: number
  pick: (line: number) => void
  inspect: (row: LogEvent) => void
}

export function CallFlow({call, events, line, pick, inspect, context, expanded, page, source}: Props) {
  const current = useRef<HTMLButtonElement>(null)
  const active = events.find(([, event]) => event.line === line) ?? events[0]
  useEffect(() => {
    if (line !== undefined) current.current?.scrollIntoView?.({block: 'nearest'})
  }, [line, events])
  if (!active) return <p>本页没有关键事件，可查看全部关联日志。</p>
  const detail = expanded && call.legs.flatMap(leg => leg.execution ?? []).find(step =>
    step.anchor.line === line && step.flow_page === page && !events.some(([, row]) => row.line === line))
  const [label, selected] = active
  const lane = (row: LogEvent) => call.legs.findIndex(leg => leg.uuid === row.uuid)
  const linked = call.legs.length === 2
  return <div className="flow-layout">
    <section className="flow-chart" aria-label="按日志行序排列的通话流程" data-count={call.legs.length}>
      <div className="flow-head">
        <span>日志时间</span>
        {call.legs.map((leg, i) => <strong key={leg.uuid} data-lane={i} title={leg.channel}>通道 {i + 1}</strong>)}
      </div>
      {expanded && <div className="execution-note">计划来自 Dialplan，执行来自 EXECUTE。点击步骤查看上下文。
        {call.legs.map((leg, i) => {
          const skipped = (leg.execution_total ?? 0) - (leg.execution?.length ?? 0)
          return skipped > 0 && <span key={leg.uuid}> 通道 {i + 1} 省略 {skipped} 步，可查看完整日志。</span>
        })}
      </div>}
      {events.map(([kind, row], index) => {
        const side = lane(row)
        const chosen = !detail && selected.line === row.line
        const edge = linked && side >= 0 && kind === '呼出成功' && !call.legs[side].ambiguous
        const warning = ['ERR', 'CRIT', 'ALERT', 'WARNING'].includes(row.level ?? '')
        const marked = call.findings?.some(item => item.evidence.some(anchor => anchor.line === row.line))
        return <Fragment key={row.start}>
          {expanded && <Execution selectedLine={line} call={call} page={page} source={source}
            after={events[index - 1]?.[1].line ?? 0} before={row.line} />}
          <div className="flow-step" data-current={chosen}>
          <div className="flow-time">
            <time title={row.timestamp ?? undefined}>{clock(row.timestamp)}</time>
            <button onClick={() => inspect(row)}>行 {row.line}</button>
          </div>
          {call.legs.map((leg, i) => <div key={leg.uuid} className="rail" data-lane={i} />)}
          {edge && <div className="peer-edge" aria-label="Peer UUID 关联"><span>Peer UUID</span></div>}
          <button className="flow-node" data-lane={side} data-kind={kind.split(' · ')[0]} data-failure={/ · [456]\d\d$/.test(kind)} data-warning={warning}
            aria-pressed={chosen} ref={chosen ? current : undefined} onClick={() => pick(row.line)}
            aria-label={(side < 0 ? '正文引用' : '通道 ' + (side + 1)) + ' ' + kind + ' 行 ' + row.line}>
            {kind}{marked && <b className="diagnosis-marker"> · 诊断依据</b>}{warning && <b> {row.level}</b>}
          </button>
        </div>
        </Fragment>
      })}
      {expanded && <Execution selectedLine={line} call={call} page={page} source={source}
        after={events[events.length - 1][1].line} before={Infinity} />}
    </section>
    {detail ? <section className="flow-info">
      <h3>{detail.label}</h3>
      <button onClick={() => source(detail.anchor)}>查看前后日志 · 行 {detail.anchor.line}</button>
    </section> : <section key={selected.start} className="flow-info" aria-label="所选事件">
      <small>{selected.uuid ? '通道 ' + (lane(selected) + 1) : '正文引用'} · 第 {selected.line} 行</small>
      <h3>{label} {selected.level && <b data-level={selected.level}>{selected.level}</b>}</h3>
      <time>{selected.timestamp || '无时间戳'}</time>
      {selected.location && <code>{selected.location}</code>}
      {selected.uuid && <code>{selected.uuid}</code>}
      <div className="payload">{selected.message || '（空行）'}{selected.shortened && '…'}</div>
      {selected.issues.length > 0 && <small>解析异常，请核对原文</small>}
      <div className="file-actions">
        <button onClick={context}>查看前后日志</button>
        <button onClick={() => inspect(selected)}>查看原文 · 行 {selected.line}</button>
      </div>
    </section>}
  </div>
}
