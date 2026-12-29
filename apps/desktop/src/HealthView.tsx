import { useState } from 'react'
import { RelatedExperiences } from './Experiences'
import type { CallQuery, Health, HealthBucket, SystemIssue } from './ipc'
import './health.css'

type Actions = {inspect: (item: Pick<HealthBucket, 'start' | 'end'>) => void; filter: (query: CallQuery) => void}

function Ranking({title, items, hint, period, causes, inspect, filter}: Actions & {
  title: string; items: HealthBucket[]; hint: string; period?: boolean; causes?: boolean
}) {
  return <section className="health-chart" aria-label={title}>
    <h3>{title}</h3><small>{hint}</small>
    {!items.length && <div className="health-empty">未识别到相关记录</div>}
    {items.map(item => {
      const minute = item.label.slice(11)
      const until = minute.slice(0, 3) + String(Number(minute.slice(3)) + 4).padStart(2, '0')
      return <div className="health-row" key={item.label}>
        <button className="health-bar" onClick={() => inspect(item)} title={'查看样例原文 · 行 ' + item.line}>
          <span>{period ? item.label + '–' + until : item.label}</span><b>{item.count.toLocaleString()}</b>
          <i aria-hidden="true" style={{width: (100 * item.count / items[0].count) + '%'}} />
        </button>
        <button className="health-source" onClick={() => inspect(item)}>行 {item.line}</button>
        {period ? <button onClick={() => filter({number:'', date:item.label.slice(0,10), minute, until})}>时段通话</button>
          : causes ? <button aria-label={'筛选全部通话 ' + item.label}
            onClick={() => filter({number:'',minute:'',issue:item.label === '原因未识别' ? 'unknown' : item.label})}>同类通话</button>
          : item.uuid && <button onClick={() => filter({number:item.uuid!,minute:''})}>样例通话</button>}
      </div>
    })}
  </section>
}

function SystemPanel({items, inspect, filter}: Actions & {items: SystemIssue[]}) {
  const [selected, select] = useState(0)
  const issue = items[selected] ?? items[0]
  if (!issue) return <div className="health-info" role="status">
    当前规则未识别到系统异常。规则需匹配源码位置和日志特征，仍可在文件概览查看其他错误和告警。
  </div>
  return <div className="system-panel">
    <div className="system-types" role="group" aria-label="系统异常类别">
      {items.map((item, i) => <button key={item.code} aria-pressed={item === issue} onClick={() => select(i)}>
        {item.title}<b>{item.count.toLocaleString()} 条</b>
      </button>)}
    </div>
    <section className="system-detail" key={issue.code}>
      <h3>{issue.title}</h3>
      <dl>
        <dt>日志事实</dt><dd>{issue.fact}</dd>
        <dt>待补证据</dt><dd>{issue.gap}</dd>
        <dt>排查建议</dt><dd>{issue.step}</dd>
      </dl>
      <strong>原文证据 · {issue.count.toLocaleString()} 条记录</strong>
      <div className="health-info">按原文顺序排列。重试可能产生多条记录，条数不等于故障次数。</div>
      {issue.samples.map((sample, i) => <div key={sample.line}>
        {i === 3 && issue.count > 6 && <div className="sample-gap">中间省略 {issue.count - 6} 条记录</div>}
        <div className="system-sample">
          <button onClick={() => inspect(sample)} aria-label={'查看系统异常原文 行 ' + sample.line}>
            <b>{sample.level}</b><time>{sample.time ?? '时间未知'}</time>
            <span>{sample.location}</span><span>行 {sample.line} ›</span>
          </button>
          {sample.uuid && <button onClick={() => filter({number:sample.uuid!, minute:''})}>关联通话</button>}
        </div>
      </div>)}
      <RelatedExperiences finding={{topic:issue.title, title:issue.title}} />
      <small>本地规则 · {issue.code}</small>
    </section>
  </div>
}

export function HealthView({data, ...actions}: Actions & {data: Health}) {
  const [system, showSystem] = useState(false)
  const total = data.system.reduce((sum, item) => sum + item.count, 0)
  const metrics = [
    ['候选通话组', data.groups], ['有应答记录的组', data.answered], ['有桥接失败的组', data.bridge_failed],
    ['有挂断记录的通道', data.hangups], ['错误记录', data.errors], ['告警记录', data.warnings],
  ] as const
  return <section className="event-list health-view" aria-label="全文件健康分析">
    <div className="health-stats">
      {metrics.map(([label, value]) => <div key={label}><span>{label}</span><strong>{value.toLocaleString()}</strong></div>)}
    </div>
    <div className="file-actions health-tabs">
      <button aria-pressed={!system} onClick={() => showSystem(false)}>文件概览</button>
      <button aria-pressed={system} onClick={() => showSystem(true)}>系统异常 · {data.system.length} 类 · {total.toLocaleString()} 条</button>
    </div>
    {system ? <SystemPanel items={data.system} {...actions} /> : <>
    <div className="health-shortcuts">
      <strong>批量筛选</strong>
      {Object.entries({USER_BUSY:'用户忙', timeout:'呼叫超时线索', MEDIA_TIMEOUT:'媒体超时', bridge:'桥接失败'}).map(([issue,label]) =>
        <button key={issue} onClick={() => actions.filter({number:'', minute:'', issue})}>{label}</button>)}
    </div>
    <div className="health-info">
      全文件共 {data.records.toLocaleString()} 条记录，识别 {data.recognized.toLocaleString()} 条 · {data.channels} 个通道 · {data.ambiguous} 组关联待核实
      <br />各项可重叠，桥接失败后可能重试成功。各图按次数列出前 10 项，点击条形查看样例原文。
    </div>
    {!data.recognized && <div role="alert">未识别到 FreeSWITCH 日志记录，请检查文件类型和编码。</div>}
    {data.limited && <div role="alert">分类数量超过上限，排行仅覆盖每类最先识别的 16,384 个分组。</div>}
    <div className="health-grid">
      <Ranking {...actions} title="挂断原因分布" causes items={data.causes} hint="每个通道取末次挂断，包含正常释放。挂断原因不能单独判定故障。" />
      <Ranking {...actions} title="告警与错误集中时段" items={data.periods} period
        hint={'按日志原时间每 5 分钟统计，未计入无有效时间的 ' + data.untimed + ' 条。时段通话仅供对照。'} />
      <Ranking {...actions} title="高频错误来源" items={data.error_sources} hint="按 ERR、CRIT、ALERT 和源码位置分组，包含无 UUID 的记录。" />
      <Ranking {...actions} title="高频告警来源" items={data.warning_sources} hint="按 WARNING 和源码位置分组，同一位置可能包含不同问题。" />
    </div>
    </>}
  </section>
}
