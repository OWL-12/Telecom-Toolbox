# 离线解析契约

每个 `ParseSource<T>` 接受 Rust 字节流、`SourceContext`、`ParseLimits` 和取消信号，通过有背压的 sink 输出 `Observation<T>`、`ParseIssue` 及最终 `Coverage`。输出携带来源、解析器版本与读取顺序。定位以原始字节为准，解码后的字符索引只用于展示。

| 类型 | 接收与输出 | 失败与覆盖 |
| --- | --- | --- |
| FreeSWITCH | 增量读取行，接受 CRLF/LF 和末尾无换行。提取时间文本、级别、通道 UUID 和载荷。默认 UTF-8，显式编码选择纳入运行配置 | 未识别行保留定位。坏编码记录替代显示及警告。多行事件按配置合并并保留跨度。无时区时保留未知，显式指定时区后才换算 |
| SIP | 由上游提供报文边界或有界字节块。提取起始行、重复头字段、`Call-ID`、`CSeq`、Via branch、From/To tag、正文位置 | 保留重复头、原始顺序和字节范围。按字节计算 Content-Length，冲突或截断标记为问题。缺少长度时，有可靠消息边界才消耗剩余正文 |
| SDP | 输入显式 SDP 正文及来源映射。输出会话字段、媒体段、连接地址和属性。保留未知属性、重复字段与媒体作用域 | 正文缺失与内容无效分别表示。只在标准化媒体类型为 `application/sdp` 且边界已知时从 SIP 自动解析 |
| PCAP | 流式读取 classic pcap 与 pcapng。识别字节序、时间精度和接口，每个 pcapng section 重置接口表。输出捕获序号、时间、caplen、wirelen 和已支持协议元数据 | 首版支持 Ethernet、IPv4/IPv6、完整未分片 UDP 的明文 SIP。无法识别的链路层、分片、加密流量和截断显式计入覆盖缺口。无可信时间戳时保留未知 |

`SourceSpan` 含 `artifact_id`、`start_byte`、`end_byte`、可选行号或包序号。PCAP 内嵌 SIP、SIP 内嵌 SDP 通过来源映射定位回原件字节。非连续来源保留有序区间列表，不能可靠映射时显式记录缺口。

每种 parser 设置行长、报文、捕获记录、输出缓冲和问题计数上限。初始预算为日志行 1 MiB、SIP 报文 1 MiB、捕获记录或块 16 MiB、每运行保留前 1000 条问题明细并持续累计总数。超限只在可信边界继续，不能重新同步时结束该源的解析并返回已处理范围。字节计数与分配前校验溢出、声明长度和实际可用字节。任务取消记录未覆盖范围。Phase 2–4 按样本验证并版本化调整限额。

`ParseIssue` 区分 `malformed`、`truncated`、`unsupported`、`limit_exceeded`、`io_error` 和 `cancelled`。覆盖摘要区分完整、部分、无可用数据，包含处理范围、跳过原因及时间覆盖（能确认时）。相同输入、版本与配置产生稳定输出顺序及定位。

