# 本地数据模型与迁移

## 1.0 工作区备份

应用本地数据目录默认为 `%LOCALAPPDATA%\com.telecomtoolbox.desktop`。初始工作区为 workspace。恢复先写入新的 restored-… 子目录，校验两个 SQLite 快照的 SHA-256、迁移版本、quick_check、外键及已登记副本的长度与摘要，成功后原子更新 active-workspace.txt，重启生效。原目录保留。若需撤回首次恢复，先退出并备份当前目录，将指针文件改名留存即可回到默认工作区。多次恢复请按对应备份重新恢复。

备份使用 VACUUM INTO 保存 workspace.sqlite 和 experiences.sqlite，按 artifacts 复制已登记文件，最后写入 toolbox-backup-v1.txt。索引可重建，不包含未登记文件和外部导出报告。摘要只能帮助检测损坏，无法证明来源可信。仅恢复自己保管的备份。

## Phase 1 落地范围

[初始迁移](../crates/storage-sqlite/migrations/001_initial.sql) 为当前实现依据。下表包含后续分析阶段的规划字段。初始版本实现 cases、jobs、artifacts、artifact_imports 和 schema_migrations。归档状态用 archived 表示，jobs 保存原始文件名、字节数和进度，artifact_imports 用任务 ID 关联导入记录，数据库省略源路径。待分析阶段再引入文件类型与分析快照。

每个工作区只允许一个进程打开，单个后台任务以 256 KiB 缓冲区复制并计算 SHA-256。独立读连接按降序 ID 游标每页最多读取 100 行。任务在复制或校验时接受取消，数据库提交后以最终状态为准。同案例内的相同字节数及摘要只保留一份经复核的副本。首次预览流式校验，Windows 上保留最近一份已验证的只读句柄，拒绝写入及删除共享。切换文件后重新校验。

异常退出后，启动恢复将未完成任务标为中断，清理任务关联的临时文件。已发布但未提交的副本保留原位置，逻辑隔离并标记 orphan。文件清单按需检查缺失副本，预览拒绝完整性异常。初始迁移在事务内登记校验值，未知版本与校验不符的库拒绝打开。首次跨版本升级时须落实下文的备份恢复策略。

## 个人故障经验

工作区独立的 experiences.sqlite 首次使用时按 [经验库初始迁移](../crates/storage-sqlite/migrations/experiences_001.sql) 在事务内初始化，单独校验 user_version 和结构脚本摘要。库内为本机明文，属于需备份的用户数据。记录包含类型、现象、原因、解决办法、更新时间、ID 和编辑版本。更新按 ID 与编辑版本检查冲突，按更新时间倒序分页，每页十条，额外读取一条判断下一页。经验跨案例共享，与分析缓存和内置知识包独立。

## 通话追踪缓存

numbers-v1 将带 UUID 记录正文中的 3 至 32 位连续 ASCII 数字加入 lookup，body_hits 记录仅正文匹配时的首次证据位置。保留前导零，数字串不参与通道归并。每条事件最多索引 4096 个不同数字串，单份索引最多 100 万个通道与数字串组合，超限返回 number_limit。正文数字可能包含敏感标识，缓存与原件应同等保护。

事件页格式 pages-v2 在完成通道归并后对关键事件记录两个从零开始的页号，依次为全部关联日志页和流程图页。内存索引与 SQLite 使用相同的定位方式，旧索引首次打开自动重建。

每份原件在工作区下使用独立的 `call-cache-v1/<managed_key>.sqlite`。这是可重建的派生数据，不修改案例库版本或既有迁移。索引结构见 [call_cache.sql](../crates/storage-sqlite/src/call_cache.sql)。结构不兼容时使用新目录版本，旧目录不自动删除。解析、关联或投影语义变化需更新 [FORMAT](../apps/desktop/src-tauri/src/call_store.rs)。

- manifest 保存案例、原件 ID、SHA-256、长度、格式标识及覆盖计数。只有指纹匹配且原件已验证才可复用。summaries 按组存放摘要，lookup 以号码或 UUID 和组 ID 建联合主键，sip-ids-v2 将每通道前四个 Call-ID 纳入查询索引，在摘要中存储来源行、全部日志页和流程图页，信令追踪查询结果只在当前窗口使用。stages-v3 增加通道应答至挂断的毫秒间隔，windows 保存每通道首末有效日志的本地日期和时间，以儒略日编号乘以每日毫秒数再加当日毫秒数，十进制文本存储。首末倒序时跳过该时间窗。body_hits 仅保存非直接号码命中。execution-v3 在每通道摘要保存执行步骤、应用调用标志、序号、总数及独立的首条挂断证据。末次桥接失败之前尚未匹配结果的最近 bridge 调用和失败后首条成功记录保存流程图页码。排查优先级在查询时重新计算。每通道超过 48 步时保留前 32 和后 16 步。定位页按合并后的全部关联日志每 50 条计算。旧缓存按格式标识自动重建。
- spans 按组、视图和页号存放每页最多 50 条原文范围、行号与事件分类。完整日志正文不写入缓存库。号码、通道名等摘要是本地明文，归档仍保留，缓存会增加磁盘占用。
- 导入完成后后台预建，后续按需补建。一次仅允许一次重建，独立只读句柄用于扫描。单事务发布全部摘要、查找键、时间窗、事件页及清单。取消、写入失败或进程中断时未提交内容不可见。缓存不可用时允许退回内存索引，原件校验失败时禁止复用。
- 当前追踪会话按最近使用顺序保留 8 页已解码详情。切换文件、关闭窗口或重新构建会释放旧页。无额外服务、网络或环境依赖。

## 长期模型

每个工作区独立保存案例库、经验库和托管原件。案例内实体采用可用复合外键约束的案例作用域标识。案例库使用 WAL，写入串行化，读连接独立。备份流程见上文。

| 表 | 主要字段与约束 |
| --- | --- |
| `cases` | `id`, `title`, `state`, `created_at`, `updated_at` |
| `artifacts` | `case_id`, `id`, `kind`, `size_bytes`, `sha256`, `managed_key`, `state`。同案例内可基于长度和摘要复用内容 |
| `artifact_imports` | `case_id`, `artifact_id`, `id`, `original_name`, `source_path`（可选敏感元数据）, `imported_at` |
| `jobs` | `case_id`, `id`, `kind`, `state`, `progress`, `error_code` |
| `analysis_runs` | `case_id`, `id`, `state`, `config_json`, `version_manifest`, `created_at`, `completed_at` |
| `run_inputs` | `case_id`, `run_id`, `artifact_id`, `role`, `coverage_json` |
| `observations` | `case_id`, `run_id`, `id`, `kind`, `time_utc_ns`（可空）, `source_order`, `payload_json` |
| `source_spans` | `case_id`, `run_id`, `id`, `artifact_id`, `start_byte`, `end_byte`, `line_number` 或 `packet_number`（可空） |
| `observation_spans` | 同案例、同运行的 `observation_id`, `span_id`, `ordinal` |
| `call_legs` / `call_edges` | 运行内呼叫腿与候选关联边。边保存理由、置信度和两端腿 ID |
| `findings` | 运行内 `id`, `rule_id`, `rule_version`, `classification`, `severity`, `reason_code`, `details_json` |
| `edge_evidence` / `finding_evidence` | 同运行内连接关联边或诊断结论到观察项，保存 `role` |
| `schema_migrations` | `version`, `name`, `checksum`, `applied_at` |

范围是 0 基半开字节区间，行号与包序号从 1 开始。外键约束保证定位属于同运行输入，写入端校验范围落在原件长度内。SQLite 整数存储非负字节偏移，超出有符号 64 位范围时报显式错误。索引覆盖案例列表、运行内 `(time_utc_ns, source_order, id)`、消息关联键和反向证据查询。稳定分页明确空时间排序。

## 导入与提交

先记录导入任务，流式复制到托管目录的临时文件并计算摘要。持有源文件读取句柄，拒绝无法稳定读取的输入。关闭并校验临时文件后，在同卷提交至新托管路径，再提交数据库清单和任务状态。文件与 SQLite 分别提交，启动恢复根据任务与清单核对孤立文件和缺失文件。仅自动清理由应用标识的临时文件。未登记的最终原件隔离并提示人工处置。

运行的批量写入始终带 `run_id`。分页、诊断查看和报告只读取已完成快照。取消或失败后保留任务状态及原因，部分结果不可误作已发布结果。重跑创建独立运行。证据预览在原件缺失或完整性校验失败时返回错误，禁止从原路径自动替换。

## 迁移

- 将编号 SQL 随应用嵌入，已发布迁移及校验值保持不变。每次升级先独占应用写入并创建数据库备份，随后在迁移事务内执行 SQL、校验外键并登记版本及校验值。耗时重建在升级前检查可用空间。
- 失败回滚当前迁移事务并停在维护状态，提供诊断和备份位置。未知较新版本或校验不一致时阻止写入和迁移。恢复备份使用新路径或经确认后替换。
- 测试全新安装、逐版本升级、旧库直升、失败回滚、备份恢复及未知新版。结构迁移与分析重跑分别版本化。

health-v1 在派生索引库增加单行 health 表，在同一事务中与 manifest 和通道摘要一起发布。格式标识变化后旧缓存重建，案例库不变。只保存计数、前十排行和样例行号、字节区间及可用的通道 UUID，不保存告警正文。不可写时沿用内存索引。

issues-v1 在派生索引库增加 call_issues 表，主键为筛选键和候选组 ID。按组去重后与摘要、时间窗口和健康统计一起原子发布。新格式首次查询时重建旧索引。筛选在统计总数和分页前执行，SQLite 和内存使用相同的分组判定。分页仍只读取当页最多 25 组摘要。

system-v2 在 health 载荷中增加九类系统异常的计数、排查提示及样例位置。每类最多六条样例，保留行号、字节范围、有效时间、级别、源码位置和可选 UUID。此字段不存储脚本路径、SQL 正文或网关名称。与通话索引同步重建，不改变案例数据库。

execution-v3 在通道合并后计算执行步骤所属时间线页。每页 50 个关键节点，第 51 个关键节点之前的执行细节保留在第一页。原文定位仍按全部关联日志页码计算。

