P = "C:/Econ-Engine/.claude/worktrees/wear-and-burial-533d4e/crates/valley-cli/examples/wear.rs"
t = open(P, encoding="utf-8", newline="").read()
def sub(a, b):
    global t
    assert t.count(a) == 1, (t.count(a), a)
    t = t.replace(a, b)
sub("| roof people | s\"", "| roof people | buried, being, new, unfound, left | in a pit, median days | s\"")
sub("        let roofed = living", """        // Of the dead: buried, being buried, dead for less than three days, found by nobody, and
        // known to somebody who left them.
        let mut dead = [0; 5];
        let mut waited = Vec::new();
        let mut pits = 0;
        for d in &state.dead {
            let old = state.minute.0 - d.died.0 > 3 * 1_440;
            let at = match d.buried {
                Some(_) => 0,
                None if d.way.is_some() => 1,
                None if !old => 2,
                None if d.known_to.is_empty() => 3,
                None => 4,
            };
            dead[at] += 1;
            if let Some(minute) = d.buried {
                waited.push((minute.0 - d.died.0) as f64 / 1_440.0);
                pits += i32::from(d.way == Some(Way::Pit));
            }
        }
        waited.sort_by(f64::total_cmp);
        let median = waited.get(waited.len() / 2).copied().unwrap_or(0.0);
        let roofed = living""")
sub("| {} {} | {took:.1}\"", "| {} {} | {dead:?} | {pits} {median:.1} | {took:.1}\"")
sub("use valley_core::config::ValleyConfig;\n", "use valley_core::burial::Way;\nuse valley_core::config::ValleyConfig;\n")
open(P, "w", encoding="utf-8", newline="").write(t)
