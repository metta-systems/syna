"""Run from the workspace root via just linux-a11y. Only drive a private X server."""

import os
import subprocess as sp
import sys
import time
from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib


def isolated():
    # Keep the inspector, Orca, X11 clipboard and demo windows on the same private buses.
    with TemporaryDirectory(prefix="syna-a11y-") as home:
        env = dict(PATH=os.environ["PATH"], LANG="C.UTF-8", HOME=home,
                   XDG_RUNTIME_DIR=home, XDG_SESSION_TYPE="x11", GDK_BACKEND="x11",
                   GSETTINGS_BACKEND="memory", GIO_USE_VFS="local",
                   SPEECHD_ADDRESS=f"unix_socket:{home}/speech.sock",
                   PULSE_SERVER=f"unix:{home}/no-audio")
        for key in ("VK_DRIVER_FILES", "VK_ICD_FILENAMES", "CARGO_TARGET_DIR"):
            if key in os.environ:
                env[key] = os.environ[key]
        # Orca checks all same-user processes even across independent session buses.
        # Never replace an existing reader. Isolate PIDs when one is already running.
        isolate = []
        if sp.run(["pgrep", "-x", "-u", str(os.getuid()), "orca"], stdout=sp.DEVNULL).returncode == 0:
            isolate = ["unshare", "--user", "--map-current-user", "--pid", "--fork", "--mount-proc"]
        return sp.run(["xvfb-run", "-a", "-s", "-screen 0 1366x920x24 -nolisten tcp",
                       *isolate, "dbus-run-session", "--", sys.executable, "-u", __file__, home],
                      env=env).returncode


@contextmanager
def process(*args, **kwargs):
    child = sp.Popen(args, **kwargs)
    try:
        yield child
    finally:
        child.terminate()
        try:
            child.wait(timeout=5)
        except sp.TimeoutExpired:
            child.kill()
            child.wait()


def wait_for(description, check, timeout=5):
    deadline = time.monotonic() + timeout
    context = GLib.MainContext.default()
    last_error = None
    while time.monotonic() < deadline:
        while context.iteration(False):
            pass
        try:
            result = check()
            if result:
                return result
        except GLib.Error as error:
            # A mode switch can retire a subtree between GetChildAtIndex and GetRole.
            if error.domain != "atspi_error":
                raise
            last_error = error
        time.sleep(0.05)
    raise RuntimeError(f"Timed out waiting for {description}") from last_error


def bus(dest, path, method, *args):
    return sp.check_output(["gdbus", "call", "--session", "--dest", dest,
                            "--object-path", path, "--method", method, *args], text=True)


def orca_running():
    return bus("org.freedesktop.DBus", "/org/freedesktop/DBus",
               "org.freedesktop.DBus.NameHasOwner", "org.gnome.Orca.Service").strip() == "(true,)"


@contextmanager
def reader(home):
    # Generate real speech requests without playing sound or using the user's speech server.
    (home / "modules").symlink_to("/etc/speech-dispatcher/modules")
    (home / "speechd.conf").write_text(
        'AddModule "espeak-ng" "sd_espeak-ng" "espeak-ng.conf"\n'
        'DefaultModule "espeak-ng"\nAudioOutputMethod "alsa"\nAudioALSADevice "null"\n')
    log = home / "orca.debug"
    with process("speech-dispatcher", "-s", "-c", "unix_socket", "-S", home / "speech.sock",
                 "-P", home / "speech.pid", "-C", home, "-L", home, "-t", "0"):
        wait_for("private Speech Dispatcher", (home / "speech.sock").exists)
        with process("orca", "--debug-file", log) as orca:
            wait_for("Orca session service", orca_running, 20)
            yield
            assert orca.poll() is None, "Orca exited during the checks"
        wait_for("Orca shutdown", lambda: not orca_running())
    # Speech varies with Orca version and verbosity. Report it separately from tree assertions.
    output = [line.split("SPEECH OUTPUT: ", 1)[1].split(" {'", 1)[0]
              for line in log.read_text(errors="replace").splitlines() if "SPEECH OUTPUT: " in line]
    assert output, "Orca did not log any speech"
    print("Orca generated speech (first line per utterance)")
    print("\n".join(output))


def children(node):
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child:
            yield child


def descendants(node):
    for child in children(node):
        yield child
        yield from descendants(child)


def find(root, role, name=None):
    return wait_for(name or role, lambda: next(
        (n for n in descendants(root) if n.get_role() == role and
         (name is None or n.get_name() == name)), None))


def focused(node):
    return node.get_state_set().contains(Atspi.StateType.FOCUSED)


def press(node):
    assert node.do_action(0), node.get_name()


def key(window, chord):
    assert sp.check_output(["xdotool", "getwindowfocus"], text=True).strip() == window
    sp.run(["xdotool", "key", "--delay", "80", chord], check=True)
    time.sleep(0.4)  # Give Orca a chance to process each separate input event.


def check_field(field, window):
    text = "אב 🦀 e\u0301"
    original = Atspi.Text.get_text(field, 0, -1)
    start = original.index("Vega") if original else 0
    end = start + len(text)
    if original:
        assert field.set_selection(0, start, start + 4)
        wait_for("Vega selection", lambda: field.get_n_selections() == 1)
    with process("xclip", "-selection", "clipboard", "-quiet", stdin=sp.PIPE,
                 stderr=sp.DEVNULL) as clipboard:
        clipboard.stdin.write(text.encode())
        clipboard.stdin.close()
        wait_for("clipboard owner", lambda: sp.run(
            ["xclip", "-selection", "clipboard", "-o"], capture_output=True,
            timeout=3).stdout == text.encode())
        key(window, "ctrl+v")
        wait_for("paste", lambda: Atspi.Text.get_text(field, 0, -1) ==
                 original[:start] + text + original[start + 4:])
    assert field.set_selection(0, start, end)

    def selected():
        if field.get_n_selections() != 1:
            return False
        selection = Atspi.Text.get_selection(field, 0)
        return (selection.start_offset, selection.end_offset) == (start, end)

    wait_for("mixed selection", selected)
    key(window, "ctrl+c")
    assert sp.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=3) == text.encode()
    key(window, "Tab")
    wait_for("leaving field", lambda: not focused(field))
    key(window, "shift+Tab")
    wait_for("restored selection", lambda: focused(field) and selected())
    assert field.set_caret_offset(start + 4)
    wait_for("collapsed caret", lambda: field.get_caret_offset() == start + 4
             and not field.get_n_selections())
    print(field.get_name(), "clipboard, selection and caret passed")


def markdown(root, window):
    role = Atspi.Role
    heading = find(root, role.PUSH_BUTTON, "Reading the sky")
    assert heading.grab_focus()
    press(heading)
    wait_for("heading focus", lambda: focused(find(root, role.LABEL, "Reading the sky")))
    paragraph = next(n for n in descendants(root) if n.get_role() == role.LABEL
                     and n.get_name().startswith("Start at the Summer Triangle"))
    assert paragraph.grab_focus()
    wait_for("paragraph focus", lambda: focused(paragraph))
    time.sleep(1)
    link = find(root, role.LINK, "observing log")
    assert "Hyperlink" in link.get_interfaces() and link.get_n_actions()
    assert link.grab_focus()
    wait_for("link focus", lambda: focused(link))
    time.sleep(1)
    assert paragraph.grab_focus()
    wait_for("return to paragraph", lambda: focused(paragraph))
    table = find(root, role.TABLE)
    print("Table interfaces", table.get_interfaces())
    rows = list(children(table))
    assert len(rows) == 4 and all(r.get_role() == role.TABLE_ROW for r in rows)
    cells = [c for row in rows for c in children(row)]
    assert [c.get_role() for c in cells] == [role.COLUMN_HEADER] * 3 + [role.TABLE_CELL] * 9
    labels = [next(children(c)) for c in cells]
    assert [label.get_name() for label in labels] == [
        "Target", "Direction", "Instrument", "Vega", "Overhead", "Naked eye",
        "Lagoon Nebula", "South", "Binoculars", "Andromeda", "Northeast", "Wide lens"]
    assert "Table" in table.get_interfaces()
    assert (Atspi.Table.get_n_rows(table), Atspi.Table.get_n_columns(table)) == (4, 3)
    for i, cell in enumerate(cells):
        row, column = divmod(i, 3)
        assert "TableCell" in cell.get_interfaces()
        assert cell.get_name() == labels[i].get_name()
        assert Atspi.Table.get_accessible_at(table, row, column) == cell
        assert Atspi.Table.get_index_at(table, row, column) == i
        assert Atspi.Table.get_row_at_index(table, i) == row
        assert Atspi.Table.get_column_at_index(table, i) == column
        assert Atspi.Table.get_row_column_extents_at_index(table, i)[:5] == (True, row, column, 1, 1)
        assert Atspi.TableCell.get_table(cell) == table
        assert Atspi.TableCell.get_position(cell) == (True, row, column)
        assert Atspi.TableCell.get_row_column_span(cell) == (row, column, 1, 1)
        if row:
            assert Atspi.TableCell.get_column_header_cells(cell) == [cells[column]]
            assert Atspi.Table.get_column_header(table, column) == cells[column]
    assert table.grab_focus()
    wait_for("first row selection", lambda: Atspi.Table.get_selected_rows(table) == [0])
    assert Atspi.Table.is_row_selected(table, 0)
    assert rows[0].get_state_set().contains(Atspi.StateType.SELECTED)
    assert not rows[0].get_state_set().contains(Atspi.StateType.SELECTABLE)
    assert Atspi.Table.is_selected(table, 0, 0)
    assert not Atspi.Table.is_selected(table, 1, 0)
    assert Atspi.Table.get_n_selected_rows(table) == 1
    assert not Atspi.Table.get_selected_columns(table)
    for i in [*range(12), *reversed(range(12))]:
        assert cells[i].grab_focus()
        wait_for(labels[i].get_name(), lambda: focused(cells[i]))
        assert not focused(labels[i]), "cell and text child both have focus"
    for i in (3, 4, 5, 3):
        assert cells[i].grab_focus()
        wait_for(labels[i].get_name(), lambda: focused(cells[i]))
        time.sleep(1.5)
    for direction, index in (("Right", 4), ("Down", 7), ("Left", 6), ("Up", 3)):
        key(window, "alt+shift+" + direction)
        destination = cells[index]
        wait_for("Orca " + direction, lambda: focused(destination))
        print("Orca table command", direction, "focus", destination.get_name())
        time.sleep(0.8)
    press(find(root, role.PUSH_BUTTON, "Edit document"))
    field = find(root, role.ENTRY, "Markdown source")
    wait_for("source focus", lambda: focused(field))
    check_field(field, window)
    key(window, "ctrl+f")
    check_field(find(root, role.ENTRY, "Find in document"), window)
    key(window, "Escape")
    wait_for("return to editor", lambda: focused(field))


def chat(root, window):
    def message(position):
        for item in descendants(root):
            if item.get_role() == Atspi.Role.LIST_ITEM and focused(item):
                assert item.get_parent().get_attributes()["setsize"] == "100000"
                attrs = item.get_attributes()
                return attrs.get("posinset") == position and attrs.get("setsize") == "100000"
        return False

    for chord, position in (("Home", "1"), ("End", "100000"), ("Home", "1")):
        key(window, chord)
        wait_for("message " + position, lambda: message(position))
        print("AT-SPI message", position, "of 100000")
    key(window, "shift+F10")
    save = find(root, Atspi.Role.MENU_ITEM, "Save")
    remove = find(root, Atspi.Role.MENU_ITEM, "Remove from saved")
    assert focused(save) and not remove.get_state_set().contains(Atspi.StateType.ENABLED)
    assert "Action" not in remove.get_interfaces() or not remove.get_n_actions()
    press(save)
    wait_for("focus after Save", lambda: message("1"))
    key(window, "shift+F10")
    assert focused(find(root, Atspi.Role.MENU_ITEM, "Remove from saved"))
    key(window, "Escape")
    wait_for("focus after Escape", lambda: message("1"))


def editor(root, window):
    node = find(root, Atspi.Role.CHECK_BOX, "Blink caret")
    assert node.grab_focus()
    wait_for("checkbox focus", lambda: focused(node))
    # Separate the initial focus announcement from the first state change.
    time.sleep(1)
    for _ in range(2):
        before = node.get_state_set().contains(Atspi.StateType.CHECKED)
        press(node)
        wait_for("checkbox change", lambda: node.get_state_set().contains(
            Atspi.StateType.CHECKED) != before)
        time.sleep(0.5)
    sample = find(root, Atspi.Role.CHECK_BOX, "Lorem ipsum")
    assert sample.grab_focus()
    wait_for("text sample checkbox focus", lambda: focused(sample))
    time.sleep(0.5)


def demo(desktop, name, test):
    with process(Path(os.getenv("CARGO_TARGET_DIR", "target")) / "debug" / name) as app:
        def window_id():
            if app.poll() is not None:
                raise RuntimeError(f"{name} exited during startup")
            windows = sp.run(["xdotool", "search", "--onlyvisible", "--pid", str(app.pid)],
                             capture_output=True, text=True).stdout.splitlines()
            return windows and windows[0]

        window = wait_for(name, window_id, 60)
        sp.run(["xdotool", "windowfocus", window], check=True)
        root = wait_for(name + " tree", lambda: next(
            (n for n in children(desktop) if n.get_process_id() == app.pid and n.get_child_count()),
            None), 30)
        time.sleep(0.6)
        test(root, window)
        print(name, "AT-SPI assertions passed")


if __name__ == "__main__":
    if len(sys.argv) == 1:
        sys.exit(isolated())
    home = Path(sys.argv[1])
    if not __debug__ or home != Path.home() or not home.name.startswith("syna-a11y-"):
        sys.exit("Run just linux-a11y from the workspace root")
    Atspi.init()
    desktop = Atspi.get_desktop(0)
    bus("org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties.Set",
        "org.a11y.Status", "IsEnabled", "<true>")
    assert not orca_running()
    with reader(home):
        demo(desktop, "list-window", chat)
        demo(desktop, "ui-editor", editor)
        demo(desktop, "markdown-window-ecs", markdown)
