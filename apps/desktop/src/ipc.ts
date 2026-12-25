import { invoke } from '@tauri-apps/api/core'

export type Case = { id: number; title: string; archived: boolean; files: number }
export type Job = {
  id: number
  name: string
  state: 'copying' | 'verifying' | 'cancelling' | 'failed' | 'cancelled' | 'completed' | 'duplicate'
  size: string
  progress: string
  error: string | null
  artifact: number | null
  sha256: string | null
  created: number
}
export type Preview = { offset: string; end: string; text: string; hex: string }

export type LogQuery = {
  level: string
  uuid: string
  keyword: string
  merge: boolean
  gbk: boolean
  offset_minutes: number | null
}
export type LogEvent = {
  line: number
  last_line: number
  start: string
  end: string
  timestamp: string | null
  utc_ns: string | null
  uuid: string | null
  level: string | null
  location: string | null
  message: string
  shortened: boolean
  issues: string[]
}
export type LogPage = {
  events: LogEvent[]
  scanned: string
  lines: number
  issues: number
  recognized: number
  more: boolean
  version: string
  coverage: 'scanning' | 'complete' | 'partial' | 'empty'
}

export type Mode = 'stream' | 'single' | 'sdp'
export type Span = {start: string; end: string}
export type Field = {name: string; value: string; span: Span}
export type Signaling = {
  span: Span
  more: boolean
  version: string
  sip: null | {
    start_line: string
    method: string | null
    status: number | null
    headers: Field[]
    call_id: string | null
    cseq: string | null
    branch: string | null
    from_tag: string | null
    to_tag: string | null
    content_type: string | null
    body: Span | null
    issues: string[]
  }
  sdp: null | {
    session: Field[]
    media: {declaration: Field; kind: string; port: number | null; protocol: string; formats: string[]; fields: Field[]}[]
    issues: string[]
  }
}

export const workspace = {
  signaling: (request: number, caseId: number, artifact: number, mode: Mode, offset: string) =>
    invoke<Signaling>('read_signaling', {request, caseId, artifact, mode, offset}),
  cancelSignaling: (request: number) => invoke<void>('cancel_signaling', {request}),
  openLogs: (id: number, caseId: number, artifact: number, query: LogQuery) =>
    invoke<void>('open_logs', { id, caseId, artifact, query }),
  logPage: (id: number, index: number) => invoke<LogPage>('log_page', { id, index }),
  closeLogs: (id: number) => invoke<void>('close_logs', { id }),
  cases: (archived: boolean, before?: number) => invoke<Case[]>('list_cases', { archived, before }),
  create: (title: string) => invoke<number>('create_case', { title }),
  archive: (id: number, archived: boolean) => invoke<void>('archive_case', { id, archived }),
  jobs: (caseId: number, before?: number) => invoke<Job[]>('list_jobs', { caseId, before }),
  importFile: (caseId: number) => invoke<number | null>('enqueue_import', { caseId }),
  cancel: (id: number) => invoke<void>('cancel_job', { id }),
  preview: (caseId: number, id: number, offset: string, end?: string) =>
    invoke<Preview>('read_evidence', { caseId, id, offset, end }),
}

const messages: Record<string, string> = {
  response_limit: '解析结果超过 1 MiB，请使用文件预览核对原文。',
  message_limit: '文件超过单条消息的 1 MiB 上限。连续 SIP 报文请使用连续模式。',
  invalid_filter: '请检查时区和筛选条件。',
  reading: '当前页正在读取。',
  invalid_title: '请输入 1 到 80 个字符的案例名称。',
  busy: '正在导入文件，请先等待完成或取消当前任务。',
  invalid_file: '请选择本机的普通文件。',
  permission: '没有文件访问权限，请检查文件是否被占用。',
  missing: '文件不存在，请检查本地存储。',
  interrupted: '上次导入中断，请重新导入。',
  orphan: '检测到未登记的副本，已保留在工作区，请人工核对。',
  database: '本地数据库读写失败。',
  disk_full: '磁盘空间不足，请释放空间后重试。',
  cancelled: '已取消',
  file_io: '文件读写失败，请检查文件是否被占用。',
  integrity: 'SHA-256 校验失败，无法使用此副本。',
  size_changed: '文件长度发生变化，请重新核对原件。',
  inactive: '请先恢复已归档案例。',
}
export function message(error: unknown) {
  return messages[String(error)] ?? '操作失败，请检查本地工作区。'
}
