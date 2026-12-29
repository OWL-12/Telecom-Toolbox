# 系统异常规则依据

本地 FreeSWITCH 源码副本的 configure.ac 第 6 行标明 1.10.13-dev，副本无 Git 提交信息。上游为 [SignalWire FreeSWITCH](https://github.com/signalwire/freeswitch)。以下位置对应本地版本，其他版本或定制模块可能调整消息或等级。规则依据文件名和消息特征，不依赖具体行号。仅记录核对位置和项目整理的含义，不打包上游源码。

| 规则 | 源码位置（相对 src） | 核对内容 |
|---|---|---|
| gateway.registration.v1 | mod/endpoints/mod_sofia/sofia_reg.c 495–525、2661 | 超时、失败状态及重试安排 |
| database.connection.v1 | switch_odbc.c 174–191、379，switch_core_sqldb.c 535、1636、2215–2221、3139 | 连接、驱动环境及句柄获取 |
| database.statement.v1 | switch_core_db.c 92、106、246，switch_core_sqldb.c 876 及 SQL ERR 输出 | 锁、忙和语句执行错误 |
| lua.execution.v1 | mod/languages/mod_lua/mod_lua.cpp 55、103、140、188–202、269 | 解析、加载及执行，脚本行号格式按 Lua 常见报错识别 |
| module.load.v1 | switch_loadable_module.c 170、198、271、1754、2042、2201 | 接口加载、模块加载和初始化中断 |
| capacity.sessions.v1 | switch_core_session.c 2433 | 并发上限 |
| capacity.rate.v1 | switch_core_session.c 2426，switch_time.c 1243 | 创建速率和节流 |
| audio.channel-conversion.v1 | switch_core_file.c 461–463 | 读取文件时声道数不符，提示即将转换，不代表播放失败 |
| capacity.memory.v1 | mod/languages/mod_java/modjava.c 241，mod/event_handlers/mod_amqp/mod_amqp_command.c 345 | 明确报告内存不足 |

排查步骤由项目整理，未经现场验证。不能根据上述事件直接断言凭据错误、数据库损坏或整机资源耗尽。
