use crate::{Anchor, Leg, search::stamp};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Stage {
    pub name: String,
    pub anchor: Anchor,
    elapsed_ms: Option<u64>,
}

// Unknown-zone timestamps share the file's wall clock. Never mix them with UTC.
fn local_ns(a: &Anchor) -> Option<i128> {
    let s = a.time.as_deref()?;
    let seconds = s.get(17..19)?.parse::<i128>().ok()?;
    let nanos = match s.get(20..) {
        Some(frac) if frac.len() <= 9 => {
            frac.parse::<i128>().ok()? * 10_i128.pow(9 - frac.len() as u32)
        }
        Some(_) => return None,
        None => 0,
    };
    Some((i128::from(stamp(s)?) * 60 + seconds) * 1_000_000_000 + nanos)
}

fn elapsed(a: &Anchor, b: &Anchor) -> Option<u64> {
    let delta = match (a.utc_ns, b.utc_ns) {
        (Some(x), Some(y)) => y - x,
        (None, None) => local_ns(b)? - local_ns(a)?,
        _ => return None,
    };
    u64::try_from(delta).ok().map(|ns| ns / 1_000_000)
}

impl Leg {
    pub(crate) fn build_stages(&mut self) {
        if !self.ambiguous
            && let (Some(answer), Some(end)) = (&self.answer, &self.hangup)
            && answer.line < end.line
        {
            self.answered_ms = elapsed(answer, end);
        }
        let mut stages: Vec<_> = [
            ("路由", &self.route),
            ("发起桥接", &self.bridge),
            ("呼叫尝试", &self.attempt),
            ("振铃", &self.ring),
            ("应答", &self.answer),
            ("桥接成功", &self.bridged),
            ("桥接失败", &self.bridge_failed),
            ("408", &self.status_408),
            ("挂断", &self.hangup),
        ]
        .into_iter()
        .filter_map(|(name, a)| a.as_ref().map(|a| (name, a)))
        .collect();
        stages.sort_by_key(|(_, a)| a.line);
        stages.dedup_by_key(|(_, a)| a.line);
        let mut previous = None;
        for (name, anchor) in stages {
            self.stages.push(Stage {
                name: name.into(),
                anchor: anchor.clone(),
                elapsed_ms: if self.ambiguous {
                    None
                } else {
                    previous.and_then(|p| elapsed(p, anchor))
                },
            });
            previous = Some(anchor);
        }
    }
}
