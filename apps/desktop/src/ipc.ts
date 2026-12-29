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
  phone: string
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

export type Mode = 'trace' | 'stream' | 'single' | 'sdp'
export type Span = {start: string; end: string}
export type Field = {name: string; value: string; span: Span}
type FieldRef = {session: boolean; index: number}
export type AudioReview = {
  direction: string; direction_field: FieldRef | null; connection: FieldRef | null; multiple_connections: boolean
}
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
    media: {audio?: AudioReview | null; declaration: Field; kind: string; port: number | null; protocol: string; formats: string[]; fields: Field[]}[]
    issues: string[]
  }
}

export type SipEvent = {
  ordinal: number; offset: string; start: string; method: string; status: number | null
  cseq: number | null; transaction: number | null; dialog: number | null
  repeat_of: number | null; uncertain: boolean
}
export type SipFlow = {
  events: SipEvent[]; scanned: number; skipped: number
  stopped: 'limit' | 'boundary' | 'message_limit' | null
}

export type CallEvent = [kind: string, row: LogEvent, pages?: [logs: number, flow: number] | null]
export type Anchor = {line: number; page: number; time: string | null}
export type CallQuery = {issue?: string; number: string; minute: string; date?: string; until?: string; rebuild?: boolean}
type ExecutionStep = {flow_page?: number; anchor: Anchor; label: string; ordinal: number}
export type CallLeg = {
  execution?: ExecutionStep[]; execution_total?: number; first_hangup?: ExecutionStep | null
  sip_ids?: [string, Anchor, number][]; more_sip_ids?: boolean
  answered_ms?: number | null
  stages?: {name: string; anchor: Anchor; elapsed_ms: number | null}[]
  answer: Anchor | null; hangup: Anchor | null; warning: Anchor | null
  uuid: string; channel: string; caller: string; target: string; first: string; last: string
  cause: string; warnings: number; answered: boolean; closed: boolean; linked_at: number | null; ambiguous: boolean
}
export type Finding = {
  focus?: {stage: string; reason: string; primary: Anchor; previous: ExecutionStep | null} | null
  topic: string; code: string; leg: number; title: string; fact: string; gap: string
  steps: string[]; evidence: Anchor[]; scenarios: string[]; references: string[]
}
export type CallSummary = {issue_hit?: {leg:number; anchor:Anchor; label:string; later_success:boolean}; id: number; legs: CallLeg[]; count: number; keys: number; findings?: Finding[]; body_hit?: Anchor}
export type HealthBucket = {
  label: string; count: number; line: number; start: string; end: string; uuid: string | null
}
export type SystemIssue = {
  code: string; title: string; fact: string; gap: string; step: string; count: number
  samples: {line: number; start: string; end: string; time: string | null; level: string; location: string; uuid: string | null}[]
}
export type Health = {
  system: SystemIssue[]
  records: number; recognized: number; groups: number; answered: number; bridge_failed: number
  ambiguous: number; channels: number; hangups: number; errors: number; warnings: number
  untimed: number; limited: boolean; causes: HealthBucket[]; periods: HealthBucket[]
  error_sources: HealthBucket[]; warning_sources: HealthBucket[]
}
export type CallList = {health: Health; total: number; skipped: number; issues: number; items: CallSummary[]; cache: 'built' | 'reused' | 'memory'}
export type Guide = {
  id: string; topic: string; symptom: string; cause: string; evidence: string
  action: string; verify: string; source_refs: string[]
}
export type Experience = {
  id: number | null; revision: number; updated: number
  topic: string; symptom: string; cause: string; solution: string
}
export const workspace = {
  manageData: (restore: boolean) => invoke<string | null>('manage_data', {restore}),
  guides: (topic: string, keyword: string) => invoke<[string, Guide[]]>('list_guides', {topic, keyword}),
  experiences: (topic: string, keyword: string, page: number) =>
    invoke<Experience[]>('list_experiences', {topic, keyword, page}),
  saveExperience: (item: Experience) => invoke<number>('save_experience', {item}),
  previewReport: (id: number, call: number, personal: boolean) =>
    invoke<string>('preview_report', {id, call, personal}),
  exportReport: (id: number, call: number, preview: string) =>
    invoke<boolean>('export_report', {id, call, preview}),
  callList: (id: number, caseId: number, artifact: number, query: CallQuery, page: number) =>
    invoke<[Omit<CallList,'cache' | 'health'>, CallList['cache'], Health]>('call_list', {id, caseId, artifact, query, page})
      .then(([list, cache, health]) => ({...list, cache, health})),
  callEvents: (id: number, call: number, keys: boolean, page: number) =>
    invoke<CallEvent[]>('call_events', {id, call, keys, page}),
  closeCalls: (id: number) => invoke<void>('close_calls', {id}),
  sipFlow: (request: number, caseId: number, artifact: number, mode: Mode, callId: string) =>
    invoke<SipFlow>('sip_flow', {request, caseId, artifact, mode, callId}),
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
  backup_invalid: '请选择包含完整备份的 Telecom-Backup- 目录。',
  report_stale: '通话或预览已变化，请重新打开报告。',
  report_exists: '文件已存在，请更换文件名，原文件已保留。',
  report_path: '请在本地选择新的 .txt 文件。',
  guides_invalid: '内置排障参考校验失败，请检查应用版本。',
  experience_invalid: '请填写故障现象、原因和解决办法，检查内容长度。',
  experience_changed: '记录已更新，请保留当前内容并重新打开最新记录。',
  schema_version: '本地数据库版本较新，请使用对应版本的程序。',
  schema_mismatch: '数据库版本校验失败，请核对本地备份。',
  number_limit: '正文数字过多，请用「解析日志」按号码直接搜索。',
  cache_invalid: '通话索引异常，请重建索引。',
  call_limit: '通话索引超过 200 万条记录或 5 万个通道，请改用解析日志分段查看。',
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
