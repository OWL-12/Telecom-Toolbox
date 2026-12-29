import { useEffect, useRef } from 'react'
import type { Anchor, CallSummary } from './ipc'

export function Execution({call, page, after, before, source, selectedLine}: {
  selectedLine?: number
  call: CallSummary; page: number; after: number; before: number; source: (anchor: Anchor) => void
}) {
  const current = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    current.current?.scrollIntoView?.({block: 'nearest'})
  }, [selectedLine])
  const steps = call.legs.flatMap((leg, lane) =>
    (leg.execution ?? []).filter(step => (step.flow_page ?? 0) === page &&
      step.anchor.line > after && step.anchor.line < before).map(step => ({...step, lane}))
  ).sort((a, b) => a.anchor.line - b.anchor.line)
  return <>{steps.map(({lane, label, anchor}) =>
    <div className="flow-step execution-row" key={anchor.line}>
      <div className="flow-time">{anchor.time?.slice(11) || '时间未记录'}</div>
      {call.legs.map((leg, i) => <div key={leg.uuid} className="rail" data-lane={i} />)}
      <button ref={selectedLine === anchor.line ? current : undefined} aria-pressed={selectedLine === anchor.line} className="flow-node" data-lane={lane} onClick={() => source(anchor)}
        aria-label={['通道', lane + 1, label, '行', anchor.line, '查看上下文'].join(' ')}>
        {label} · 行 {anchor.line}
      </button>
    </div>)}</>
}

