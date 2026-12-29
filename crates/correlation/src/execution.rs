use super::{Anchor, LazyLock, Leg, LogEvent, Regex};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Step {
    pub anchor: Anchor,
    pub label: String,
    pub ordinal: usize,
    pub flow_page: usize,
    pub is_application: bool,
}

static APP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^EXECUTE(?:\s+\[depth=\d+\])?\s+\S+\s+([a-zA-Z0-9_-]{1,48})\(").unwrap()
});
static PLAN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Dialplan:\s+\S+\s+Action\s+([a-zA-Z0-9_-]{1,48})\(").unwrap());

pub(super) fn application(msg: &str) -> Option<&str> {
    APP.captures(msg.lines().next()?)?
        .get(1)
        .map(|m| m.as_str())
}

fn label(msg: &str, kind: &str, cause: &str) -> Option<String> {
    let line = msg.lines().next()?;
    if line.starts_with("EXECUTE") {
        let m = APP.captures(line)?;
        let mut name = format!("执行 {}", &m[1]);
        if &m[1] == "lua" {
            let path = line[m.get(0)?.end()..].split([' ', ')', '\t']).next()?;
            let file = path.rsplit(['/', '\\']).next()?;
            if file.ends_with(".lua")
                && file.len() <= 64
                && file
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            {
                name.push_str(" · ");
                name.push_str(file);
            }
        }
        return Some(name);
    }
    if line.starts_with("Dialplan:") {
        return PLAN.captures(line).map(|m| format!("计划 {}", &m[1]));
    }
    match kind {
        "挂断" if !cause.is_empty() => Some(format!("挂断 · {cause}")),
        "呼叫路由" | "呼出成功" | "桥接失败" | "桥接成功" | "挂断" | "应答" | "创建通道"
        | "关闭通道" => Some(kind.into()),
        "INVITE" if line.contains("receiving invite") => Some("收到 INVITE".into()),
        "INVITE" if line.contains("sending invite") => Some("发出 INVITE".into()),
        _ => None,
    }
}

pub(super) fn record(leg: &mut Leg, e: &LogEvent, msg: &str, kind: &str) {
    let Some(label) = label(msg, kind, &leg.cause) else {
        return;
    };
    leg.execution_total += 1;
    let step = Step {
        anchor: Anchor::at(e),
        label,
        ordinal: leg.execution_total,
        flow_page: 0,
        is_application: msg.starts_with("EXECUTE"),
    };
    if kind == "挂断" && leg.first_hangup.is_none() {
        leg.first_hangup = Some(step.clone());
    }
    // Bound the list IPC payload while keeping setup and teardown evidence.
    if leg.execution.len() == 48 {
        leg.execution.remove(32);
    }
    leg.execution.push(step);
}
