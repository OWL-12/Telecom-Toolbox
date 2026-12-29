# Telecom Toolbox 知识库

[来源清单](sources.yaml) · [FreeSWITCH 笔记](notes/freeswitch.md) · [原件归档约定](raw/README.md) · [FreeSWITCH v0.1.0 知识包](../../knowledge/freeswitch/pack.json)

## 内置排障参考

[guides.json](../../knowledge/freeswitch/guides.json) 独立发布版本 v1.1.0，共 23 条中文排查建议。每条含唯一 ID、匹配类型、现象、可能原因、核对证据、处理建议、复测方法和来源 ID。出处复用 pack.json 的 sources 或 guides.json 的媒体参考目录，主要参考 [挂断原因表](https://developer.signalwire.com/freeswitch/reference/hangup-causes/) 和 [呼叫建立失败排查](https://developer.signalwire.com/freeswitch/troubleshooting/call-setup/)。处置及复测为项目整理的建议，状态码为排查线索，具体方向与映射依赖版本、模块及呼叫腿。条目独立于已核验知识条目计数和诊断规则。

媒体参考依据 [RFC 3264](https://www.rfc-editor.org/rfc/rfc3264.html)、[RFC 8866](https://www.rfc-editor.org/rfc/rfc8866.html)、[RFC 3550](https://www.rfc-editor.org/rfc/rfc3550.html)、[RFC 3261](https://www.rfc-editor.org/rfc/rfc3261.html) 和 [RFC 4028](https://www.rfc-editor.org/rfc/rfc4028.html)。MEDIA_TIMEOUT 名称核对自本地 FreeSWITCH 1.10.13-dev 的 src/switch_channel.c 与 src/include/switch_types.h，版本取 configure.ac，源码副本无 Git 提交信息。

Rust 编译时嵌入，首次读取校验 ID、长度和来源，按故障类型精确匹配或按空白分词查找，最多 64 条。条目只读，校验失败时个人经验仍可单独读写。

## 数据与版本

| 字段 | 约定 |
| --- | --- |
| schema_version | 结构主版本，当前支持 1；无法识别时拒绝激活该包 |
| pack_version | 内容发布版本；同一版本发布后冻结，修订时升版并保留历史包 |
| component | 组件命名空间；后续为 SIP、RTP 增加独立包和验证定义 |
| sources / source_refs | 运行时来源目录及条目引用。URL 只作为出处元数据，本地验证不联网 |
| log_patterns | 字段画像与核验状态，实际生产解析仍由 Rust 解析 crate 实现 |
| hangup_causes | 原因及排查提示。映射带方向、上下文和版本范围 |
| channel_states / channel_transitions / state_anomalies | 枚举、示例边和异常排查提示 |
| rules | 稳定 ID、规则版本、结构化条件、原因假设、证据提示、适用版本及审阅状态 |

`sources.yaml` 使用 YAML 1.2 兼容的 JSON 表示，避免维护额外解析依赖。运行时包只保留最小引用索引。官方网页无公开版本号时标记 `unversioned-web`，源码引用使用固定 tag。两类来源均未复制原文。

## 验证与装载

开发验证使用项目现有 Node 24，零第三方依赖。执行 `node --test scripts/knowledge/knowledge.test.mjs`。脚本实现结构等效校验和本地参考加载器，负责维护知识包边界契约。应用整合时在 Rust 组合层复现该契约，通过已有 diagnostics 接口消费结构化条件，将包版本写入运行清单。

本地装载读入有界 JSON 并返回错误列表，路径指出字段或记录。候选包有任何校验错误时不激活，应继续使用上次有效快照或禁用该组件知识包。历史分析快照保留其原包版本。版本范围为完整数字三段闭区间；未知版本与尚未声明支持的补丁默认无适用规则。升级先离线校验再整体切换；数据结构变更提供向前迁移并另存，保留原包用于回退。

条件为同一通道上的有序观察序列，时间窗使用可比较的时间。生产系统须在案例及采集来源内先限定通道关联，并将每条观察绑定原始字节位置。规则草案只可显式用于测试，默认不激活。没有覆盖数据时禁止凭缺失日志判断故障。置信等级描述证据解释力，与 severity 和诊断分类独立。

## 核验状态

- 30 条引用已核验的参考条目，含 5 个日志知识条目、3 个挂断原因、14 个状态或哨兵、7 条示例边和 1 条异常提示。发布计数以测试核对的口径为准。
- 日志画像 `log.layout`、`log.timestamp`、`log.anomaly` 待用不同 logger 和版本的实际脱敏输出复核。
- 诊断草案 `fs.timer-expire-after-routing` 待核验计时器类型与日志可见性，`fs.sip-408-with-timer-cause` 待核验事务关联、响应方向与缺失覆盖。
- 尚无经实际 FreeSWITCH 运行验证并启用的故障诊断规则。


## 验证结果

Node v24.14.1 本地验证通过 13 项。日志验证使用合成画像，涵盖精确字节范围、缺失 UUID、时间偏移、日志级别、未知原因及多行关联。装载验证涵盖来源、无效规则、重复 ID、包大小、未知结构版本、版本兼容和本地文件缺失。测试未运行 FreeSWITCH 进程。

[系统异常来源](notes/system.md) 记录内置 Rust 系统异常识别规则的版本和源码位置。
