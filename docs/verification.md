# 验证入口与测试样本

## Phase 3 信令测试

Full 包含 SIP 分帧与头字段、SDP 媒体作用域、原件区间回读及前端模拟 IPC 测试。[合成样本](../fixtures/sip/multimedia/input.sip) 使用 UTF-8 与 CRLF，Git 按字节保留。集成测试校验样本长度与 SHA-256，经临时数据库导入后解析 INVITE 和后续 200 OK。视频属性原文的 [566, 589) 字节应包含完整 CRLF，下一条响应从 589 开始。错误分支覆盖截断、冲突长度、未知边界、重复类型、无效正文和限额。

## Phase 0 验证入口

运行 `pwsh -NoProfile -File scripts/verify.ps1 -Mode Full -Offline`。当前实现遇到首个失败时返回非零退出码，后续步骤视为阻塞。Full 还会构建嵌入本地前端的调试版 EXE。Offline 使用现有工具链及已准备的依赖缓存，网络隔离验收需要额外的系统环境。Release 的安装验收门禁待 Phase 7 落实。

入口 `pwsh -NoProfile -File scripts/verify.ps1 -Mode Quick|Full|Release [-Offline]`，其中管道符表示选一项，默认 `Quick`。脚本从自身位置定位项目根目录，支持带空格和中文的路径。按顺序运行并汇总各检查状态。某步骤的前置条件失败时标为 `blocked`。脚本检查原生命令退出码，任何必需检查失败或阻塞以非零结束。输出工具版本、步骤耗时及结果。临时数据库、报告和性能文件写到专用临时目录，日志不含原始报文或本地案例路径。

| 模式 | 验证 |
| --- | --- |
| Quick | 环境版本；`cargo fmt --all -- --check`；`cargo clippy --workspace --all-targets --locked -- -D warnings`；`pnpm --filter @telecom-toolbox/desktop run typecheck` |
| Full | 全部 Quick，以及 `cargo test --workspace --locked`、`pnpm --filter @telecom-toolbox/desktop run test`（`vitest run`）、桌面前端 `build`、依赖边界检查、样本清单校验 |
| Release | 全部 Full，以及锁定依赖的 `tauri build`、安装包清单和 Windows 10/11 断网冒烟。手动或 VM 环节使用版本化清单记录证据，缺失时标为 blocked |
| Offline | Cargo 使用离线模式。构建前检查 pnpm 安装产物、Cargo 缓存及打包工具缓存。缺项报错。验证脚本本身不安装、不下载；实际无出站用断网 VM 和系统观测验收 |

CI 运行 Full，发布候选运行 Release。调用工具的引导与依赖预热为独立步骤。Rust 单元测试覆盖纯逻辑，crate 集成测试验证 SQLite、解析重放、取消和恢复。Vitest + React Testing Library 测试分页、加载、取消、错误和证据交互，jsdom 处理 DOM 模拟。Tauri capability、WebView 和安装行为由 Windows 冒烟负责。

## 样本

`fixtures/{freeswitch,sip,sdp,pcap,scenarios}/<fixture-id>/` 存输入、`manifest.json` 和 `expected.json`。清单含标识、来源和使用许可、格式、大小、SHA-256、生成器与种子或脱敏记录、预期字节范围以及预期问题和覆盖。文本样本按原始字节保管，防止 Git 换行转换破坏偏移。样本使用合成内容或已授权、完成脱敏的最小片段。脱敏后重新核对 SDP 与 SIP 长度、PCAP 长度、定位及关联关系。

固定样本覆盖边界、截断、未知格式、时钟偏差、重复导入及旧库迁移。断言按稳定顺序比较语义字段和证据定位，时间、机器路径及随机 ID 使用固定种子或规范化。更新期望文件必须审查语义变化，默认验证只读样本。

大型样本在临时目录用固定种子流式生成。Phase 2 初始指标为 2 GiB 合成日志、后端工作集增量不超过 256 MiB，并记录吞吐、首屏耗时、前端分页响应字节数和测试机规格。Phase 4 增加大抓包同类基准。先用实测确认机器和测量方法，再固定吞吐门槛。抓包测试使用静态文件。


## 知识库专项验证

当前可独立运行 `node --test scripts/knowledge/knowledge.test.mjs`，覆盖来源索引、装载、版本筛选和合成日志画像。Full 已包含这项测试。详情见 [知识库](knowledge/README.md)。

## Phase 1 验证

应用层以 64 MiB 合成流检查缓冲上限和取消信号，使用返回 StorageFull 的写入器模拟空间不足。存储集成测试在临时目录验证重启、重复导入、源文件保护、缺失与篡改、分页、归档、版本保护和中断恢复。中断场景通过构造残留任务、临时文件和未提交副本重放。前端测试模拟 IPC，覆盖新建案例、导入取消、翻页及校验错误。桌面冒烟检查真实 WebView 启动和新建弹窗。

## Phase 2 日志基线

Full 包含流式解析边界测试、临时数据库重启后的中文多行日志原文回跳和模拟 IPC 的前端筛选测试。桌面实机冒烟覆盖窗口及离线工作区加载。大文件基准单独运行 `cargo run --offline --locked --release -p parser-freeswitch --example baseline`。程序按固定内容生成 2 GiB 临时文件，每行 1024 字节，合计 2,097,152 行，先重读核对 SHA-256，再按每页 100 条遍历。测量跳过样本生成，允许系统文件缓存。

本次环境为 Windows build 26300，AMD64 Family 25 Model 117，16 个逻辑处理器，Rust 1.94.0 MSVC release。独立运行 `target/release/examples/baseline.exe`，每 50 ms 采样进程 PeakWorkingSet64。结果如下。

| 指标 | 实测值 |
| --- | --- |
| 首页含完整性校验及序列化 | 2.435 秒 |
| 校验后首页及序列化 | 2.94 毫秒 |
| 第一页 JSON 大小 | 117,490 字节 |
| 遍历耗时与吞吐 | 9.05 秒，226.30 MiB/s |
| 基准进程峰值工作集 | 6,049,792 字节，低于 256 MiB 增量预算 |

该基准覆盖 Rust 解析及首页 JSON 序列化。Tauri 进程、WebView 渲染、SQLite 导入和真实现场日志的性能需分别测量。
