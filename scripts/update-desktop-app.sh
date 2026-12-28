#!/usr/bin/env sh
# Builds the viewer as target/desktop-app/LifeEngine.exe, which the shortcut on the owner's desktop
# starts through play.ps1. The post-commit and post-merge hooks run this in the background, so the
# latest valley is usually ready; play.ps1 runs it with --wait, which shows the build and waits for
# one already going. It only runs in the main checkout, never in a session's worktree.
# Log: target/desktop-app/log.txt
set -eu

cd "$(git rev-parse --show-toplevel)"
[ -d .git ] || exit 0

state=target/desktop-app
app="$state/LifeEngine.exe"
mkdir -p "$state"
# One build at a time. A lock older than an hour was left by a build that was cut off.
find "$state" -maxdepth 1 -name lock -mmin +60 -exec rmdir {} \;
said=
until mkdir "$state/lock" 2>/dev/null; do
  [ "${1:-}" = --wait ] || exit 0
  [ -n "$said" ] || echo "A newer valley is being built. One moment..."
  said=yes
  sleep 1
done
trap 'rmdir "$state/lock"' EXIT
trap 'exit 1' HUP INT TERM

version() { git rev-parse HEAD:crates HEAD:Cargo.lock HEAD:Cargo.toml; }

# Goes round again if something was committed while it was building.
while [ ! -f "$app" ] || [ "$(version)" != "$(cat "$state/built" 2>/dev/null)" ]; do
  [ "${1:-}" = --wait ] || exec >"$state/log.txt" 2>&1
  building=$(version)
  cargo build --release -p valley-app --features desktop --target-dir "$state/build"
  cp "$state/build/release/valley-app.exe" "$state/new.exe"
  # Windows lets a running program be moved but not overwritten, so an open valley keeps running.
  rm -f "$state"/old-*.exe 2>/dev/null || true
  [ ! -f "$app" ] || mv "$app" "$state/old-$(date +%s).exe"
  mv "$state/new.exe" "$app"
  echo "$building" >"$state/built"
  now="Life Engine is now $(git log -1 --format='%h %s')"
  echo "$now"
  [ "${1:-}" != --wait ] || echo "$now" >"$state/log.txt"
done
