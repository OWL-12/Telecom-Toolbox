import { useEffect, useRef, useState } from 'react'
import { message, workspace } from './ipc'

export function CallReport({id, call, close}: {id: number; call: number; close: () => void}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [personal, setPersonal] = useState(false)
  const [preview, setPreview] = useState('')
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  useEffect(() => { dialog.current?.showModal() }, [])
  useEffect(() => {
    let live = true
    workspace.previewReport(id, call, personal)
      .then(text => { if (live) setPreview(text) })
      .catch(err => { if (live) setError(message(err)) })
    return () => { live = false }
  }, [id, call, personal])

  async function save() {
    setSaving(true)
    setError('')
    setNotice('')
    try {
      const saved = await workspace.exportReport(id, call, preview)
      setNotice(saved ? '已保存到所选位置。' : '已取消保存。')
    } catch (err) {
      setError(message(err))
    } finally {
      setSaving(false)
    }
  }
  return <dialog ref={dialog} className="logs call-report" aria-label="单通话诊断报告"
    onCancel={event => {event.preventDefault(); if (!saving) close()}}>
    <div className="line">
      <h2>诊断报告 <small> / 保存前预览</small></h2>
      <button onClick={close} disabled={saving}>关闭预览</button>
    </div>
    <div className="report-options">
      <label><input type="checkbox" checked={personal} disabled={saving || (!preview && !error)}
        onChange={e => {setPreview(''); setNotice(''); setError(''); setPersonal(e.target.checked)}} />
        附上个人经验（每类最近一条）</label>
      <small>{personal ? '经验原文可能含敏感信息，分享前请逐条核对。' : '不含号码、UUID、文件路径及日志正文。保留原始时间和文件指纹。'}</small>
    </div>
    {error && <p role="alert">{error}</p>}
    {!preview && !error && <p role="status">正在核对证据并生成报告…</p>}
    {preview && <pre tabIndex={0}>{preview}</pre>}
    <div className="line">
      <small role="status">{notice || 'UTF-8 文本 · 仅保存为新文件'}</small>
      <button className="primary" disabled={!preview || saving} onClick={save}>{saving ? '正在保存…' : '另存为 TXT'}</button>
    </div>
  </dialog>
}
