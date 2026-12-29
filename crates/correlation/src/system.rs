use crate::LogEvent;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub line: u64,
    pub start: String,
    pub end: String,
    pub time: Option<String>,
    pub level: String,
    pub location: String,
    pub uuid: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SystemIssue {
    pub code: String,
    pub title: String,
    pub fact: String,
    pub gap: String,
    pub step: String,
    pub count: u64,
    pub samples: Vec<Sample>,
}

struct Rule {
    code: &'static str,
    title: &'static str,
    fact: &'static str,
    gap: &'static str,
    step: &'static str,
}

const GATEWAY: Rule = Rule {
    code: "gateway.registration.v1",
    title: "网关注册失败或超时",
    fact: "Sofia 记录了网关注册失败、超时或失败后的重试安排。",
    gap: "一次尝试可能有多条记录。仅凭这些日志无法确定当前注册状态或责任方。",
    step: "核对同一网关的状态码、重试间隔和后续注册成功记录。鉴权拒绝时核对账号与认证域，超时时核对请求和响应时间。",
};
const DB_CONNECT: Rule = Rule {
    code: "database.connection.v1",
    title: "数据库连接或句柄异常",
    fact: "数据库连接、打开数据库或取得句柄时出现错误。",
    gap: "连接配置、服务可用性和句柄占用情况仍需核实。",
    step: "检查对应数据源的驱动、服务状态、权限及连接池占用，查看重试后是否恢复。",
};
const DB_SQL: Rule = Rule {
    code: "database.statement.v1",
    title: "数据库语句或锁异常",
    fact: "数据库模块报告 SQL 执行错误、忙或锁定。",
    gap: "锁竞争可能只是暂时现象，不能据此判定数据库损坏。",
    step: "核对错误码、操作对象、事务持续时间和后续重试结果。分享原文前请遮盖 SQL 中的敏感信息。",
};
const LUA: Rule = Rule {
    code: "lua.execution.v1",
    title: "Lua 脚本异常",
    fact: "Lua 模块报告脚本加载、解析或执行异常。",
    gap: "需结合脚本位置和调用栈判断具体失败点，是否影响通话仍需核实。",
    step: "查看原文中的文件与行号，核对脚本版本、依赖、加载路径和入参。带通道标识时对照执行轨迹。",
};
const MODULE: Rule = Rule {
    code: "module.load.v1",
    title: "模块加载异常",
    fact: "模块加载器报告加载失败、接口注册失败或加载中断。",
    gap: "单个接口失败不能证明整个服务不可用。",
    step: "查看紧随错误的加载器详情，核对模块路径、依赖库、架构和版本，并检查后续加载结果。",
};
const SESSIONS: Rule = Rule {
    code: "capacity.sessions.v1",
    title: "并发会话达到上限",
    fact: "核心记录了会话数量超过限制。",
    gap: "需要当时的并发数与配置值，无法仅凭此判断是否存在会话泄漏。",
    step: "对照 max-sessions 和峰值并发，检查长时间未释放的通道及对应挂断记录。",
};
const RATE: Rule = Rule {
    code: "capacity.rate.v1",
    title: "会话创建速率受限",
    fact: "核心记录了会话速率超限或节流。",
    gap: "速率限制与并发总量限制不同，需核对短时呼叫峰值。",
    step: "对照 sessions-per-second、批量呼叫和重试时间，检查是否出现集中重拨。",
};
const MEMORY: Rule = Rule {
    code: "capacity.memory.v1",
    title: "内存分配异常",
    fact: "模块明确报告内存不足。",
    gap: "单次分配失败不能证明整机内存耗尽。",
    step: "核对同一时刻的进程内存、系统可用内存和并发负载，确认是否持续发生。",
};

const CHANNELS: Rule = Rule {
    code: "audio.channel-conversion.v1",
    title: "音频声道转换提示",
    fact: "读取音频文件时，文件声道数和目标声道数不同，FreeSWITCH 提示将进行声道转换。",
    gap: "这是格式转换提示，单凭该记录不能判定播放失败、通话无声或音质异常。",
    step: "如有放音问题，核对原文中的源声道数和目标声道数、对应音频文件及后续播放结果。若播放正常，无需仅因该提示修改配置。",
};
static CHANNEL_CHANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^File has \d+ channels, muxing to \d+ channels? will occur\.$").unwrap()
});

static LUA_FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:cannot open .+\.lua:|.+\.lua:\d+:|\[string .+\]:\d+:)").unwrap()
});

fn classify(source: &str, msg: &str) -> Option<&'static Rule> {
    let starts = |patterns: &[&str]| patterns.iter().any(|p| msg.starts_with(p));
    match source {
        "switch_core_file.c" if CHANNEL_CHANGE.is_match(msg) => Some(&CHANNELS),
        "sofia_reg.c"
            if msg.starts_with("Timeout Registering ")
                || msg.contains(" Failed Registration with status ")
                || msg.contains(" Failed Registration [") =>
        {
            Some(&GATEWAY)
        }
        "switch_odbc.c"
            if starts(&[
                "Error SQLConnect=",
                "Error AllocHandle",
                "Error AllocHDB",
                "Error SetEnv",
            ]) =>
        {
            Some(&DB_CONNECT)
        }
        "switch_core_sqldb.c"
            if starts(&[
                "Cannot connect DSN ",
                "Error Opening DB!",
                "Error connecting",
            ]) || msg.contains("Error getting db handle") =>
        {
            Some(&DB_CONNECT)
        }
        "switch_core_db.c" | "switch_core_sqldb.c"
            if starts(&[
                "SQLite is BUSY",
                "SQLite is LOCKED",
                "SQL ERR [",
                "SQL ERR: [",
                "Statement Error [",
            ]) || (msg.starts_with('[') && msg.contains(" SQL ERR [")) =>
        {
            Some(&DB_SQL)
        }
        "mod_lua.cpp"
            if starts(&[
                "LUA script parse/execute error!",
                "unprotected error in call to Lua API",
                "No code to execute!",
            ]) || LUA_FILE.is_match(msg) =>
        {
            Some(&LUA)
        }
        "switch_loadable_module.c"
            if starts(&["Error Loading module ", "Loading modules interrupted."])
                || (msg.starts_with("Failed to load ") && msg.contains(" interface")) =>
        {
            Some(&MODULE)
        }
        "switch_core_session.c" if msg.starts_with("Over Session Limit!") => Some(&SESSIONS),
        "switch_core_session.c" if msg.starts_with("Throttle Error!") => Some(&RATE),
        "switch_time.c" if msg.starts_with("Over Session Rate of ") => Some(&RATE),
        _ if matches!(msg, "Out of memory" | "Out of memory!" | "Out of memory.")
            || msg.starts_with("Out of memory while ") =>
        {
            Some(&MEMORY)
        }
        _ => None,
    }
}

pub(super) fn observe(items: &mut Vec<SystemIssue>, e: &LogEvent) {
    let Some(level @ ("ERR" | "WARNING" | "CRIT" | "ALERT" | "CONSOLE")) = e.level.as_deref()
    else {
        return;
    };
    let Some(location) = &e.location else { return };
    let Some((source, _)) = location.split_once(':') else {
        return;
    };
    if level == "CONSOLE" && source != "switch_loadable_module.c" {
        return;
    }
    let Some(rule) = classify(source, e.message.lines().next().unwrap_or_default().trim()) else {
        return;
    };
    let i = items
        .iter()
        .position(|s| s.code == rule.code)
        .unwrap_or_else(|| {
            items.push(SystemIssue {
                code: rule.code.into(),
                title: rule.title.into(),
                fact: rule.fact.into(),
                gap: rule.gap.into(),
                step: rule.step.into(),
                count: 0,
                samples: vec![],
            });
            items.len() - 1
        });
    let item = &mut items[i];
    item.count += 1;
    // Keep the beginning and end of each series, even during error storms.
    if item.samples.len() == 6 {
        item.samples.remove(3);
    }
    item.samples.push(Sample {
        line: e.line,
        start: e.start.clone(),
        end: e.end.clone(),
        time: e
            .timestamp
            .clone()
            .filter(|_| !e.issues.contains(&"invalid_time")),
        level: level.into(),
        location: location.clone(),
        uuid: e.uuid.clone(),
    });
}
