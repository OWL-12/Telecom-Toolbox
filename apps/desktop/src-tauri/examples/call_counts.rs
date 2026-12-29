#[path = "../src/call_index.rs"]
mod call_index;

fn main() -> domain::Result<()> {
    let path = std::env::args_os().nth(1).ok_or("missing")?;
    let mut f = application::open_stable(std::path::Path::new(&path))?;
    let size = f.metadata().map_err(|_| "file_io")?.len();
    let idx = call_index::scan(&mut f, size, || Ok(()))?;
    let all = idx.list("", 0)?;
    let (mut pairs, mut routed, mut events, mut causes, mut ambiguous) = (0, 0, 0, 0, 0);
    for p in 0..all.total.div_ceil(25) {
        for c in idx.list("", p)?.items {
            events += c.count;
            pairs += usize::from(c.legs.len() == 2);
            routed += usize::from(c.legs.iter().any(|l| !l.target.is_empty()));
            causes += c.legs.iter().filter(|l| !l.cause.is_empty()).count();
            ambiguous += usize::from(c.legs.iter().any(|l| l.ambiguous));
            if p == 0 {
                let rows = call_index::events(&mut f, &idx, c.id, true, 0, || Ok(()))?;
                assert_eq!(rows.len(), c.keys.min(50));
            }
        }
    }
    println!(
        "groups={} pairs={pairs} routed={routed} causes={causes} events={events} ambiguous={ambiguous} skipped={} issues={}",
        all.total, all.skipped, all.issues
    );
    Ok(())
}
