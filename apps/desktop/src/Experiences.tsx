import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { message, workspace, type Experience, type Finding, type Guide } from './ipc'
import './experiences.css'

type Context = Pick<Finding, 'topic' | 'title'>
const mediaTopics = ['单向通话', '双向无声', '定时断话', '语音卡顿']

export function MediaHelp() {
  const [topic, setTopic] = useState('')
  return <div className="media-help">
    <strong>媒体排查</strong>
    {mediaTopics.map(label => <button key={label} onClick={() => setTopic(label)}>{label}</button>)}
    {topic && <ExperienceLibrary finding={{topic, title: topic}} close={() => setTopic('')} />}
  </div>
}

function empty(finding?: Context): Experience {
  return {id: null, revision: 0, updated: 0, topic: finding?.topic ?? '',
    symptom: finding?.title ?? '', cause: '', solution: ''}
}

type LibraryProps = {finding?: Context; startWriting?: boolean; close: () => void}

export function RelatedExperiences({finding}: {finding: Context}) {
  const [mode, open] = useState<'read' | 'write'>()
  const [recent, setRecent] = useState<Experience>()
  useEffect(() => {
    let live = true
    if (!mode) workspace.experiences(finding.topic, '', 0).then(items => {
      if (live) setRecent(items[0])
    }).catch(() => { if (live) setRecent(undefined) })
    return () => { live = false }
  }, [finding.topic, mode])
  return <div className="related-notes">
    <button onClick={() => open('write')}>记录处理经验</button>
    <button onClick={() => open('read')}>查看同类经验</button>
    {recent && <span>历史参考 · {recent.symptom}<br />上次原因 · {recent.cause.slice(0, 100)}{recent.cause.length > 100 && '…'}</span>}
    {mode && <ExperienceLibrary finding={finding} startWriting={mode === 'write'} close={() => open(undefined)} />}
  </div>
}

export function ExperienceLibrary({finding, startWriting, close}: LibraryProps) {
  const dialog = useRef<HTMLDialogElement>(null)
  const returnToFinding = useRef(startWriting)
  const [draft, edit] = useState<Experience | undefined>(startWriting ? empty(finding) : undefined)
  const [input, setInput] = useState('')
  const [query, search] = useState({topic: finding?.topic ?? '', keyword: '', page: 0})
  const [guides, setGuides] = useState<[string, Guide[]]>()
  const [guideError, setGuideError] = useState('')
  const [rows, setRows] = useState<Experience[]>()
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [saved, setSaved] = useState(false)
  const [dirty, setDirty] = useState(false)
  const [confirm, setConfirm] = useState(false)
  const writing = !!draft

  useEffect(() => {
    const element = dialog.current!
    element.showModal()
    return () => element.close()
  }, [])
  useEffect(() => {
    if (writing) return
    let live = true
    setRows(undefined)
    setError('')
    workspace.experiences(query.topic, query.keyword, query.page)
      .then(data => { if (live) setRows(data) })
      .catch(err => { if (live) setError(message(err)) })
    return () => { live = false }
  }, [query, writing])

  useEffect(() => {
    if (writing) return
    let live = true
    setGuides(undefined)
    setGuideError('')
    workspace.guides(query.topic, query.keyword)
      .then(result => { if (live) setGuides(result) })
      .catch(err => { if (live) setGuideError(message(err)) })
    return () => { live = false }
  }, [query.topic, query.keyword, writing])

  function back() {
    if (busy) return
    if (!draft) return close()
    if (dirty && !confirm) return setConfirm(true)
    if (returnToFinding.current) return close()
    setDirty(false)
    setConfirm(false)
    setError('')
    edit(undefined)
  }

  async function save(item: Experience) {
    setBusy(true)
    setError('')
    try {
      await workspace.saveExperience(item)
      returnToFinding.current = false
      setSaved(true)
      setDirty(false)
      setConfirm(false)
      setInput('')
      search({topic: item.topic.trim() === finding?.topic ? finding.topic : '', keyword: '', page: 0})
      edit(undefined)
    } catch (err) { setError(message(err)) }
    finally { setBusy(false) }
  }

  return createPortal(<dialog className="experience-library" ref={dialog}
    aria-label="故障经验库" onCancel={e => {e.preventDefault(); e.stopPropagation(); if (!confirm) back()}}>
    <div className="line">
      <h2>{draft ? draft.id ? '编辑处理经验' : '记录处理经验' : '故障经验库'}</h2>
      <button disabled={busy} onClick={back}>{draft ? confirm ? '放弃修改' : '取消' : '关闭'}</button>
    </div>
    {error && <p role="alert">{error}</p>}
    {draft ? <form autoComplete="off" onSubmit={e => {e.preventDefault(); void save(draft)}}
      onChange={() => {setDirty(true); setConfirm(false)}}>
      <fieldset disabled={busy}>
        <label>故障类型<input list="experience-types" maxLength={160} value={draft.topic}
          placeholder="可选，按类型关联诊断提示" onChange={e => edit({...draft, topic: e.target.value})} /></label>
        <datalist id="experience-types">
          {[...mediaTopics,'MEDIA_TIMEOUT','通道状态码 408','桥接失败','挂断前未识别到应答','告警或错误','NO_ANSWER','USER_BUSY','RECOVERY_ON_TIMER_EXPIRE'].map(t => <option key={t} value={t} />)}
        </datalist>
        <label>故障现象<input required maxLength={240} value={draft.symptom} placeholder="简述报障表现、错误码或关键特征"
          onChange={e => edit({...draft, symptom: e.target.value})} /></label>
        <label>实际原因<textarea required rows={3} maxLength={2000} value={draft.cause} placeholder="记录排查确认的原因和依据"
          onChange={e => edit({...draft, cause: e.target.value})} /></label>
        <label>解决办法<textarea required rows={5} maxLength={4000} value={draft.solution} placeholder="记录处理步骤和验证结果"
          onChange={e => edit({...draft, solution: e.target.value})} /></label>
      </fieldset>
      <div className="line">
        <small>{confirm ? '有未保存的修改。可继续编辑或点击「放弃修改」。' : '仅保存在本机，建议省略号码、密码和客户信息。'}</small>
        <button className="primary" disabled={busy}>{busy ? '保存中…' : '保存经验'}</button>
      </div>
    </form> : <>
      <form className="note-search" onSubmit={e => {e.preventDefault(); setSaved(false); search({...query, keyword: input.trim(), page: 0})}}>
        <input aria-label="搜索经验" value={input} maxLength={120} placeholder="搜索现象、原因、解决办法或错误码" onChange={e => setInput(e.target.value)} />
        <button>搜索</button>
        <button type="button" className="primary" onClick={() => {setSaved(false); edit(empty(finding))}}>新增经验</button>
      </form>
      <div className="line">
        <small role="status">{saved && '已保存 · '}{query.topic ? '同类经验 · ' + query.topic : '全部经验'}</small>
        {finding && <button onClick={() => {setInput(''); setSaved(false); search({topic: query.topic ? '' : finding.topic, keyword: '', page: 0})}}>
          {query.topic ? '查看全部经验' : '只看同类经验'}</button>}
      </div>
      {guideError && <p role="alert">{guideError}</p>}
      {rows && rows.length > 0 && <h3>个人经验 <small>按最近更新排列</small></h3>}
      {!rows && !error && <p>正在读取本地经验…</p>}
      {rows?.length === 0 && guides?.[1].length === 0 && <p>{query.keyword ? '未找到匹配经验，请更换关键词。' : '暂无记录，点击「新增经验」记录这次的排查过程。'}</p>}
      {rows?.slice(0,10).map(row => <article key={row.id}>
        <div className="line">
          <small>{row.topic || '未分类'} · {new Date(row.updated * 1000).toLocaleString()}</small>
          <button onClick={() => {setSaved(false); edit(row)}}>编辑</button>
        </div>
        <h3>{row.symptom}</h3>
        <dl><dt>实际原因</dt><dd>{row.cause}</dd><dt>解决办法</dt><dd>{row.solution}</dd></dl>
      </article>)}
      {rows && (query.page > 0 || rows.length > 10) && <nav>
        <button disabled={!query.page} onClick={() => search({...query, page: query.page - 1})}>上一页</button>
        <button disabled={rows.length <= 10} onClick={() => search({...query, page: query.page + 1})}>下一页</button>
      </nav>}
      {guides && guides[1].length > 0 && <section className="builtin-guides" aria-label="内置排障参考">
        <h3>内置排障参考 · {guides[1].length} 条 <small>v{guides[0]}</small></h3>
        {guides[1].map(guide => <details key={guide.id} open={guides[1].length === 1}>
          <summary><strong>{guide.topic}</strong> {guide.symptom}</summary>
          <dl>
            <dt>可能原因</dt><dd>{guide.cause}</dd>
            <dt>核对证据</dt><dd>{guide.evidence}</dd>
            <dt>处理建议</dt><dd>{guide.action}</dd>
            <dt>复测方法</dt><dd>{guide.verify}</dd>
          </dl>
          <div className="line">
            <small>参考资料 · {guide.source_refs.join(' / ')}</small>
            <button onClick={() => {
              setSaved(false)
              edit({...empty(), topic: guide.topic, symptom: guide.symptom})
            }}>记录本次处理</button>
          </div>
        </details>)}
      </section>}
    </>}
  </dialog>, document.body)
}
