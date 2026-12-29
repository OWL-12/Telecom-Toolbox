# 架构与模块边界

## 拟建目录

```text
Cargo.toml                  # workspace，包含 desktop 和 crates
Cargo.lock
rust-toolchain.toml
package.json
pnpm-workspace.yaml
pnpm-lock.yaml
apps/desktop/
  package.json
  src/
    features/
    ipc/
  src-tauri/
    src/
    capabilities/
    tauri.conf.json
crates/
  domain/
  application/
  storage-sqlite/
    migrations/
  parser-freeswitch/
  parser-sip/
  parser-sdp/
  parser-pcap/
  correlation/
  diagnostics/
  report/
scripts/
fixtures/
docs/
```

各阶段按需创建 crate。测试辅助数据保存在 fixtures，Rust 集成测试放在对应 crate 的 tests。以下为接口草案，Phase 0 只建空壳与验证入口。

| 模块 | 职责 | 主要接口 |
| --- | --- | --- |
| 案例管理 | 案例创建、元数据、归档 | `create_case`, `list_cases`, `archive_case` |
| 文件导入 | 本地选择、流式复制与校验、导入任务 | `enqueue_import`, `cancel_job`, `get_job` |
| FreeSWITCH 日志 | 提取日志事件、时间和通道标识 | `ParseSource<LogEvent>` |
| SIP/SDP | 独立解析消息与会话描述 | `ParseSource<SipMessage>`, `ParseSource<SdpDescription>` |
| PCAP | 离线读取捕获记录，保留帧定位与解码覆盖 | `ParseSource<CaptureFrame>` |
| 呼叫关联 | 形成呼叫腿、对话和可解释的关联边 | `Correlator::run` |
| 诊断规则 | 按确定的输入与版本产生结论 | `Rule::evaluate`, `DiagnosticEngine::run` |
| 报告 | 根据已提交的分析快照生成本地报告 | `ReportRenderer::render`, `export_report` |
| 本地数据 | 案例、原件、分析事务、分页及证据读取 | `CaseRepository`, `RunRepository`, `ArtifactStore`, `read_evidence` |

## 依赖方向

| 调用方 | 允许的项目内依赖 |
| --- | --- |
| `domain` | 无。存放标识、定位、数据与领域错误 |
| 四个解析 crate、`correlation`、`diagnostics`、`report` | `domain` |
| `application` | `domain`。定义存储、调度及分析能力端口，组织用例 |
| `storage-sqlite` | `application`, `domain`。实现存储端口 |
| `apps/desktop/src-tauri` | 组合各实现与 `application`，完成依赖注入及 IPC 映射 |
| React | 仅本地 IPC DTO、组件状态和展示模型 |

桌面组合层提供适配器。应用用例编排 PCAP 解码产物到 SIP，以及 SIP 正文到 SDP 的流向，解析 crate 之间无横向依赖。编译期检查依赖图，业务 crate 可独立于 Tauri 执行测试。

## 运行边界

- IPC 采用 `schemaVersion`、稳定错误码、游标分页与有界预览。列表默认 100 行，上限 500 行，响应体预算 1 MiB，证据预览上限 64 KiB。游标绑定案例、运行、排序和过滤条件。偏移和纳秒值以十进制字符串跨 IPC。
- 分析任务由后端有界调度，长任务返回 `JobId`，进度通过低频事件或轮询获取。并行解析与单写者持久化解耦，支持取消。文件访问通过后端选取的文件句柄或已验证的 `ArtifactId`；前端传入的任意路径不直接用于读取。
- 仅加载随包发布的前端资源，Tauri capability 按命令授权，限制出站资源、远程导航、通用 shell 和文件系统插件。生产连网验收涵盖应用和 WebView 子进程。
- 报告先写入本地临时文件，再提交到用户选择的新路径。检测到目标存在时要求明确确认，HTML 报告转义输入且资源随报告发布。

## 默认决策与待验证项

| 决策 | 默认值与验证点 |
| --- | --- |
| 平台 | Windows 10 22H2、Windows 11 x64。Phase 0 确认测试机、Windows 10 维护条件及 ARM64 需求 |
| 原件 | 流式复制到应用托管目录。Phase 1 测试磁盘不足、文件锁和异常退出恢复 |
| SQLite | 优先 `rusqlite` bundled，Phase 0 验证 MSVC 构建并固定版本 |
| 安装 | Phase 7 优先 x64 NSIS，内嵌 WebView2 离线安装器。断网测试安装及运行，具体版本按发布记录固定 |
| 测试 | Vitest + React Testing Library + jsdom。共享 Vite 转换管线，适合组件与 IPC mock；真实 WebView、文件选择及安装走 Windows 冒烟 |
| 协议边界 | 首版捕获聚焦明文 UDP SIP。TCP 重组、TLS 解密和其他链路类型须另行验收，缺口通过覆盖状态表达 |
| 风险 | 日志格式差异、时间漂移和 B2BUA 跨腿标识缺失可能限制关联；原件复制增加磁盘用量；企业 WebView 策略须实机验证 |

[Tauri Windows 安装器文档](https://v2.tauri.app/distribute/windows-installer/) · [Vitest 版本迁移说明](https://vitest.dev/guide/migration/)

### 当前单通话报告边界

桌面端 preview_report 从当前会话的已完成查询生成 UTF-8 文本，限制 256 KiB。export_report 在选择路径前后核对会话内的通话 ID 和预览内容，前端不能指定写入路径。使用原生文件对话框选择新 .txt 文件，拒绝 UNC 路径。通过 tempfile 3.27 在目标目录写入临时文件，同步后用 persist_noclobber 提交，已存在的目标一律不覆盖。取消不创建报告，不自动上传。当前仅提供文本版。

