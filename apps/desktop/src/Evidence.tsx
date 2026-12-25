import { useEffect, useRef, useState } from 'react'
import { message, workspace, type Job, type Preview } from './ipc'

export function Evidence({ caseId, job, close, span }: {
  caseId: number; job: Job; close: () => void; span?: { start: string; end: string }
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [page, setPage] = useState<Preview>()
  const [offset, setOffset] = useState(span?.start ?? '0')
  const [hex, setHex] = useState(/\.pcap(ng)?$/i.test(job.name))
  const [error, setError] = useState('')

  useEffect(() => { dialog.current?.showModal() }, [])
  useEffect(() => {
    let current = true
    setPage(undefined)
    setError('')
    workspace.preview(caseId, job.artifact!, offset, span?.end)
      .then(data => { if (current) setPage(data) })
      .catch(reason => { if (current) setError(message(reason)) })
    return () => { current = false }
  }, [caseId, job.artifact, offset, span?.end])

  return <dialog ref={dialog} className="preview" onCancel={close}>
    <div className="line"><h2>{job.name}</h2><button onClick={close}>关闭</button></div>
    <code>SHA-256　{job.sha256}</code>
    {span && <p>原文字节 [{span.start}, {span.end}) · UTF-8 / 十六进制</p>}
    <div className="line">
      <span>只读预览 {page && `· 字节 [${page.offset}, ${page.end}) / ${job.size}`}</span>
      <button onClick={() => setHex(!hex)}>{hex ? '显示文本' : '显示十六进制'}</button>
    </div>
    {error ? <p role="alert">{error}</p> :
      <pre key={offset}>{page ? (hex ? page.hex : page.text) || '空文件' : '正在校验并读取…'}</pre>}
    <div className="line">
      <button disabled={!page || offset === (span?.start ?? '0')} onClick={() => setOffset(String(BigInt(offset) - 16384n))}>上一页</button>
      <button disabled={!page || page.end === (span?.end ?? job.size)} onClick={() => page && setOffset(page.end)}>下一页</button>
    </div>
  </dialog>
}
