import { render, screen, fireEvent, cleanup, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { App } from './App'
import { workspace, type Job } from './ipc'

vi.mock('./ipc', async importOriginal => ({
  ...await importOriginal<typeof import('./ipc')>(),
  workspace: { cases: vi.fn(), create: vi.fn(), jobs: vi.fn(), importFile: vi.fn(),
    cancel: vi.fn(), preview: vi.fn(), archive: vi.fn(), openLogs: vi.fn(),
    logPage: vi.fn(), closeLogs: vi.fn(), signaling: vi.fn(), cancelSignaling: vi.fn() },
}))

const item = { id: 1, title: '实验案例', archived: false, files: 1 }
const job: Job = { id: 2, name: 'sample.log', size: '18000', state: 'completed', error: null,
  sha256: 'abc', progress: '18000', artifact: 1, created: 1 }

beforeEach(() => {
  vi.resetAllMocks()
  HTMLDialogElement.prototype.showModal = function () { this.open = true }
  HTMLDialogElement.prototype.close = function () { this.open = false }
  vi.mocked(workspace.cases).mockResolvedValue([item])
  vi.mocked(workspace.jobs).mockResolvedValue([job])
})
afterEach(cleanup)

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
  fireEvent.click(await screen.findByText('SIP / SDP'))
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
      utc_ns: null, level: 'ERR', location: 'switch_channel.c:24', uuid, message: 'sample payload',
      shortened: false, issues: []}],
  })
  vi.mocked(workspace.preview).mockResolvedValue({offset: '42', end: '112', text: 'raw evidence', hex: '72'})
  render(<App />)
  fireEvent.click(await screen.findByText('解析日志'))
  expect(await screen.findByText(/时区未知/)).toBeTruthy()
  fireEvent.click(screen.getByText(uuid))
  await waitFor(() => expect(workspace.openLogs).toHaveBeenLastCalledWith(
    expect.any(Number), 1, 1, expect.objectContaining({uuid})))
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
  fireEvent.click(await screen.findByText('预览'))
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
  fireEvent.click(await screen.findByText(/导入文件/))
  fireEvent.click(await screen.findByRole('button', { name: '取消' }))
  await waitFor(() => expect(workspace.cancel).toHaveBeenCalledWith(2))
})
