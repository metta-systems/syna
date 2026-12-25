#!/usr/bin/env bash
# Build an offline, disposable amd64 confinement probe in a clean Ubuntu guest.
# The probe bundles the guest's software renderer. It is not for distribution.
set -euo pipefail
test "$(hostname)" = syna-p47-snap
test "$(cat /run/systemd/container)" = lxc
test "$(dpkg --print-architecture)" = amd64
test "$(snap debug confinement)" = strict
root=$(mktemp -d)
chmod 755 "$root"
mkdir -p "$root"/{meta,bin,lib,usr/share}
install -m 755 /root/app-center "$root/bin/app-center"
for tool in appstreamcli gresource timeout; do
    cp -L "/usr/bin/$tool" "$root/bin/"
done
# GLib must recognize .yml.gz before AppStream can decompress DEP-11.
cp -r /usr/share/mime /usr/share/X11 "$root/usr/share/"
cp /usr/share/vulkan/icd.d/lvp_icd.json "$root/"
mkdir -p "$root/usr/share/fonts/truetype"
cp -r /usr/share/fonts/truetype/ubuntu "$root/usr/share/fonts/truetype/"
theme=${YARU_THEME:-/usr/share/themes/Yaru/gtk-3.0}
if test -f "$theme/gtk.css"; then
    mkdir -p "$root/usr/share/themes/Yaru"
    cp -r "$theme" "$root/usr/share/themes/Yaru/"
fi
lib=/usr/lib/x86_64-linux-gnu
for soname in libvulkan.so.1 libvulkan_lvp.so libxkbcommon-x11.so.0 libxkbcommon.so.0 \
    libX11.so.6 libX11-xcb.so.1 libXrandr.so.2 libXi.so.6 libXcursor.so.1 \
    libXinerama.so.1 libXrender.so.1 libXfixes.so.3; do
    cp -L "$lib/$soname" "$root/lib/"
done
ldd "$root"/bin/* "$root"/lib/* | awk '$2=="=>" && $3 ~ /^\// {print $3}' | sort -u |
while read -r path; do
    test -e "/snap/core26/current$path" || cp -L "$path" "$root/lib/"
done
cat >"$root/meta/snap.yaml" <<'YAML'
name: syna-app-center
version: '47'
summary: Syna App Center confinement check
description: Disposable Ubuntu desktop test
architectures: [amd64]
base: core26
grade: devel
confinement: strict
slots:
  activation:
    interface: dbus
    bus: session
    name: org.syna.AppCenter
apps:
  syna-app-center:
    command: bin/app-center
    slots: [activation]
    plugs: [desktop, desktop-legacy, x11, wayland, opengl, network, appstream-metadata, snapd-control, packagekit-control, ubuntu-drivers-observe]
    environment:
      PATH: $SNAP/bin:$PATH
      LD_LIBRARY_PATH: $SNAP/lib
      XDG_DATA_DIRS: $SNAP/usr/share:/usr/share
      XLOCALEDIR: $SNAP/usr/share/X11/locale
      XKB_CONFIG_ROOT: $SNAP/usr/share/X11/xkb
      VK_DRIVER_FILES: $SNAP/lvp_icd.json
      WGPU_BACKEND: vulkan
      SYNA_TRACE_YARU: '1'
YAML
snap pack --compression=lzo "$root" /tmp
