# Disposable Linux transaction checks

These commands change packages **inside fresh LXD containers only**. Run
from the repository root with a local LXD server, outbound network access
and the default isolated container profile. Do not mount the host filesystem
or forward its D-Bus or snapd sockets. Use unused instance names. The probe
checks the LXC marker and hostname and can only request the scenarios in
[guest.rs](guest.rs). It links the application workers directly. The normal
App Center binary has no automatic confirmation option.

## Build and prepare

```sh
cargo build --locked -p app-center --message-format json >target/app-center-artifacts.json
python3 examples/app-center/validation/build.py <target/app-center-artifacts.json
lxc launch ubuntu:24.04 syna-p47-noble -c limits.memory=2GiB -c limits.cpu=2
lxc launch ubuntu:26.04 syna-p47-test -c limits.memory=3GiB -c limits.cpu=2
for instance in syna-p47-noble syna-p47-test; do
  lxc exec "$instance" -- bash -ec 'cloud-init status --wait
    apt-get update
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends packagekit snapd
    dpkg-query -W packagekit snapd'
  lxc snapshot "$instance" clean
  lxc file push target/phase47/guest "$instance/tmp/guest"
done
```

The December 27 run used the locally cached 24.04 image `ee3016f85cc4`
and Ubuntu 26.04.1. PackageKit versions were `1.2.8-2ubuntu1.5` and
`1.3.4-3ubuntu1.2`. Snapd was `2.78+ubuntu24.04` and `2.78+ubuntu26.04`.
The reduced probe ran on both releases. A graphical binary built against
glibc 2.43 requires the newer guest.

## PackageKit

```sh
lxc exec syna-p47-noble -- bash -ec '
  /tmp/guest install apply
  dpkg-query -W hello
  /tmp/guest remove apply
  ! dpkg-query -W hello
  ! /tmp/guest missing
  ! runuser -u ubuntu -- /tmp/guest install apply
  mkdir -p /tmp/old/DEBIAN
  printf "Package: hello\nVersion: 1.0\nMaintainer: Test <test@example.invalid>\nArchitecture: amd64\nDescription: Disposable update fixture\n" >/tmp/old/DEBIAN/control
  dpkg-deb --build /tmp/old /tmp/hello.deb
  /tmp/guest local apply
  dpkg-query -W hello
  /tmp/guest update apply
  dpkg-query -W hello
  /tmp/guest remove apply'
```

The archive supplied `2.10-3build1`. The unprivileged user received
PackageKit error 48. The local package started at `1.0` and upgraded
to the archive version. The review includes the exact package IDs,
local file metadata and SHA-256 digest. Without a second argument the
probe stops after the simulation.

## Snapd

```sh
lxc exec syna-p47-noble -- bash -ec '
  snap wait system seed.loaded
  /tmp/guest snap apply
  ! /tmp/guest refresh apply
  /tmp/guest unsnap apply
  snap install hello-world --revision=27
  snap list hello-world
  /tmp/guest refresh apply
  snap list hello-world
  /tmp/guest unsnap apply'
lxc exec syna-p47-test -- bash -ec '
  snap wait system seed.loaded
  /tmp/guest snap apply
  /tmp/guest unsnap apply
  ! /tmp/guest snap cancel
  ! snap list hello-world
  /tmp/guest snap apply
  snap list hello-world
  /tmp/guest unsnap apply
  ! snap list hello-world'
```

Wait for prerequisite downloads on a fresh instance. Check `snap changes`
if interrupted. With the base already installed, cancelling on first
progress left no hello-world. Retry installed revision 29 (6.4).
The pinned external installation of revision 27 (6.3) upgraded to 29.
The store can withdraw older revisions or publish newer ones.

## Cleanup

Stop only the instances created above. Restore the clean snapshot before
a repeat or delete the instances after testing.

```sh
lxc stop syna-p47-noble
lxc stop syna-p47-test
lxc delete syna-p47-noble
lxc delete syna-p47-test
```

## Graphical check on Ubuntu 26.04

Use the disposable instance before cleanup. Test the actual review page
with the same worker as the probe. For an interactive guest desktop
run `app-center --route '/snap?snap=hello-world'`. The headless equivalent
uses a private display in the guest.

```sh
lxc file push target/debug/app-center syna-p47-test/root/
lxc exec syna-p47-test -- bash -ec '
  apt-get update
  DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends xvfb xauth xdotool mesa-vulkan-drivers libvulkan1 libxkbcommon-x11-0 libxrandr2 libxi6 libxcursor1 libxinerama1 libx11-xcb1 libxrender1 libxfixes3 fonts-ubuntu dbus-x11 scrot appstream packagekit
  export DISPLAY=:77 WGPU_BACKEND=vulkan XDG_RUNTIME_DIR=/run/user/0
  mkdir -p "$XDG_RUNTIME_DIR"
  chmod 700 "$XDG_RUNTIME_DIR"
  Xvfb :77 -screen 0 1330x850x24 -nolisten tcp &
  sleep 1
  dbus-run-session -- /root/app-center --route "/snap?snap=hello-world"'
```

In another terminal use `lxc exec syna-p47-test -- bash`, export
`DISPLAY=:77` and focus the client with
`xdotool search --onlyvisible --name 'App Center' windowfocus`.
Inspect `scrot -o /root/ui.png` after each step using
`lxc file pull syna-p47-test/root/ui.png target/phase47/` from the host.
Click with `xdotool mousemove X Y sleep 0.6 mousedown 1 sleep 0.2 mouseup 1`.
Check the review target before confirmation. Use `snap list hello-world`
to compare the daemon state with Details after closing the review.
The root guest session does not exercise a graphical PolicyKit prompt.

For the local Deb UI check, run the three fixture commands from the
PackageKit section (mkdir, printf and dpkg-deb) inside syna-p47-test.
Use the same display and launch `dbus-run-session -- /root/app-center /tmp/hello.deb`.
Confirm installation and check `dpkg-query -W hello` reports 1.0.
Confirm removal and check the package is absent.

## Graphical authorization as a regular user

The 26.04.1 check used PackageKit 1.3.4-3ubuntu1.2. Prepare a clean guest
as above with the desktop dependencies and the hello 1.0 file. Add
`policykit-1-gnome python3-gi gir1.2-atspi-2.0 at-spi2-core` to the guest
packages. The following commands run **inside the disposable guest**.
Use a temporary password only in that guest.

```sh
install -m 755 /root/app-center /tmp/app-center
passwd ubuntu
systemd-run --uid=ubuntu -p PAMName=login --working-directory=/home/ubuntu \
  /usr/bin/dbus-run-session -- bash -ec '
    export DISPLAY=:77 WGPU_BACKEND=vulkan
    Xvfb :77 -screen 0 1330x850x24 -nolisten tcp &
    sleep 2
    /usr/lib/policykit-1-gnome/polkit-gnome-authentication-agent-1 &
    exec /tmp/app-center /tmp/hello.deb'
```

Use a fresh display for the session. Focus the window and confirm the local
install in the review, then authenticate at the PolicyKit prompt. Verify
`dpkg-query -W hello` reports 1.0 and the page offers Uninstall. Cancel the
removal prompt once. Verify PackageKit error 48 and Retry, then retry,
review again and authenticate. Confirm removal using `dpkg-query -W hello`
and check `journalctl -u packagekit` for the calling UID and result.
Destroy the disposable guest when done.

## Desktop activation and Wayland

Use an isolated session bus and fresh HOME, XDG_DATA_HOME, XDG_CONFIG_HOME
and XDG_RUNTIME_DIR to keep test associations out of the user's desktop.
With Xvfb and xfwm4 running, put `target/debug` on PATH and run the
following from the repository root in that session.

```sh
mkdir -p "$XDG_DATA_HOME/applications"
cp examples/app-center/desktop/org.syna.AppCenter.desktop "$XDG_DATA_HOME/applications/"
update-desktop-database "$XDG_DATA_HOME/applications"
for mime in x-scheme-handler/snap x-scheme-handler/appcenter application/vnd.debian.binary-package
do
    gio mime "$mime" org.syna.AppCenter.desktop
done
gio open appcenter://addons/media-support
wid=$(xdotool search --sync --onlyvisible --name 'App Center' | head -1)
xdotool windowminimize --sync "$wid"
gio open snap://vlc
xdotool search --sync --onlyvisible --name 'App Center'
app-center --updates
```

Allow the desktop to settle between commands. Check each destination with
Orca and compare the active window ID with `$wid`. Repeat with
`gio open "$SYNA_TEST_DEB"` using a local Deb path containing a space.
Do not confirm any package changes on the host.

For a native Wayland smoke check, run Weston 14 under Xvfb on a private
runtime directory. Focus the Weston window and run the application with
DISPLAY unset in the same private session.

```sh
weston -B x11 --renderer=pixman --shell=kiosk -S wayland-test --no-config --width=1440 --height=910 &
xdotool search --sync --onlyvisible --name Weston windowfocus
env -u DISPLAY WAYLAND_DISPLAY=wayland-test WGPU_BACKEND=vulkan target/debug/app-center --smoke
```

## Strict Snap and driver switching

This amd64 check builds a local test Snap with the guest's software Vulkan
renderer. Use a fresh, isolated 26.04 guest. The fixture takes the Ubuntu
Drivers bus name inside that guest. It never requests a kernel module.
Build the graphical binary as above, then run from the workspace root.

```sh
lxc launch ubuntu:26.04 syna-p47-snap -c limits.memory=3GiB -c limits.cpu=3
lxc exec syna-p47-snap -- bash -ec '
  cloud-init status --wait
  apt-get update
  snap wait system seed.loaded
  snap install core26
  DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    packagekit appstream xvfb xauth xdotool mesa-vulkan-drivers libvulkan1 \
    libxkbcommon-x11-0 libxrandr2 libxi6 libxcursor1 libxinerama1 libx11-xcb1 \
    libxrender1 libxfixes3 fonts-ubuntu dbus-x11 scrot squashfs-tools \
    python3-dbus python3-gi shared-mime-info libglib2.0-bin
  apt-get -o Acquire::IndexTargets::deb::DEP-11-icons::DefaultEnabled=true update
  cd /tmp
  apt-get download yaru-theme-gtk
  dpkg-deb -x yaru-theme-gtk*.deb /tmp/yaru'
lxc file push examples/app-center/validation/{pack,display,device}.sh target/debug/app-center syna-p47-snap/root/
lxc file push examples/app-center/validation/drivers.py syna-p47-snap/tmp/
lxc exec syna-p47-snap -- bash -ec '
  YARU_THEME=/tmp/yaru/usr/share/themes/Yaru/gtk-3.0 bash /root/pack.sh
  snap install --dangerous /tmp/syna-app-center_47_amd64.snap
  for plug in appstream-metadata packagekit-control snapd-control ubuntu-drivers-observe; do
    snap connect syna-app-center:$plug
  done'
lxc snapshot syna-p47-snap clean
lxc exec syna-p47-snap -- bash -ec '
  bash /root/device.sh
  systemd-run --unit=drivers47 bash /root/display.sh --route /additionalDrivers'
```

Open a shell with `lxc exec syna-p47-snap -- bash`. Inspect the process
label with `ps -C app-center -o pid,label` and resources in `/root/probe.log`.
Use the X11 instructions above on display :77. Switch Test adapter from
hello-traditional to recommended hello. Review the removal and both installs.
After confirmation, check `dpkg-query -W hello sl` and verify the conflicting
package is gone. Uninstall the branch and verify both packages are absent.

In the same guest, test activation and select each package format in Search.
Wait for results before opening Manage. Verify both launches reuse one PID.

```sh
export DISPLAY=:77 XDG_RUNTIME_DIR=/run/user/0
export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/0/bus
snap run syna-app-center --search vlc
snap run syna-app-center --updates
```

Exit the guest and run `lxc delete --force syna-p47-snap` to discard the
instance and snapshot. The local Snap requires manual interface connections.
This check covers strict confinement with a root session and simulated
hardware. Use the regular-user check above for interactive authorization.
