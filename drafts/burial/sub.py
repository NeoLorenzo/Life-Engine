import re, sys
R = "C:/Econ-Engine/.claude/worktrees/wear-and-burial-533d4e/crates/valley-core/"
S = R + "src/"

def sub(path, pairs):
    t = open(path, encoding="utf-8", newline="").read()
    nl = "\r\n" if "\r\n" in t else "\n"
    t = t.replace("\r\n", "\n")
    for a, b, *n in pairs:
        want = n[0] if n else 1
        got = t.count(a)
        if got != want:
            sys.exit(f"{path}: {got} times, wanted {want}: {a[:90]!r}")
        t = t.replace(a, b)
    open(path, "w", encoding="utf-8", newline="").write(t.replace("\n", nl))

