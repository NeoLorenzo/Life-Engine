#!/usr/bin/env sh
# Builds the viewer and puts it on the owner's desktop as Valley.exe.
# The post-commit and post-merge hooks run this, so the desktop always holds the latest valley.
# It only runs in the main checkout, never in a session's worktree. Log: target/desktop-app/log.txt
set -eu

cd "$(git rev-parse --show-toplevel)"
[ -d .git ] || exit 0

state=target/desktop-app
mkdir -p "$state"
# One build at a time. A lock older than an hour was left by a build that was cut off.
find "$state" -maxdepth 1 -name lock -mmin +60 -exec rmdir {} \;
mkdir "$state/lock" 2>/dev/null || exit 0
trap 'rmdir "$state/lock"' EXIT

desktop=$(cygpath -u "$(powershell.exe -NoProfile -Command "[Environment]::GetFolderPath('Desktop')" | tr -d '\r')")
version() { git rev-parse HEAD:crates HEAD:Cargo.lock HEAD:Cargo.toml; }

# Goes round again if something was committed while it was building.
while [ ! -f "$desktop/Valley.exe" ] || [ "$(version)" != "$(cat "$state/built" 2>/dev/null)" ]; do
  exec >"$state/log.txt" 2>&1
  building=$(version)
  cargo build --release -p valley-app --features desktop --target-dir "$state/build"
  cp "$state/build/release/valley-app.exe" "$state/Valley.new.exe"
  # Windows lets a running program be moved but not overwritten, so an open valley keeps running.
  rm -f "$state"/old-*.exe 2>/dev/null || true
  [ ! -f "$desktop/Valley.exe" ] || mv "$desktop/Valley.exe" "$state/old-$(date +%s).exe"
  mv "$state/Valley.new.exe" "$desktop/Valley.exe"
  echo "$building" >"$state/built"
  echo "Valley.exe is now $(git log -1 --format='%h %s')"
done
