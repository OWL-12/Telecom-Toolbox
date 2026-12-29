use crate::call_store::FORMAT;
use correlation::{Anchor, List};
use domain::{Experience, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    io::Write as _,
    path::Path,
};

pub fn render(
    list: &List,
    call: usize,
    digest: &str,
    size: u64,
    mut read: impl FnMut(bool, usize) -> Result<Vec<correlation::Row>>,
    mut experience: impl FnMut(&str) -> Result<Option<Experience>>,
    personal: bool,
) -> Result<String> {
    let summary = list
        .items
        .iter()
        .find(|s| s.id == call)
        .ok_or("report_stale")?;
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("integrity");
    }
    let mut out = format!(
        "Telecom Toolbox  /  单通话诊断报告 v1\n应用 {} · 自动定位 v1\n索引 {FORMAT}\n原件 SHA-256  {digest}\n关联记录 {} 条 · {} 个通道\n全文件未关联 {} 条 · 解析异常 {} 项\n仅依据当前文件，未观察到的事件不代表没有发生。\n",
        env!("CARGO_PKG_VERSION"),
        summary.count,
        summary.legs.len(),
        list.skipped,
        list.issues
    );
    let mut lines = BTreeMap::new();
    let mut cite = |a: &Anchor, keys: bool| {
        lines.insert(a.line, (keys, a.page));
    };
    if let Some((item, focus)) = summary
        .findings
        .iter()
        .find_map(|f| f.focus.as_ref().map(|v| (f, v)))
    {
        writeln!(
            out,
            "\n优先排查  /  通道 {} · {} [行 {}]\n{}",
            item.leg + 1,
            focus.stage,
            focus.primary.line,
            focus.reason
        )
        .unwrap();
        if let Some(step) = &focus.previous {
            cite(&step.anchor, false);
            writeln!(
                out,
                "此前应用调用 [行 {}]，时间先后不足以证明因果关系。",
                step.anchor.line
            )
            .unwrap();
        }
    }
    out.push_str("\n一、通话过程 · 原文行序\n");
    let mut stages = Vec::new();
    for (i, leg) in summary.legs.iter().enumerate() {
        if leg.ambiguous {
            writeln!(out, "通道 {} 归属待核实。", i + 1).unwrap();
        }
        if let (Some(ms), Some(answer), Some(end)) = (leg.answered_ms, &leg.answer, &leg.hangup) {
            writeln!(
                out,
                "通道 {} 应答至挂断 {}.{:03} 秒 [行 {}] [行 {}]",
                i + 1,
                ms / 1000,
                ms % 1000,
                answer.line,
                end.line
            )
            .unwrap();
        }
        for stage in &leg.stages {
            let label = if stage.name == "挂断" && !leg.cause.is_empty() {
                format!("挂断 · {}", safe_cause(&leg.cause))
            } else {
                stage.name.clone()
            };
            stages.push((stage.anchor.line, i + 1, label, &stage.anchor, true));
        }
        for step in &leg.execution {
            if leg.stages.iter().any(|s| s.anchor.line == step.anchor.line) {
                continue;
            }
            if matches!(
                step.label.as_str(),
                "创建通道"
                    | "关闭通道"
                    | "收到 INVITE"
                    | "发出 INVITE"
                    | "呼出成功"
                    | "桥接成功"
                    | "桥接失败"
                    | "应答"
                    | "呼叫路由"
            ) {
                stages.push((
                    step.anchor.line,
                    i + 1,
                    step.label.clone(),
                    &step.anchor,
                    false,
                ));
            } else if step.is_application {
                let app = step
                    .label
                    .split_whitespace()
                    .nth(1)
                    .filter(|s| {
                        matches!(
                            *s,
                            "lua"
                                | "bridge"
                                | "transfer"
                                | "attended_transfer"
                                | "answer"
                                | "hangup"
                                | "playback"
                                | "park"
                                | "set"
                        )
                    })
                    .unwrap_or("其他应用");
                stages.push((
                    step.anchor.line,
                    i + 1,
                    format!("执行 {app}"),
                    &step.anchor,
                    false,
                ));
            }
        }
        if leg.execution_total > leg.execution.len() {
            writeln!(out, "通道 {} 执行轨迹有省略，请核对原件。", i + 1).unwrap();
        }
    }
    if stages.is_empty() {
        out.push_str("未识别到可展示的关键阶段。\n");
    }
    stages.sort_by_key(|s| s.0);
    for (line, leg, name, anchor, keys) in stages {
        cite(anchor, keys);
        writeln!(
            out,
            "[行 {line}]  {}  通道 {leg} · {name}",
            anchor.time.as_deref().unwrap_or("无时间戳")
        )
        .unwrap();
    }
    out.push_str("\n二、诊断及建议\n");
    if summary.findings.is_empty() {
        out.push_str("未触发提示，证据不足以确认通话正常。\n");
    }
    let mut topics = BTreeSet::new();
    for hint in &summary.findings {
        topics.insert(hint.topic.as_str());
        let title = if hint.code == "hangup.cause.v1" {
            safe_cause(&hint.topic)
        } else {
            &hint.title
        };
        writeln!(out,"\n通道 {} · {title} · {}\n事实  {}\n可能原因（待验证）  {}\n待补证据  {}\n排查建议  {}",hint.leg+1,hint.code,hint.fact,hint.scenarios.join(" "),hint.gap,hint.steps.join(" ")).unwrap();
        out.push_str("关联证据 ");
        for anchor in &hint.evidence {
            cite(anchor, true);
            write!(out, " [行 {}]", anchor.line).unwrap();
        }
        writeln!(out, "  {}", hint.references.join(" · ")).unwrap();
    }
    out.push_str("\n三、处理经验 · 仅供参考，不代表本次结论\n");
    if !personal {
        out.push_str("未附个人记录。\n");
    } else {
        let mut found = false;
        for topic in topics {
            if let Some(item) = experience(topic)? {
                found = true;
                writeln!(
                    out,
                    "同类经验 · {} · 修订 {}\n现象  {}\n历史原因  {}\n处理方法  {}\n",
                    item.topic, item.revision, item.symptom, item.cause, item.solution
                )
                .unwrap();
            }
        }
        if !found {
            out.push_str("未找到同类个人经验。\n");
        }
    }
    out.push_str("\n四、原件证据 · 字节区间左闭右开\n");
    let mut pages = BTreeMap::new();
    for (line, (keys, page)) in lines {
        if let std::collections::btree_map::Entry::Vacant(entry) = pages.entry((keys, page)) {
            entry.insert(read(keys, page)?);
        }
        let row = pages[&(keys, page)]
            .iter()
            .find(|r| r.line == line && r.start < r.end && r.end <= size)
            .ok_or("cache_invalid")?;
        writeln!(out, "行 {line}  [{}, {})", row.start, row.end).unwrap();
    }
    let text = out.replace("\r\n", "\n").replace('\n', "\r\n");
    if text.len() > 256 * 1024 {
        return Err("response_limit");
    }
    Ok(text)
}

fn safe_cause(value: &str) -> &str {
    if value.bytes().all(|b| b.is_ascii_uppercase() || b == b'_') {
        value
    } else {
        "其他挂断原因"
    }
}

pub fn save(path: &Path, text: &str) -> Result<()> {
    if !path.is_absolute()
        || path.to_string_lossy().starts_with(r"\\")
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
        || path
            .file_name()
            .is_none_or(|n| n.to_string_lossy().contains(':'))
    {
        return Err("report_path");
    }
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("report_path")?)
        .map_err(|_| "file_io")?;
    tmp.write_all(text.as_bytes())
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|_| "file_io")?;
    tmp.persist_noclobber(path).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            "report_exists"
        } else {
            "file_io"
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_separates_private_notes_and_references_verified_spans() {
        let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let t = "2026-01-02 11:00:00.001 [NOTICE] demo.c:1";
        let log = format!(
            "{uuid} {t} Processing demo <7001>->8001 in context demo\n{uuid} EXECUTE sofia/test lua(private.lua secret)\n{uuid} {t} Hangup demo [CS_EXECUTE] [USER_BUSY]\n"
        );
        let size = log.len() as u64;
        let idx = crate::call_index::scan(&mut std::io::Cursor::new(log), size, || Ok(())).unwrap();
        let mut list = idx.list("", 0).unwrap();
        let call = &mut list.items[0];
        call.findings = correlation::diagnostics::evaluate(call);
        let digest = "a".repeat(64);
        let render_one = |personal| {
            render(
                &list,
                0,
                &digest,
                size,
                |keys, page| Ok(idx.rows(0, keys, page)?.cloned().collect()),
                |topic| {
                    assert!(personal);
                    Ok(Some(Experience {
                        id: Some(1),
                        revision: 1,
                        updated: 0,
                        topic: topic.into(),
                        symptom: "示例".into(),
                        cause: "测试原因".into(),
                        solution: "私有笔记".into(),
                    }))
                },
                personal,
            )
            .unwrap()
        };
        let text = render_one(false);
        for s in [
            "优先排查",
            "USER_BUSY",
            "行 1  [0,",
            "行 2  [",
            "行 3  [",
            "执行 lua",
            "待补证据",
        ] {
            assert!(text.contains(s));
        }
        for s in [uuid, "7001", "8001", "private.lua", "secret", "私有笔记"] {
            assert!(!text.contains(s));
        }
        assert!(render_one(true).contains("私有笔记"));
        assert_eq!(
            render(
                &list,
                0,
                &digest,
                size,
                |_, _| Ok(vec![]),
                |_| Ok(None),
                false
            )
            .unwrap_err(),
            "cache_invalid"
        );
    }

    #[test]
    fn answered_call_includes_duration_without_inventing_failure() {
        let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let log = format!(
            "{uuid} 2026-01-02 11:00:00 [NOTICE] demo.c:1 Channel test has been answered\n{uuid} 2026-01-02 11:00:08 [NOTICE] demo.c:1 Hangup demo [CS_EXECUTE] [NORMAL_CLEARING]\n"
        );
        let size = log.len() as u64;
        let idx = crate::call_index::scan(&mut std::io::Cursor::new(log), size, || Ok(())).unwrap();
        let mut list = idx.list("", 0).unwrap();
        list.items[0].findings = correlation::diagnostics::evaluate(&list.items[0]);
        let text = render(
            &list,
            0,
            &"a".repeat(64),
            size,
            |keys, page| Ok(idx.rows(0, keys, page)?.cloned().collect()),
            |_| Ok(None),
            false,
        )
        .unwrap();
        assert!(text.contains("8.000 秒"));
        assert!(text.contains("未触发提示"));
        assert!(!text.contains("优先排查"));
    }
    #[test]
    fn save_never_replaces_files() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("诊断.txt");
        save(&path, "原始内容").unwrap();
        assert!(save(&path, "替换").is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "原始内容");
        assert_eq!(
            save(&folder.path().join("report.html"), "test"),
            Err("report_path")
        );
        assert_eq!(folder.path().read_dir().unwrap().count(), 1);
    }
}
