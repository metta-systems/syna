"""A fake Ubuntu Drivers provider for the disposable guest only.

Both candidates are harmless test packages. Ubuntu's hello conflicts with
the local hello-traditional fixture, so PackageKit performs a real switch.
"""
from pathlib import Path
import socket

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

if (socket.gethostname() != 'syna-p47-snap' or
        Path('/run/systemd/container').read_text().strip() != 'lxc'):
    raise SystemExit('Run only in the phase 47 disposable guest')

SERVICE = 'com.ubuntu.Drivers'


def branch(name, support, packages):
    return dbus.Dictionary({
        'name': name, 'support': support, 'packages': dbus.Array(packages, signature='s'),
        'source': 'distro', 'free': True, 'builtin': False,
        'recommended': support == 'PB', 'open_preferred': False,
    }, signature='sv')


class Fixture(dbus.service.Object):
    @dbus.service.method(SERVICE, in_signature='', out_signature='aa{sv}')
    def drivers(self):
        return [{
            'sys_path': '/sys/devices/test-graphics',
            'model': 'Test adapter', 'vendor': 'Syna', 'modalias': 'pci:bc03',
            'drivers': dbus.Array([
                branch('hello-traditional', 'LTSB', ['hello-traditional']),
                branch('hello', 'PB', ['hello', 'sl']),
            ], signature='v'),
        }]


DBusGMainLoop(set_as_default=True)
name = dbus.service.BusName(SERVICE, bus=dbus.SystemBus(), do_not_queue=True)
fixture = Fixture(name, '/com/ubuntu/Drivers')
GLib.MainLoop().run()
