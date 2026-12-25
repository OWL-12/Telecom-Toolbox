# FreeSWITCH 来源笔记

- `toolbox` 日志级别和 UUID 筛选是独立维度。日志过滤会降低分析覆盖。 [The Diagnostic Toolbox](https://developer.signalwire.com/freeswitch/troubleshooting/toolbox)
- `core` console 与 logfile 可独立配置 UUID 前缀和日志过滤。 [Global Variables and Core Settings](https://developer.signalwire.com/freeswitch/configuration/core-settings)
- `causes` 附录提供原因编码和映射参考，也包含 FreeSWITCH 扩展编码。 [Hangup Cause Code Table](https://developer.signalwire.com/freeswitch/reference/hangup-causes)
- `setup` 把呼叫腿、SIP 原始响应及挂断原因放在同一上下文核对。 [Call-Setup Failures](https://developer.signalwire.com/freeswitch/troubleshooting/call-setup)
- `variables` last_bridge_hangup_cause 反映最近一次 B 腿的结束原因。多次桥接要区分先后。 [Channel Variables Catalog](https://developer.signalwire.com/freeswitch/reference/channel-variables)
- `cli` 已有 version 与 show channels 输出可辅助人工核对运行版本和活动通道。 [CLI and API Command Reference](https://developer.signalwire.com/freeswitch/reference/cli-and-api)
- `events` 按日志、事件及 CDR 的来源区分覆盖范围和用途。 [Events, CDR, and Logging](https://developer.signalwire.com/freeswitch/module-reference/event-handlers)
- `dptools` 拨号计划 respond 可生成指定响应，需保留响应方向和产生方。 [Dialplan Application Reference](https://developer.signalwire.com/freeswitch/dialplan/dptools)
- `types` 核对通道状态枚举和注释，CS_NONE 是枚举标记。 [switch_channel_state_t](https://github.com/signalwire/freeswitch/blob/v1.10.12/src/include/switch_types.h)
- `state` 核对示例转换和挂断之后的回退保护。 [switch_channel_perform_set_state](https://github.com/signalwire/freeswitch/blob/v1.10.12/src/switch_channel.c)
- `sofia` 核对 v1.10.12 Sofia 原因到 SIP 的转换分支。 [mod_sofia cause-to-SIP mapping](https://github.com/signalwire/freeswitch/blob/v1.10.12/src/mod/endpoints/mod_sofia/mod_sofia.c)

源码 tag 为 `v1.10.12`。源码许可参见该标签的 [LICENSE](https://github.com/signalwire/freeswitch/blob/v1.10.12/LICENSE)。挂断映射只录入已核对的 Sofia 原因到 SIP 路径，反向映射待按接收路径核实。状态转换只列样例，不以列表外的转换作为故障判据。
