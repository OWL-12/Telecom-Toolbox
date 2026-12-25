import metadata from '../package.json'

export function App() {
  return (
    <div className="workspace">
      <header>
        <span className="mark" aria-hidden="true"><i /><i /><i /><i /><i /></span>
        Telecom Toolbox
        <span className="status">离线模式</span>
      </header>
      <main>
        <div className="signal" aria-hidden="true">
          {[10, 18, 42, 26, 62, 84, 40, 26, 46, 18, 10].map((height, index) =>
            <i key={index} style={{ height }} />)}
        </div>
        <h1>本地工作区</h1>
        <p>当前为桌面基础版，案例导入和分析功能尚未开放。</p>
        <details>
          <summary>关于 Telecom Toolbox</summary>
          <p>版本 {metadata.version} · 本地运行，无需登录</p>
        </details>
      </main>
    </div>
  )
}
