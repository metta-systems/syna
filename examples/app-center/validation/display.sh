#!/usr/bin/env bash
# Intended for a systemd-run transient service in the validation guest.
set -euo pipefail
test "$(hostname)" = syna-p47-snap
test "$(cat /run/systemd/container)" = lxc
export DISPLAY=:77 XDG_RUNTIME_DIR=/run/user/0
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
export DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
if ! test -S "$XDG_RUNTIME_DIR/bus"; then
    dbus-daemon --session --address="$DBUS_SESSION_BUS_ADDRESS" --nofork &
fi
Xvfb :77 -screen 0 1330x850x24 -nolisten tcp &
sleep 1
snap run syna-app-center "$@" > >(cat > /root/probe.log) 2>&1 &
pid=$!
wid=$(timeout 90s xdotool search --sync --onlyvisible --name "App Center" | head -1)
xdotool windowfocus "$wid"
wait "$pid"
