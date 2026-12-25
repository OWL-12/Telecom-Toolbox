# 本地数据模型与迁移

## Phase 1 落地范围

[初始迁移](../crates/storage-sqlite/migrations/001_initial.sql) 为当前实现依据。下表包含后续分析阶段的规划字段。初始版本实现 cases、jobs、artifacts、artifact_imports 和 schema_migrations。归档状态用 archived 表示，jobs 保存原始文件名、字节数和进度，artifact_imports 用任务 ID 关联导入记录，数据库省略源路径。待分析阶段再引入文件类型与分析快照。

每个工作区只允许一个进程打开，单个后台任务以 256 KiB 缓冲区复制并计算 SHA-256。独立读连接按降序 ID 游标每页最多读取 100 行。任务在复制或校验时接受取消，数据库提交后以最终状态为准。同案例内的相同字节数及摘要只保留一份经复核的副本。首次预览流式校验，Windows 上保留最近一份已验证的只读句柄，拒绝写入及删除共享。切换文件后重新校验。

异常退出后，启动恢复将未完成任务标为中断，清理任务关联的临时文件。已发布但未提交的副本保留原位置，逻辑隔离并标记 orphan。文件清单按需检查缺失副本，预览拒绝完整性异常。初始迁移在事务内登记校验值，未知版本与校验不符的库拒绝打开。首次跨版本升级时须落实下文的备份恢复策略。

## 长期模型

每用户应用数据目录保存一个 SQLite 数据库和托管原件目录。案例内实体采用可用复合外键约束的案例作用域标识。所有写入经后端单写入队列，读连接独立。每个连接开启外键和有限 busy timeout。使用 WAL，实际备份走 SQLite 备份 API，并记录备份时可见的原件清单。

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

