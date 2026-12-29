import { render, screen, fireEvent, cleanup, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { App } from './App'
import { workspace, type Job } from './ipc'

vi.mock('./ipc', async importOriginal => ({
  ...await importOriginal<typeof import('./ipc')>(),
  workspace: { previewReport: vi.fn(), exportReport: vi.fn(), guides: vi.fn(), experiences: vi.fn(), saveExperience: vi.fn(), cases: vi.fn(), create: vi.fn(), jobs: vi.fn(), importFile: vi.fn(),
    manageData: vi.fn(), callList: vi.fn(), callEvents: vi.fn(), closeCalls: vi.fn(),
    cancel: vi.fn(), preview: vi.fn(), archive: vi.fn(), openLogs: vi.fn(),
    logPage: vi.fn(), closeLogs: vi.fn(), sipFlow: vi.fn(), signaling: vi.fn(), cancelSignaling: vi.fn() },
}))

const emptyHealth = {system:[],groups:0, channels:0, records:0, recognized:0, ambiguous:0, answered:0,
  bridge_failed:0, hangups:0, errors:0, warnings:0, untimed:0, limited:false,
  causes:[], periods:[], error_sources:[], warning_sources:[]}
const item = { id: 1, title: '实验案例', archived: false, files: 1 }
const job: Job = { id: 2, name: 'sample.log', size: '18000', state: 'completed', error: null,
  sha256: 'abc', progress: '18000', artifact: 1, created: 1 }

beforeEach(() => {
  vi.resetAllMocks()
  HTMLDialogElement.prototype.showModal = function () { this.open = true }
  HTMLDialogElement.prototype.close = function () { this.open = false }
  vi.mocked(workspace.guides).mockResolvedValue(['1.0.0', []])
  vi.mocked(workspace.experiences).mockResolvedValue([])
  vi.mocked(workspace.cases).mockResolvedValue([item])
  vi.mocked(workspace.jobs).mockResolvedValue([job])
})
afterEach(cleanup)

test('reports local backup location and rejects invalid recovery', async () => {
  vi.mocked(workspace.manageData).mockResolvedValueOnce('Telecom-Backup-test').mockRejectedValueOnce('backup_invalid')
  render(<App />)
  fireEvent.click(screen.getByRole('button', { name: '备份与恢复' }))
  fireEvent.click(screen.getByText('创建备份'))
  await screen.findByText('已备份到 Telecom-Backup-test')
  expect(workspace.manageData).toHaveBeenLastCalledWith(false)
  fireEvent.click(screen.getByText('从备份恢复'))
  await screen.findByText(/请选择包含完整备份/)
  expect(workspace.manageData).toHaveBeenLastCalledWith(true)
})

test('reads a built-in guide and records only the observed symptom as a fresh draft', async () => {
  vi.mocked(workspace.guides).mockResolvedValue(['1.0.0', [{
    id: 'cancel', topic: 'ORIGINATOR_CANCEL', symptom: '接通前取消', cause: '可能超时',
    evidence: '核对方向', action: '检查等待时间', verify: '重新拨测', source_refs: ['Call-Setup Failures']
  }]])
  render(<App />)
  fireEvent.click(screen.getByText('故障经验库'))
  await screen.findByText('核对方向')
  fireEvent.change(screen.getByLabelText('搜索经验'), {target: {value: '487'}})
  fireEvent.click(screen.getByText('搜索'))
  expect(workspace.guides).toHaveBeenLastCalledWith('', '487')
  fireEvent.click(await screen.findByText('记录本次处理'))
  expect(screen.getByDisplayValue('ORIGINATOR_CANCEL')).toBeTruthy()
  expect(screen.getByDisplayValue('接通前取消')).toBeTruthy()
  for (const label of ['实际原因','解决办法']) {
    expect((screen.getByLabelText(label) as HTMLTextAreaElement).value).toBe('')
  }
  fireEvent.click(screen.getByRole('button', {name: '取消'}))
  await screen.findByText('重新拨测')
  expect(workspace.saveExperience).not.toHaveBeenCalled()
})

test('searches and revises an existing experience from the home page', async () => {
  const row = {id: 5, revision: 2, updated: 1, topic: '桥接失败', symptom: '桥接重试', cause: '路由错误', solution: '修正测试路由'}
  vi.mocked(workspace.experiences).mockResolvedValue([row])
  vi.mocked(workspace.saveExperience).mockResolvedValue(5)
  render(<App />)
  fireEvent.click(screen.getByText('故障经验库'))
  await screen.findByText('修正测试路由')
  fireEvent.change(screen.getByLabelText('搜索经验'), {target: {value: '路由'}})
  fireEvent.click(screen.getByText('搜索'))
  expect(workspace.experiences).toHaveBeenLastCalledWith('', '路由', 0)
  fireEvent.click(await screen.findByText('编辑'))
  fireEvent.click(screen.getByRole('button', {name: '取消'}))
  expect(screen.getByDisplayValue('路由')).toBeTruthy()
  fireEvent.click(await screen.findByText('编辑'))
  fireEvent.change(screen.getByLabelText('解决办法'), {target: {value: '修正路由并拨测'}})
  fireEvent.click(screen.getByText('保存经验'))
  await screen.findByText(/已保存 ·/)
  expect(workspace.saveExperience).toHaveBeenCalledWith({...row, solution: '修正路由并拨测'})
})

test('opens a body-only number on its log page and carries the number into file search', async () => {
  vi.mocked(workspace.closeCalls).mockResolvedValue()
  vi.mocked(workspace.closeLogs).mockResolvedValue()
  vi.mocked(workspace.openLogs).mockResolvedValue()
  vi.mocked(workspace.logPage).mockResolvedValue({version:'1',events:[],scanned:'0',lines:0,issues:0,recognized:0,more:false,coverage:'empty'})
  const leg = {uuid:'a', channel:'test', caller:'7001', target:'8001', first:'', last:'', cause:'',
    warnings:0, answered:false, closed:false, linked_at:null, ambiguous:false, answer:null, hangup:null, warning:null}
  vi.mocked(workspace.callList).mockResolvedValueOnce({health:emptyHealth, cache:'built', total:0, skipped:0, issues:0, items:[]})
    .mockResolvedValue({health:emptyHealth, cache:'reused',total:1,skipped:0,issues:0,items:[
      {id:5,keys:1,count:120,legs:[leg],body_hit:{line:340,page:2,time:null}}
    ]})
  vi.mocked(workspace.callEvents).mockResolvedValue([['拨号计划',{line:340,last_line:340,start:'123',end:'234',
    timestamp:null,utc_ns:null,level:null,location:null,uuid:'a',message:'Dialplan: <00991234>',shortened:false,issues:[]}]])
  render(<App />)
  fireEvent.click(await screen.findByText('通话追踪'))
  await screen.findByText('重建索引')
  fireEvent.change(screen.getByLabelText('查询通话'),{target:{value:' +00991234 '}})
  fireEvent.click(screen.getByText('查询通话'))
  fireEvent.click(await screen.findByText('正文命中 · 行 340'))
  await screen.findByText('00991234',{selector:'mark'})
  expect(workspace.callEvents).toHaveBeenLastCalledWith(expect.any(Number),5,false,2)
  fireEvent.click(screen.getByText('返回列表'))
  fireEvent.click(screen.getByText('在文件日志中查此号码'))
  await waitFor(() => expect(workspace.openLogs).toHaveBeenCalledWith(expect.any(Number),1,1,expect.objectContaining({phone:'00991234'})))
})

test('reviews file health without calls, opens evidence and filters the final five minutes', async () => {
  const sample = {label:'ERR · demo.c:2', line:7, start:'70', end:'91', uuid:null, count:3}
  vi.mocked(workspace.closeCalls).mockResolvedValue()
  vi.mocked(workspace.preview).mockResolvedValue({offset:'70', end:'91', text:'sample evidence', hex:'41'})
  vi.mocked(workspace.callList).mockResolvedValue({cache:'reused', total:0, skipped:3, issues:0, items:[],
    health:{system:[],groups:0, channels:0, records:3, recognized:3, ambiguous:0, answered:0, bridge_failed:0,
      hangups:0, errors:3, warnings:0, untimed:0, limited:false, causes:[], error_sources:[sample],
      warning_sources:[], periods:[{...sample,label:'2026-04-30 23:55'}]}})
  render(<App />)
  fireEvent.click(await screen.findByText('健康分析'))
  fireEvent.click(await screen.findByText(sample.label))
  await screen.findByText('sample evidence')
  expect(workspace.preview).toHaveBeenCalledWith(1,1,'70','91')
  fireEvent.click(screen.getAllByText('关闭').at(-1)!)
  fireEvent.click(screen.getByText('时段通话'))
  await waitFor(() => expect(workspace.callList).toHaveBeenLastCalledWith(expect.any(Number),1,1,
    {date:'2026-04-30',number:'',minute:'23:55',until:'23:59'},0))
  await screen.findByText(/没有匹配的通道/)
})

test('inspects a system error without UUID and records experience by category', async () => {
  vi.mocked(workspace.closeCalls).mockResolvedValue()
  vi.mocked(workspace.preview).mockResolvedValue({offset:'30',end:'70',text:'synthetic SQL error',hex:'41'})
  const issue = {code:'database.statement.v1',title:'数据库语句或锁异常',count:1,
    fact:'数据库模块报告错误',gap:'需要核对锁竞争',step:'检查重试结果',
    samples:[{line:3,start:'30',end:'70',level:'ERR',location:'switch_core_db.c:1',time:null,uuid:null}]}
  vi.mocked(workspace.callList).mockResolvedValue({health:{...emptyHealth,system:[issue],errors:1,records:1,recognized:1},
    cache:'reused',total:0,skipped:1,issues:0,items:[]})
  render(<App />)
  fireEvent.click(await screen.findByText('健康分析'))
  fireEvent.click(await screen.findByText('系统异常 · 1 类 · 1 条'))
  expect(screen.getByText(issue.step)).toBeTruthy()
  expect(screen.queryByText('关联通话')).toBeNull()
  fireEvent.click(screen.getByLabelText('查看系统异常原文 行 3'))
  await screen.findByText('synthetic SQL error')
  expect(workspace.preview).toHaveBeenCalledWith(1,1,'30','70')
  fireEvent.click(screen.getAllByText('关闭').at(-1)!)
  fireEvent.click(screen.getByText('记录处理经验'))
  expect((screen.getByLabelText('故障类型') as HTMLInputElement).value).toBe(issue.title)
  fireEvent.click(screen.getByRole('button',{name:'取消'}))
  expect(screen.getByText(issue.fact)).toBeTruthy()
})

test('filters all matching groups from health and opens the matched flow page', async () => {
  vi.mocked(workspace.closeCalls).mockResolvedValue()
  const health = {...emptyHealth, causes:[{label:'USER_BUSY', count:2, line:3, start:'1', end:'9', uuid:'sample'}]}
  const base = {health, cache:'built' as const, total:0, skipped:0, issues:0, items:[]}
  vi.mocked(workspace.callList).mockResolvedValueOnce(base).mockResolvedValue({...base,total:1,items:[
    {id:2,count:99,keys:60,legs:[{uuid:'sample',channel:'demo',caller:'',target:'',first:'',last:'',
      cause:'USER_BUSY',warnings:0,answered:false,closed:true,linked_at:null,ambiguous:false,answer:null,hangup:null,warning:null}],
      issue_hit:{leg:0,anchor:{line:98,page:1,time:null},label:'USER_BUSY',later_success:false}}
  ]})
  vi.mocked(workspace.callEvents).mockResolvedValue([])
  render(<App />)
  fireEvent.click(await screen.findByText('健康分析'))
  fireEvent.click(await screen.findByRole('button',{name:'筛选全部通话 USER_BUSY'}))
  fireEvent.click(await screen.findByText(/通道 1 · USER_BUSY · 行 98/))
  expect(workspace.callList).toHaveBeenLastCalledWith(expect.any(Number),1,1,{issue:'USER_BUSY',number:'',minute:''},0)
  await waitFor(() => expect(workspace.callEvents).toHaveBeenCalledWith(expect.any(Number),2,true,1))
  fireEvent.click(screen.getByText('返回列表'))
  const selector = screen.getByLabelText('异常类型') as HTMLSelectElement
  expect(selector.value).toBe('USER_BUSY')
  fireEvent.change(screen.getByLabelText('查询通话'), {target:{value:'7001'}})
  fireEvent.change(selector,{target:{value:'bridge'}})
  await waitFor(() => expect(workspace.callList).toHaveBeenLastCalledWith(expect.any(Number),1,1,
    expect.objectContaining({issue:'bridge',number:'7001'}),0))
  fireEvent.click(screen.getByText('全部'))
  await waitFor(() => expect(workspace.callList).toHaveBeenLastCalledWith(expect.any(Number),1,1,{number:'',minute:''},0))
})

test('exports only the reviewed report and keeps the call open after cancellation', async () => {
  vi.mocked(workspace.closeCalls).mockResolvedValue()
  vi.mocked(workspace.callList).mockResolvedValue({health:emptyHealth, cache:'built', total:1, skipped:0, issues:0, items:[
    {id:8, count:1, keys:0, legs:[{uuid:'demo', channel:'demo', caller:'', target:'', first:'', last:'', cause:'',
      warnings:0, answered:false, closed:false, linked_at:null, ambiguous:false, answer:null, hangup:null, warning:null}]}
  ]})
  vi.mocked(workspace.callEvents).mockResolvedValue([])
  vi.mocked(workspace.previewReport).mockResolvedValueOnce('默认报告').mockResolvedValueOnce('附个人经验的报告')
  vi.mocked(workspace.exportReport).mockResolvedValueOnce(false).mockRejectedValueOnce('report_exists').mockResolvedValueOnce(true)
  render(<App />)
  fireEvent.click(await screen.findByText('通话追踪'))
  fireEvent.click(await screen.findByText('查看过程 ›'))
  fireEvent.click(screen.getByText('诊断报告'))
  await screen.findByText('默认报告')
  expect(workspace.previewReport).toHaveBeenCalledWith(expect.any(Number),8,false)
  fireEvent.click(screen.getByText('另存为 TXT'))
  await screen.findByText('已取消保存。')
  fireEvent.click(screen.getByLabelText(/附上个人经验/))
  await screen.findByText('附个人经验的报告')
  fireEvent.click(screen.getByText('另存为 TXT'))
  await screen.findByText(/原文件已保留/)
  fireEvent.click(screen.getByText('另存为 TXT'))
  await screen.findByText('已保存到所选位置。')
  expect(workspace.exportReport).toHaveBeenLastCalledWith(expect.any(Number),8,'附个人经验的报告')
  fireEvent.click(screen.getByText('关闭预览'))
  expect(screen.getByText('诊断提示 · 0')).toBeTruthy()
})

test('selects a call, expands its timeline and opens original evidence', async () => {
  const uuid = 'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa'
  vi.mocked(workspace.closeCalls).mockResolvedValue()
  vi.mocked(workspace.cancelSignaling).mockResolvedValue()
  vi.mocked(workspace.sipFlow).mockResolvedValue({scanned:0,skipped:0,events:[],stopped:null})
  vi.mocked(workspace.callList).mockResolvedValue({health:emptyHealth, cache: 'reused', total: 1, skipped: 0, issues: 0, items: [
    {id: 7, keys: 1, count: 2, legs: [{uuid, execution:[{label:'执行 lua · demo.lua',ordinal:1,anchor:{line:2,page:0,time:null}}], sip_ids:[['Demo@test.invalid',{line:3,page:0,time:null},0]], channel: 'test', caller: '7001', target: '8001',
      first: '11:00', last: '11:01', cause: '', warnings: 0, answered: false, closed: false, linked_at: null, ambiguous: false,
      answer: null, hangup: null, warning: null}]}
  ]})
  vi.mocked(workspace.callEvents).mockResolvedValue([['创建通道', {line: 3, last_line: 3, start: '40', end: '60',
    timestamp: '11:00', utc_ns: null, level: 'INFO', location: null, uuid, message: 'New Channel test', shortened: false, issues: []}]])
  vi.mocked(workspace.preview).mockResolvedValue({offset: '40', end: '60', text: 'original channel', hex: '41'})
  render(<App />)
  fireEvent.click(await screen.findByText('通话追踪'))
  await screen.findByText('7001 → 8001')
  expect(screen.getByText(/已复用本地索引/)).toBeTruthy()
  fireEvent.change(screen.getByLabelText('查询通话'), {target: {value: '7001'}})
  fireEvent.change(screen.getByLabelText('报障日期'), {target: {value: '2026-01-02'}})
  fireEvent.change(screen.getByLabelText('结束时间'), {target: {value: '11:05'}})
  fireEvent.change(screen.getByLabelText('报障时间'), {target: {value: '11:00'}})
  fireEvent.click(screen.getByText('查询通话'))
  fireEvent.click(await screen.findByText('7001 → 8001'))
  expect(workspace.callList).toHaveBeenLastCalledWith(expect.any(Number), 1, 1, {number: '7001', minute: '11:00', date: '2026-01-02', until: '11:05'}, 0)
  await screen.findByRole('button', {name: '通道 1 创建通道 行 3'})
  fireEvent.click(screen.getByText('通道详情'))
  fireEvent.click(screen.getByText('追踪 SIP'))
  await screen.findByText('正在查看 FreeSWITCH 通道日志')
  expect(workspace.sipFlow).toHaveBeenCalledWith(expect.any(Number),1,1,'trace','Demo@test.invalid')
  expect(workspace.signaling).not.toHaveBeenCalled()
  expect(screen.queryByText('返回逐条浏览')).toBeNull()
  expect(screen.queryByText(/执行 lua · demo.lua/)).toBeNull()
  fireEvent.click(screen.getByLabelText('展开执行细节'))
  fireEvent.click(screen.getByRole('button', {name:/通道 1 执行 lua · demo.lua 行 2/}))
  fireEvent.click(await screen.findByText('行 3'))
  await screen.findByText('original channel')
  expect(workspace.callEvents).toHaveBeenLastCalledWith(expect.any(Number), 7, false, 0)
  expect(workspace.preview).toHaveBeenCalledWith(1, 1, '40', '60')
})

test('follows a peer link and jumps to a warning on another page', async () => {
  const leg = {uuid: 'a', channel: 'one', caller: '7001', target: '8001', first: '', last: '', cause: '',
    warnings: 0, answered: false, closed: false, linked_at: 3, ambiguous: false, answer: null, hangup: null, warning: null}
  vi.mocked(workspace.closeCalls).mockResolvedValue()
  vi.mocked(workspace.callList).mockResolvedValue({health:emptyHealth, cache: 'built', total: 1, skipped: 0, issues: 0, items: [
    {id: 4, keys: 51, count: 90, findings: [{code: 'log.warning.v1', topic: '告警或错误', title: '告警或错误', leg: 1,
      focus: {stage: '告警待核实', reason: '核对影响', primary: {line:90,page:1,time:null},
        previous: {label:'执行 lua',ordinal:1,anchor:{line:60,page:1,time:null}}},
      fact: '通道告警', gap: '待核实', steps: ['查看上下文'], references: [], scenarios: [],
      evidence: [{line: 90, page: 1, time: null}]}], legs: [leg, {...leg, uuid: 'b', channel: 'two', stages: [
        {name: '振铃', anchor: {line: 3, page: 0, time: null}, elapsed_ms: null},
        {name: '挂断', anchor: {line: 90, page: 1, time: null}, elapsed_ms: 1250}], warnings: 1, linked_at: null,
      warning: {page: 1, line: 90, time: null}}]}
  ]})
  const row = {line: 3, last_line: 3, start: '40', end: '60', timestamp: null, utc_ns: null, level: 'INFO',
    location: null, uuid: 'a', message: 'Peer UUID: b', shortened: false, issues: []}
  vi.mocked(workspace.callEvents).mockResolvedValueOnce([['呼出成功', row],
    ['应答', {...row, line: 4, uuid: 'b', start: '70', message: 'answered'}]])
    .mockResolvedValue([['告警 / 错误', {...row, line: 90, level: 'WARNING', uuid: 'b', message: 'sample warning'}, [1, 1]]])
  render(<App />)
  fireEvent.click(await screen.findByText('通话追踪'))
  fireEvent.click(await screen.findByText('查看过程 ›'))
  await screen.findByLabelText('Peer UUID 关联')
  fireEvent.click(screen.getByLabelText('通道 2 应答 行 4'))
  expect(screen.getByText('answered')).toBeTruthy()
  fireEvent.click(screen.getByText('+1.25 秒'))
  await screen.findByText('sample warning')
  expect(workspace.callEvents).toHaveBeenLastCalledWith(expect.any(Number), 4, true, 1)
  expect(screen.getByLabelText('通道 2 告警 / 错误 行 90').getAttribute('aria-pressed')).toBe('true')
  fireEvent.click(screen.getByText('查看前后日志'))
  expect((await screen.findByText('行 90')).closest('.event')?.getAttribute('aria-current')).toBe('true')
  expect(workspace.callEvents).toHaveBeenLastCalledWith(expect.any(Number), 4, false, 1)
  fireEvent.click(screen.getByText('在流程图中定位'))
  await screen.findByLabelText('通道 2 告警 / 错误 行 90')
  fireEvent.click(screen.getByText('查看依据与经验 ›'))
  expect(screen.getByText('核对影响')).toBeTruthy()
  fireEvent.click(screen.getByText('此前执行 lua · 行 60'))
  await waitFor(() => expect(workspace.callEvents).toHaveBeenLastCalledWith(expect.any(Number), 4, false, 1))
  fireEvent.click(screen.getByText('诊断提示 · 1'))
  fireEvent.click(screen.getByText('关键记录 · 行 90'))
  await screen.findByText('sample warning')
  expect(workspace.callEvents).toHaveBeenLastCalledWith(expect.any(Number), 4, true, 1)
  fireEvent.click(screen.getByText('诊断提示 · 1'))
  expect(screen.getByText('查看上下文')).toBeTruthy()
  fireEvent.click(screen.getByText('定时断话'))
  await screen.findByText(/同类经验 · 定时断话/)
  expect(workspace.guides).toHaveBeenCalledWith('定时断话', '')
  fireEvent.click(screen.getByRole('dialog', {name: '故障经验库'}).querySelector('button')!)
  fireEvent.click(screen.getByText('记录处理经验'))
  fireEvent.click(screen.getByRole('button', {name: '取消'}))
  expect(screen.queryByRole('dialog', {name: '故障经验库'})).toBeNull()
  fireEvent.click(screen.getByText('记录处理经验'))
  fireEvent.change(screen.getByLabelText('实际原因'), {target: {value: '待核实'}})
  fireEvent.click(screen.getByRole('button', {name: '取消'}))
  fireEvent.click(screen.getByText('放弃修改'))
  expect(screen.queryByRole('dialog', {name: '故障经验库'})).toBeNull()
  expect(workspace.saveExperience).not.toHaveBeenCalled()
  fireEvent.click(screen.getByText('记录处理经验'))
  expect((screen.getByLabelText('故障类型') as HTMLInputElement).value).toBe('告警或错误')
  fireEvent.change(screen.getByLabelText('实际原因'), {target: {value: '配置遗漏'}})
  fireEvent.change(screen.getByLabelText('解决办法'), {target: {value: '补齐配置后拨测'}})
  vi.mocked(workspace.saveExperience).mockResolvedValue(1)
  vi.mocked(workspace.experiences).mockResolvedValue([{id: 1, revision: 1, updated: 1, symptom: '告警或错误', topic: '告警或错误', cause: '配置遗漏', solution: '补齐配置后拨测'}])
  fireEvent.click(screen.getByText('保存经验'))
  await screen.findByText('补齐配置后拨测', {selector: 'dd'})
  expect(workspace.saveExperience).toHaveBeenCalledWith(expect.objectContaining({id: null, topic: '告警或错误', cause: '配置遗漏'}))
  expect(workspace.experiences).toHaveBeenCalledWith('告警或错误', '', 0)
  expect(workspace.guides).toHaveBeenCalledWith('告警或错误', '')
  fireEvent.click(screen.getByRole('dialog', {name: '故障经验库'}).querySelector('button')!)
  await screen.findByText(/上次原因 · 配置遗漏/)
  fireEvent.click(screen.getByText('定位行 90'))
  await screen.findByText('sample warning')
  expect(workspace.callEvents).toHaveBeenLastCalledWith(expect.any(Number), 4, true, 1)
})

test('opens ordinary FreeSWITCH logs without treating the first line as SIP', async () => {
  vi.mocked(workspace.cancelSignaling).mockResolvedValue()
  vi.mocked(workspace.signaling).mockRejectedValue('no_sip')
  vi.mocked(workspace.openLogs).mockResolvedValue()
  vi.mocked(workspace.closeLogs).mockResolvedValue()
  vi.mocked(workspace.logPage).mockResolvedValue({
    version: '0.1.0', events: [], scanned: '0', lines: 0, issues: 0, recognized: 0, more: false, coverage: 'empty',
  })
  render(<App />)
  fireEvent.click(await screen.findByText('更多'))
  fireEvent.click(screen.getByText('SIP / SDP'))
  await screen.findByText('未找到 SIP 报文')
  expect(screen.getByText('打开通话追踪')).toBeTruthy()
  expect(workspace.signaling).toHaveBeenCalledWith(expect.any(Number), 1, 1, 'trace', '0')
  expect(screen.queryByText(/SIP 头字段/)).toBeNull()
  fireEvent.click(screen.getByText('查看 FreeSWITCH 日志'))
  await waitFor(() => expect(workspace.openLogs).toHaveBeenCalled())
})

test('tracks one Call-ID, jumps to a response and returns to the original message', async () => {
  vi.mocked(workspace.cancelSignaling).mockResolvedValue()
  vi.mocked(workspace.signaling).mockImplementation(async (_id,_case,_artifact,_mode,offset) => ({
    version:'1', span:{start:offset,end:'400'}, more:false, sdp:null,
    sip:{start_line:offset === '0' ? 'INVITE sip:test SIP/2.0' : 'SIP/2.0 486 Busy Here',
      call_id:'demo',method:null,status:null,headers:[],cseq:null,branch:null,from_tag:null,to_tag:null,body:null,content_type:null,issues:[]}
  }))
  const row = {ordinal:1, offset:'0', start:'0', method:'INVITE', cseq:1, status:null, transaction:1, dialog:null, repeat_of:null, uncertain:false}
  vi.mocked(workspace.sipFlow).mockResolvedValue({scanned:3, skipped:0, stopped:null,
    events:[row,{...row, ordinal:3, offset:'210', start:'210', status:486, dialog:1}]})
  render(<App />)
  fireEvent.click(await screen.findByText('更多'))
  fireEvent.click(screen.getByText('SIP / SDP'))
  fireEvent.click(await screen.findByText('追踪 SIP 信令'))
  fireEvent.click(await screen.findByText('响应 486'))
  await screen.findByText('SIP/2.0 486 Busy Here')
  expect(workspace.sipFlow).toHaveBeenCalledWith(expect.any(Number),1,1,'trace','demo')
  fireEvent.click(screen.getByText('返回逐条浏览'))
  await screen.findByText('INVITE sip:test SIP/2.0')
})

test('opens session direction evidence from an audio section', async () => {
  const span = {start:'80', end:'92'}
  vi.mocked(workspace.cancelSignaling).mockResolvedValue()
  vi.mocked(workspace.signaling).mockResolvedValue({
    version:'0.1.0', span:{start:'0',end:'120'}, more:false, sip:null,
    sdp:{issues:[], session:[{name:'a',value:'recvonly',span}],media:[{
      kind:'audio', port:0, protocol:'RTP/AVP',formats:['0'],fields:[],
      declaration:{name:'m',value:'audio 0 RTP/AVP 0',span:{start:'92',end:'120'}},
      audio:{direction:'仅接收', direction_field:{session:true,index:0},connection:null,multiple_connections:false}
    }]}
  })
  vi.mocked(workspace.preview).mockResolvedValue({...span,offset:'80',text:'a=recvonly',hex:'61'})
  render(<App />)
  fireEvent.click(await screen.findByText('更多'))
  fireEvent.click(screen.getByText('SIP / SDP'))
  fireEvent.click(await screen.findByText('会话级 · 仅接收'))
  await screen.findByText('a=recvonly')
  expect(workspace.preview).toHaveBeenCalledWith(1,1,'80','92')
})

test('selects a SIP boundary and previews exactly one SDP attribute', async () => {
  vi.mocked(workspace.cancelSignaling).mockResolvedValue()
  const span = { start: '566', end: '589' }
  const attribute = { name: 'a', value: 'rtpmap:96 VP8/90000', span }
  vi.mocked(workspace.signaling).mockResolvedValue({
    version: '0.1.0', span: { start: '0', end: '589' }, more: false,
    sip: { start_line: 'SIP/2.0 200 OK', method: null, status: 200, headers: [],
      call_id: 'sample', cseq: null, branch: null, from_tag: null, to_tag: null,
      content_type: 'application/sdp', body: {start: '345', end: '589'}, issues: [] },
    sdp: { session: [], issues: [], media: [{kind: 'video', port: 0, protocol: 'RTP/AVP',
      formats: ['96'], declaration: {name: 'm', value: 'video 0 RTP/AVP 96', span: {start: '510', end: '530'}},
      fields: [attribute]}] },
  })
  vi.mocked(workspace.preview).mockResolvedValue({offset: '566', end: '589', text: 'a=rtpmap:96 VP8/90000', hex: '61'})
  render(<App />)
  fireEvent.click(await screen.findByText('更多'))
  fireEvent.click(screen.getByText('SIP / SDP'))
  await screen.findByText('SIP/2.0 200 OK')
  fireEvent.change(screen.getByLabelText('报文边界'), {target: {value: 'single'}})
  expect(workspace.signaling).toHaveBeenLastCalledWith(expect.any(Number), 1, 1, 'single', '0')
  fireEvent.click(await screen.findByText(attribute.value))
  await screen.findByText('a=rtpmap:96 VP8/90000')
  expect(workspace.preview).toHaveBeenCalledWith(1, 1, '566', '589')
  expect(screen.getByText('下一页', {selector: '.preview button'}).hasAttribute('disabled')).toBe(true)
})

test('opens a scoped log view, filters by UUID and seeks to the original byte', async () => {
  vi.mocked(workspace.openLogs).mockResolvedValue()
  vi.mocked(workspace.closeLogs).mockResolvedValue()
  const uuid = 'aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa'
  vi.mocked(workspace.logPage).mockResolvedValue({
    version: '0.1.0', lines: 3, issues: 0, recognized: 2, scanned: '112', more: false, coverage: 'complete',
    events: [{line: 2, last_line: 3, start: '42', end: '112', timestamp: '2026-01-01 00:00:00',
      utc_ns: null, level: 'ERR', location: 'switch_channel.c:24', uuid, message: 'user=7001',
      shortened: false, issues: []}],
  })
  vi.mocked(workspace.preview).mockResolvedValue({offset: '42', end: '112', text: 'raw evidence', hex: '72'})
  render(<App />)
  fireEvent.click(await screen.findByText('更多'))
  fireEvent.click(screen.getByText('解析日志'))
  expect(await screen.findByText(/时区未知/)).toBeTruthy()
  fireEvent.change(screen.getByLabelText('电话号码或分机号'), {target: {value: '7001'}})
  fireEvent.click(screen.getByText('筛选'))
  await screen.findByText('7001', {selector: 'mark'})
  expect(workspace.openLogs).toHaveBeenLastCalledWith(
    expect.any(Number), 1, 1, expect.objectContaining({phone: '7001', uuid: ''}))
  fireEvent.click(screen.getByText(uuid))
  await waitFor(() => expect(workspace.openLogs).toHaveBeenLastCalledWith(
    expect.any(Number), 1, 1, expect.objectContaining({uuid, phone: '', keyword: '', level: ''})))
  fireEvent.click(screen.getByText('返回筛选结果首页'))
  await screen.findByText('7001', {selector: 'mark'})
  fireEvent.click(await screen.findByText('行 2–3'))
  await screen.findByText('raw evidence')
  expect(workspace.preview).toHaveBeenCalledWith(1, 1, '42', '112')
  expect(screen.getByText('上一页', {selector: '.preview button'}).hasAttribute('disabled')).toBe(true)
})

test('creates a case in the offline workspace', async () => {
  vi.mocked(workspace.cases).mockResolvedValueOnce([])
  vi.mocked(workspace.create).mockResolvedValue(1)
  render(<App />)
  expect(screen.getByText('离线模式')).toBeTruthy()
  fireEvent.click(screen.getByText('创建案例'))
  const input = screen.getByLabelText('案例名称')
  fireEvent.change(input, { target: { value: item.title } })
  fireEvent.submit(input.closest('form')!)
  await screen.findByText('sample.log')
  expect(workspace.create).toHaveBeenCalledWith(item.title)
})

test('requests just the selected preview page and handles integrity errors', async () => {
  vi.mocked(workspace.preview).mockResolvedValueOnce({ offset: '0', end: '16384', text: 'sample', hex: '73' })
    .mockRejectedValueOnce('integrity')
  render(<App />)
  fireEvent.click(await screen.findByText('更多'))
  fireEvent.click(screen.getByText('预览'))
  await screen.findByText('sample')
  fireEvent.click(screen.getByText('下一页'))
  expect(workspace.preview).toHaveBeenLastCalledWith(1, 1, '16384', undefined)
  expect((await screen.findByRole('alert')).textContent).toContain('SHA-256')
})

test('imports and cancels the running job', async () => {
  vi.mocked(workspace.jobs).mockResolvedValueOnce([]).mockResolvedValue([{...job, state: 'copying', artifact: null}])
  vi.mocked(workspace.importFile).mockResolvedValue(2)
  vi.mocked(workspace.cancel).mockResolvedValue()
  render(<App />)
  fireEvent.click(await screen.findByRole('button', { name: /导入文件/ }))
  fireEvent.click(await screen.findByRole('button', { name: '取消' }))
  await waitFor(() => expect(workspace.cancel).toHaveBeenCalledWith(2))
})
