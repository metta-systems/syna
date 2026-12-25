#!/usr/bin/env bash
# Run after snapshotting the disposable guest. No real kernel drivers.
set -euo pipefail
test "$(hostname)" = syna-p47-snap
test "$(cat /run/systemd/container)" = lxc
test ! -f /usr/share/dbus-1/system-services/com.ubuntu.Drivers.service
test ! -e /etc/dbus-1/system.d/syna-fixture.conf
cat >/etc/dbus-1/system.d/syna-fixture.conf <<'XML'
<busconfig>
  <policy user="root">
    <allow own="com.ubuntu.Drivers"/>
    <allow send_destination="com.ubuntu.Drivers"/>
  </policy>
</busconfig>
XML
systemctl reload dbus
systemd-run --unit=driver-fixture python3 /tmp/drivers.py
fixture=$(mktemp -d)
mkdir "$fixture/DEBIAN"
cat >"$fixture/DEBIAN/control" <<'CONTROL'
Package: hello-traditional
Version: 1.0
Maintainer: Test <test@example.invalid>
Architecture: amd64
Description: Disposable branch switch fixture
CONTROL
dpkg-deb --build "$fixture" /tmp/old-branch.deb
dpkg -i /tmp/old-branch.deb
busctl call com.ubuntu.Drivers /com/ubuntu/Drivers com.ubuntu.Drivers drivers
