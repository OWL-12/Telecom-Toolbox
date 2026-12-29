import { MediaHelp, RelatedExperiences } from './Experiences'
import type { Anchor, CallSummary } from './ipc'

export function CallFindings({call, jump, source}: {call: CallSummary; jump: (anchor: Anchor) => void; source: (anchor: Anchor) => void}) {
  const ordered = [...(call.findings ?? [])].sort((a, b) => Number(!!b.focus) - Number(!!a.focus))
  return <section className="event-list findings" aria-label="通话诊断">
    {!call.findings?.length && <p>当前日志不足以定位异常，未触发提示也不能确认通话正常。可查看全部关联日志核对。</p>}
    {ordered.map(item => <div className="finding" key={item.leg + item.code}>
      {item.focus && <section className="focus-detail" aria-label="自动故障定位">
        <b>优先排查 · 通道 {item.leg + 1} · {item.focus.stage}</b>
        <div>{item.focus.reason}</div>
        <div className="file-actions">
          {item.focus.previous && <button onClick={() => source(item.focus!.previous!.anchor)}>
            此前{item.focus.previous.label} · 行 {item.focus.previous.anchor.line}
          </button>}
          <button onClick={() => jump(item.focus!.primary)}>关键记录 · 行 {item.focus.primary.line}</button>
        </div>
        <small>排查顺序仅供参考，前后事件不一定存在因果关系。</small>
      </section>}
      <div className="file-actions">
        <strong>通道 {item.leg + 1}</strong>
        <h3>{item.title}</h3>
        {item.evidence.map(anchor => <button key={anchor.line} onClick={() => jump(anchor)}>
          定位行 {anchor.line}
        </button>)}
      </div>
      <dl>
        <dt>日志事实</dt><dd>{item.fact}</dd>
        {item.scenarios.length > 0 && <><dt>可能原因</dt><dd>{item.scenarios.join(' ')}</dd></>}
        <dt>待补证据</dt><dd>{item.gap}</dd>
        <dt>排查建议</dt><dd>{item.steps.join(' ')}</dd>
      </dl>
      <RelatedExperiences finding={item} />
      <small>{[item.code, ...item.references].join(' · ')}</small>
    </div>)}
    <MediaHelp />
  </section>
}
