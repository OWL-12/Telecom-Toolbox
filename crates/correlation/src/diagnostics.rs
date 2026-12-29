use crate::{Anchor, Leg, Summary};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::LazyLock};

#[derive(Deserialize)]
struct Pack {
    schema_version: u32,
    pack_version: String,
    component: String,
    sources: HashMap<String, Source>,
    hangup_causes: Vec<Cause>,
}

#[derive(Deserialize)]
struct Source {
    title: String,
}

#[derive(Deserialize)]
struct Cause {
    id: String,
    q850: u8,
    explanation: String,
    common_scenarios: Vec<String>,
    troubleshooting_steps: Vec<String>,
    source_refs: Vec<String>,
}

// Only the static cause dictionary is consumed. Draft rules have no execution path.
static PACK: LazyLock<Option<Pack>> = LazyLock::new(|| {
    let pack: Pack =
        serde_json::from_str(include_str!("../../../knowledge/freeswitch/pack.json")).ok()?;
    let valid = pack.schema_version == 1
        && pack.component == "freeswitch"
        && pack.hangup_causes.iter().all(|cause| {
            !cause.id.is_empty()
                && !cause.source_refs.is_empty()
                && cause
                    .source_refs
                    .iter()
                    .all(|id| pack.sources.contains_key(id))
        });
    valid.then_some(pack)
});

#[derive(Deserialize)]
struct GuidePack {
    sources: HashMap<String, String>,
    version: String,
    entries: Vec<Guide>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Guide {
    id: String,
    topic: String,
    symptom: String,
    cause: String,
    evidence: String,
    action: String,
    verify: String,
    source_refs: Vec<String>,
}

static GUIDES: LazyLock<Option<GuidePack>> = LazyLock::new(|| {
    let sources = &PACK.as_ref()?.sources;
    let mut guides: GuidePack =
        serde_json::from_str(include_str!("../../../knowledge/freeswitch/guides.json")).ok()?;
    let mut ids = std::collections::HashSet::new();
    if guides.version.is_empty() || guides.entries.is_empty() || guides.entries.len() > 64 {
        return None;
    }
    for g in &mut guides.entries {
        if !ids.insert(g.id.clone())
            || g.source_refs.is_empty()
            || [
                &g.id,
                &g.topic,
                &g.symptom,
                &g.cause,
                &g.evidence,
                &g.action,
                &g.verify,
            ]
            .iter()
            .any(|s| s.trim().is_empty() || s.len() > 1024)
        {
            return None;
        }
        for key in &mut g.source_refs {
            *key = match sources.get(key) {
                Some(source) => source.title.clone(),
                None => guides.sources.get(key)?.clone(),
            };
        }
    }
    Some(guides)
});

pub fn guides(topic: &str, keyword: &str) -> domain::Result<(&'static str, Vec<&'static Guide>)> {
    if topic.chars().count() > 160 || keyword.chars().count() > 120 {
        return Err("invalid_filter");
    }
    let pack = GUIDES.as_ref().ok_or("guides_invalid")?;
    let terms = keyword.to_lowercase();
    let entries = pack
        .entries
        .iter()
        .filter(|g| {
            if !topic.is_empty() && g.topic != topic {
                return false;
            }
            let text = [
                &g.topic,
                &g.symptom,
                &g.cause,
                &g.evidence,
                &g.action,
                &g.verify,
            ]
            .map(|s| s.to_lowercase())
            .join(" ");
            terms.split_whitespace().all(|term| text.contains(term))
        })
        .collect();
    Ok((&pack.version, entries))
}

#[cfg(test)]
mod guide_tests {
    use super::*;
    #[test]
    fn offline_guides_cover_diagnostics_and_search() {
        let (_, all) = guides("", "").unwrap();
        assert_eq!(all.len(), 23);
        for topic in [
            "单向通话",
            "双向无声",
            "定时断话",
            "语音卡顿",
            "MEDIA_TIMEOUT",
        ] {
            assert_eq!(guides(topic, "").unwrap().1.len(), 1);
        }
        for topic in [
            "通道状态码 408",
            "告警或错误",
            "挂断前未识别到应答",
            "桥接失败",
            "ORIGINATOR_CANCEL",
            "RECOVERY_ON_TIMER_EXPIRE",
            "NO_USER_RESPONSE",
            "NO_ANSWER",
            "USER_BUSY",
        ] {
            assert!(!guides(topic, "").unwrap().1.is_empty());
        }
        assert_eq!(
            guides("ORIGINATOR_CANCEL", "cancel 487").unwrap().1[0].id,
            "cancel"
        );
        assert!(guides("USER_BUSY", "487").unwrap().1.is_empty());
        assert_eq!(guides("", "sip 488").unwrap().1[0].id, "media");
    }
}

#[derive(Clone, Serialize)]
pub struct Focus {
    pub stage: &'static str,
    pub reason: &'static str,
    pub primary: Anchor,
    pub previous: Option<crate::execution::Step>,
}

#[derive(Clone, Serialize)]
pub struct Finding {
    pub focus: Option<Focus>,
    pub code: &'static str,
    pub leg: usize,
    pub title: String,
    pub topic: String,
    pub fact: String,
    pub gap: String,
    pub steps: Vec<String>,
    pub evidence: Vec<Anchor>,
    pub scenarios: Vec<String>,
    pub references: Vec<String>,
}

impl Finding {
    fn new(
        leg: usize,
        code: &'static str,
        title: &str,
        fact: &str,
        gap: &str,
        step: &str,
        anchor: &Anchor,
    ) -> Self {
        Self {
            focus: None,
            leg,
            code,
            title: title.into(),
            topic: title.into(),
            fact: fact.into(),
            gap: gap.into(),
            steps: vec![step.into()],
            evidence: vec![anchor.clone()],
            scenarios: vec![],
            references: vec![],
        }
    }
}

fn contextualize(hint: &mut Finding, leg: &Leg) {
    let primary = hint
        .evidence
        .last()
        .expect("each finding has primary evidence")
        .line;
    let mut before = |anchor: &Option<Anchor>, description: &str| {
        if !leg.ambiguous
            && let Some(a) = anchor
            && a.line < primary
            && !hint.evidence.iter().any(|x| x.line == a.line)
        {
            hint.evidence.push(a.clone());
            hint.fact.push_str(description);
        }
    };
    let scenario = match hint.code {
        "bridge.failed.v1" => {
            before(&leg.failed_attempt, "同通道此前执行过 bridge。");
            if !leg.ambiguous
                && let Some(a) = &leg.success_after_failure
                && a.line > primary
            {
                hint.fact.push_str("后续另有桥接成功记录。");
                hint.evidence.push(a.clone());
            }
            hint.gap = "需核对该次桥接的目标和返回原因，其他尝试可能有不同结果。".into();
            "目标通道忙、路由不可达或拨号超时。"
        }
        "channel.408.v1" => {
            before(&leg.attempt, "同通道此前有呼叫尝试。");
            "本地事务等待超时，或上游返回 408。"
        }
        "hangup.cause.v1" if leg.cause == "MEDIA_TIMEOUT" => {
            before(&leg.answer, "该通道先前有应答记录。");
            hint.gap = "需用收发统计或抓包核实最后一次媒体到达时间及中断方向。".into();
            hint.steps = vec!["核对保持与恢复、重协商后的媒体目标和接收超时设置。".into()];
            "接收方向媒体中断，或保持期间触发空闲检测。"
        }
        "hangup.cause.v1" if leg.cause == "RECOVERY_ON_TIMER_EXPIRE" => {
            before(&leg.status_408, "同通道挂断前出现过 408。");
            hint.gap =
                "需核对具体计时器、事务标识、请求方向及响应时间，网络状况和责任方待确认。".into();
            "本地或上游计时器到期。"
        }
        "hangup.cause.v1" if matches!(leg.cause.as_str(), "NO_ANSWER" | "NO_USER_RESPONSE") => {
            before(&leg.ring, "同通道挂断前有振铃记录。");
            if !leg.ambiguous
                && let Some(a) = &leg.answer
                && a.line < primary
            {
                hint.fact.push_str("该通道此前也有应答记录。");
                hint.evidence.push(a.clone());
                hint.gap = "应答与挂断原因并存，需核对转接、重拨和各次呼叫的归属。".into();
            }
            "等待应答超时，或后续拨号分支未接通。"
        }
        "setup.answer-gap.v1" => {
            if let (Some(ring), Some(start)) = (&leg.ring, &leg.attempt)
                && ring.line > start.line
            {
                before(&leg.ring, "期间记录过振铃。");
            }
            "呼叫在应答前结束，或采集片段缺少应答记录。"
        }
        "log.warning.v1" => "模块运行异常，或一次可恢复的重试。",
        _ => "可能由终端、上游信令或本地拨号计划触发。",
    };
    if hint.scenarios.is_empty() {
        hint.scenarios.push(scenario.into());
    }
    if leg.ambiguous {
        hint.gap.push_str("通道标识存在歧义，请逐行核实归属。");
    }
    hint.evidence.sort_by_key(|a| a.line);
}

pub fn evaluate(call: &Summary) -> Vec<Finding> {
    let mut results = Vec::new();
    for (i, leg) in call.legs.iter().enumerate() {
        if let Some(anchor) = &leg.bridge_failed {
            results.push(Finding::new(
                i,
                "bridge.failed.v1",
                "桥接失败",
                "通道记录了 Bridge Failed。",
                "失败发生在哪一侧仍需核实。",
                "查看失败前的拨号目标、对端响应和后续重试记录。",
                anchor,
            ));
        }
        if let Some(anchor) = &leg.status_408 {
            results.push(Finding::new(
                i,
                "channel.408.v1",
                "通道状态码 408",
                "通道状态行记录了 408。",
                "响应产生方和所属 SIP 事务待确认。",
                "核对请求方向、Via branch、CSeq 和重传时间。",
                anchor,
            ));
        }
        if let Some(end) = &leg.hangup {
            if !leg.cause.is_empty() && leg.cause != "NORMAL_CLEARING" {
                let mut hint = Finding::new(
                    i,
                    "hangup.cause.v1",
                    &leg.cause,
                    "最后一条挂断记录包含此原因。",
                    "触发条件和责任方仍需补充证据。",
                    "核对挂断前的通道状态和对端信令。",
                    end,
                );
                if let Some(pack) = PACK.as_ref() {
                    if let Some(cause) = pack.hangup_causes.iter().find(|c| c.id == leg.cause) {
                        hint.references.push(format!(
                            "FreeSWITCH 知识包 {} · Q.850 {}",
                            pack.pack_version, cause.q850
                        ));
                        hint.references.extend(
                            cause
                                .source_refs
                                .iter()
                                .map(|id| pack.sources[id].title.clone()),
                        );
                        hint.title = format!("{} · {}", leg.cause, cause.explanation);
                        hint.steps.clone_from(&cause.troubleshooting_steps);
                        hint.scenarios.clone_from(&cause.common_scenarios);
                    }
                } else {
                    hint.gap = "本地挂断原因词典加载失败，需人工核对。".into();
                }
                match leg.cause.as_str() {
                    "NO_ANSWER" | "NO_USER_RESPONSE" => {
                        hint.steps = vec!["检查是否收到 180、183 或最终响应，核对拨号超时设置及 CANCEL 的发起方向。".into()];
                    }
                    "USER_BUSY" => {
                        hint.steps = vec![
                            "核对返回忙状态的通道、终端占线情况与拨号计划中的并发限制。".into(),
                        ];
                    }
                    "ORIGINATOR_CANCEL" => {
                        hint.steps =
                            vec!["对照取消请求、其他呼叫分支的应答时间和本地拨号超时设置。".into()];
                    }
                    _ => {}
                }
                results.push(hint);
            }
            if let Some(start) = &leg.attempt
                && start.line < end.line
                && !leg.ambiguous
                && leg
                    .answer
                    .as_ref()
                    .is_none_or(|answer| answer.line > end.line)
            {
                let mut hint = Finding::new(
                    i,
                    "setup.answer-gap.v1",
                    "挂断前未识别到应答",
                    "同一通道先记录呼叫尝试，随后记录挂断。",
                    "当前文件内这段记录缺少可识别的应答，实际接听情况待确认。",
                    "核对该时间段的日志覆盖、另一侧通道和 INVITE 最终响应。",
                    end,
                );
                hint.evidence.insert(0, start.clone());
                results.push(hint);
            }
        }
        if let Some(warning) = &leg.warning
            && !results
                .iter()
                .any(|f| f.leg == i && f.evidence.iter().any(|a| a.line == warning.line))
        {
            results.push(Finding::new(
                i,
                "log.warning.v1",
                "告警或错误",
                &format!("该通道记录了 {} 条告警或错误，已定位首条。", leg.warnings),
                "对本次通话的影响待确认。",
                "查看该行的模块、上下文和后续通道状态。",
                warning,
            ));
        }
    }
    // Select before contextualize sorts evidence into file order.
    let best = results
        .iter()
        .enumerate()
        .filter_map(|(index, hint)| {
            let leg = &call.legs[hint.leg];
            let anchor = hint.evidence.last()?;
            let (rank, stage, reason) = location(hint, leg);
            Some((
                (leg.ambiguous, rank, anchor.line),
                index,
                stage,
                reason,
                anchor.clone(),
            ))
        })
        .min_by_key(|entry| entry.0);
    if let Some((_, index, stage, reason, primary)) = best {
        let leg = &call.legs[results[index].leg];
        results[index].focus = Some(Focus {
            stage,
            reason,
            previous: previous_application(leg, primary.line),
            primary,
        });
    }
    for hint in &mut results {
        contextualize(hint, &call.legs[hint.leg]);
    }
    results
}

// Ranking is a review order, never a probability or assignment of responsibility.
fn location(hint: &Finding, leg: &Leg) -> (u8, &'static str, &'static str) {
    if leg.ambiguous {
        return (
            9,
            "通道归属待核实",
            "通道标识存在歧义，仅定位单行，不能合并判断故障阶段。",
        );
    }
    match hint.code {
        "bridge.failed.v1" if leg.success_after_failure.is_some() => (
            5,
            "桥接后续有成功记录",
            "同通道失败后又记录了桥接成功，不能据此判定整通电话失败。",
        ),
        "bridge.failed.v1" => (
            0,
            "桥接失败",
            "有明确的桥接失败记录，先核对这次拨号的目标和返回原因。",
        ),
        "channel.408.v1" => (1, "信令等待", "通道记录了 408，需核实具体事务和响应来源。"),
        "hangup.cause.v1" if leg.cause == "MEDIA_TIMEOUT" => (
            0,
            "媒体超时",
            "挂断原因指向媒体超时，需核对最后收发时间和方向。",
        ),
        "hangup.cause.v1"
            if matches!(leg.cause.as_str(), "NO_ANSWER" | "NO_USER_RESPONSE")
                && leg
                    .answer
                    .as_ref()
                    .zip(leg.hangup.as_ref())
                    .is_some_and(|(a, end)| a.line < end.line) =>
        {
            (
                2,
                "应答与挂断记录并存",
                "先核实转接或再次拨号，不能将整个通道判为未接听。",
            )
        }
        "hangup.cause.v1" if matches!(leg.cause.as_str(), "NO_ANSWER" | "NO_USER_RESPONSE") => (
            2,
            "等待应答",
            "挂断原因与等待应答有关，请核对振铃、超时和取消记录。",
        ),
        "hangup.cause.v1" => (
            2,
            "通道释放",
            "从挂断原因回查前序事件，释放原因不能单独确定责任方。",
        ),
        "setup.answer-gap.v1" => (
            4,
            "应答证据不足",
            "尝试到挂断之间未识别到应答，先核对日志覆盖。",
        ),
        _ => (
            6,
            "告警待核实",
            "仅定位到告警或错误，是否影响通话仍需核实。",
        ),
    }
}

fn previous_application(leg: &Leg, line: u64) -> Option<crate::execution::Step> {
    if leg.ambiguous {
        return None;
    }
    let mut expected = leg.execution_total;
    for step in leg.execution.iter().rev() {
        // Never look through an omitted span for a supposedly adjacent application.
        if step.ordinal != expected {
            return None;
        }
        expected -= 1;
        if step.anchor.line < line && step.is_application {
            return Some(step.clone());
        }
    }
    None
}
