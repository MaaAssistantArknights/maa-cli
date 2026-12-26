#!/usr/bin/env bash
# Tests `maa daemon` and `maa schedule` with the real service manager of the current user.
#
# This installs and removes services, so do not run it on your own computer.
set -euo pipefail

export PATH="$PWD/target/debug:$PATH"
if [[ "$RUNNER_OS" == "Linux" ]]; then
  sudo loginctl enable-linger "$USER"
  export XDG_RUNTIME_DIR="/run/user/$UID"
fi
set -x

maa daemon install --idle-timeout 60
maa ps
maa daemon install
maa ps
maa daemon stop
if maa ps; then exit 1; fi
maa daemon stop
maa daemon start
maa ps
maa daemon start
maa ps
if [[ "$RUNNER_OS" == "macOS" ]]; then
  # The agent stays loaded when the daemon exits on its own.
  launchctl kill SIGTERM "gui/$UID/com.loong.maa.daemon"
  deadline=$((SECONDS + 30))
  while maa ps; do
    if (( SECONDS >= deadline )); then exit 1; fi
    sleep 1
  done
  maa daemon start
  maa ps
fi
maa daemon restart
maa ps
maa daemon uninstall
if maa ps; then exit 1; fi

# Without a task to execute, neither MaaCore nor a device is needed.
config=$(maa dir config)
mkdir -p "$config/profiles" "$config/tasks"
echo '{ version: 2, device: { type: ADB } }' > "$config/profiles/default.yaml"
echo '{ version: 2, tasks: [{ type: Mall, params: { enable: false } }] }' > "$config/tasks/daily.yaml"

if [[ "$RUNNER_OS" == "macOS" ]]; then
  at=$(date -v+65S +%H:%M)
else
  at=$(date -d '+65 seconds' +%H:%M)
fi
maa schedule add daily --at "$at"
maa schedule list | grep -Fx "$(printf 'daily\t%s\tmaa run daily --batch' "$at")"

log="$(maa dir log)/schedule-daily.log"
output() {
  if [[ "$RUNNER_OS" == "Linux" ]]; then
    sudo journalctl -q --no-pager "_UID=$UID" _SYSTEMD_USER_UNIT=maa-schedule-daily.service
  else
    test -f "$log" && cat "$log"
  fi
}
deadline=$((SECONDS + 150))
until output | grep -F 'All tasks are skipped'; do
  if (( SECONDS >= deadline )); then output; exit 1; fi
  sleep 2
done

maa schedule add daily --at 12:00 -- -p other
list=$(maa schedule list)
test "$(grep -Ec '^daily([[:space:]]|$)' <<< "$list")" = 1
grep -Fx $'daily\t12:00\tmaa run daily --batch -p other' <<< "$list"
maa schedule remove daily
list=$(maa schedule list)
if grep -Eq '^daily([[:space:]]|$)' <<< "$list"; then exit 1; fi
