"""Run Syna on Vesper and verify startup, scanout and USB input."""

import argparse
from functools import partial
import json
import os
import re
from pathlib import Path
import subprocess
import time

METTA = Path(__file__).resolve().parent
VESPER = METTA.parent.parent / "vesper"
OUTPUT = VESPER / "target/syna-qemu"
KERNEL = OUTPUT / "syna.bin"
LOG = OUTPUT / "boot.log"
REFERENCE = OUTPUT / "counter.ppm"
SCREEN = OUTPUT / "screen.ppm"
STARTUP = b"I syna-probe: syna-probe PASS samples=1024 sum=262400"
COUNTER = b"I syna-probe: counter PASS frames=3 final=Count: 1 idle=[0, 0, 0, 0, 0, 0, 0]"
WIDGETS = b"I syna-probe: widgets PASS locale=es pointer=1 keyboard=0 idle"


def run(*arguments):
    subprocess.run(arguments, cwd=VESPER, check=True)


def components(name):
    return subprocess.check_output(
        ["just", "--evaluate", name], cwd=VESPER, text=True
    ).split()


def build_component(output, rustflags, profile, *arguments):
    run(
        "target/debug/alruna",
        "--bsp", "build/bsp/raspberry-pi.kdl",
        "--profiles", "build/profiles.kdl",
        "--sources", METTA / "sources.compdl",
        "--image", METTA / "image.compdl",
        "build", "--boards", "rpi3+rpi4+rpi5", "--profile", profile,
        "--target-dir", output, "--cargo-profile", "release",
        *rustflags, *arguments,
    )


def read_ppm(path):
    header, size, depth, pixels = path.read_bytes().split(b"\n", 3)
    width, height = map(int, size.split())
    if header != b"P6" or depth != b"255" or len(pixels) != width * height * 3:
        raise SystemExit(f"Invalid frame in {path}")
    return width * 3, pixels


def wait_for_usb(keyboard, mouse):
    devices = ("keyboard", "mouse")
    for kind, selection in zip(devices, (keyboard, mouse)):
        if selection:
            print(f"Waiting for USB {kind} {selection}", flush=True)
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        log = LOG.read_bytes().lower()
        if all(
            f"usb boot {kind} (usb {selection or ''}".encode() in log
            for kind, selection in zip(devices, (keyboard, mouse))
        ):
            return
        time.sleep(0.1)
    raise SystemExit(f"USB keyboard and mouse did not enumerate. See {LOG}")


def check_input(execute, left, top, pitch, screen):
    def digit(frame):
        # The value is on the second line, above both buttons and the pointer.
        return b"".join(frame[offset:offset + 48] for offset in (
            row * pitch + left * 3 for row in range(top + 16, top + 32)
        ))

    seen = {b"0": digit(screen)}

    def command(text):
        execute("human-monitor-command", **{"command-line": text})
        time.sleep(0.15)

    def verify(expected):
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            values = re.findall(rb"syna-probe: counter value=(\d+)", LOG.read_bytes())
            if values == expected:
                execute("screendump", filename=str(OUTPUT / "input.ppm"))
                current = digit(read_ppm(OUTPUT / "input.ppm")[1])
                value = expected[-1]
                if value in seen and current == seen[value]:
                    return
                if value not in seen and current not in seen.values():
                    seen[value] = current
                    return
            time.sleep(0.1)
        raise SystemExit(f"USB input or scanout mismatch. Expected {expected}, got {values}. See {LOG}")

    # Vesper starts the pointer at the output centre. Click Add, then
    # activate the focused button by keyboard and tab to Reset.
    centre_x, centre_y = (pitch // 3) // 2, (len(screen) // pitch) // 2
    command(f"mouse_move {left + 70 - centre_x} {top + 80 - centre_y}")
    command("mouse_button 1")
    command("mouse_button 0")
    verify([b"1"])
    # Release Space while the press transition is still running.
    command("sendkey spc 35")
    verify([b"1", b"2"])
    command("sendkey tab")
    command("sendkey ret")
    verify([b"1", b"2", b"0"])
    print("USB mouse and keyboard passed. Counter 0 → 1 → 2 → 0.")
    check_motion(execute)
    check_clients(execute, command, verify, left, top, pitch)
    check_recovery(execute, command, verify)


def check_recovery(execute, command, verify):
    start = LOG.stat().st_size

    def wait(marker):
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            trace = LOG.read_bytes()[start:]
            if marker in trace:
                return trace
            time.sleep(0.025)
        raise SystemExit(f"Missing {marker!r} during overflow check. See {LOG}")

    expected = [b"1", b"2", b"0", b"1", b"2"]
    for value in range(3, 8):
        execute("human-monitor-command", **{"command-line": "sendkey spc 30"})
        time.sleep(0.08)
        expected.append(str(value).encode())
    verify(expected)
    start = LOG.read_bytes().rindex(b"counter value=7")
    wait(b"syna-probe: idle ticks=")
    command("mouse_button 2")
    command("mouse_button 0")
    wait(b"counter paused for overflow")
    check_measurements(LOG.read_bytes())

    # Queue the press, exhaust the posted buffers, then lose the release.
    # The first delivery after the receiver drains must carry Dropped.
    for event in ["mouse_button 1", *(["mouse_move 1 0", "mouse_move -1 0"] * 8), "mouse_button 0"]:
        execute("human-monitor-command", **{"command-line": event})
        time.sleep(0.025)
    wait(b"counter resumed")
    command("mouse_move 1 0")
    command("mouse_move -1 0")
    recovered = wait(b"snapshot recovered")
    if not re.search(rb"snapshot recovered window=\d+ events=3", recovered):
        raise SystemExit("Expected focus reset, restored focus and pointer position")
    command("mouse_button 1")
    command("mouse_button 0")
    verify(expected + [b"8"])
    print("Dropped input recovered from snapshot. Next click advanced 7 → 8.")


def check_measurements(trace):
    totals = re.search(rb"idle_returns=(\d+) empty=(\d+) commits=(\d+) bytes=(\d+)", trace)
    if not totals:
        raise SystemExit(f"Missing guest counters. See {LOG}")
    returns, empty, commits, copied = map(int, totals.groups())
    damage = re.findall(rb"idle ticks=\d+ commits=(\d+) pixels=(\d+)", trace)
    if (not returns or empty or commits != sum(int(count) for count, _ in damage)
            or copied != 4 * sum(int(pixels) for _, pixels in damage)):
        raise SystemExit(f"Unexpected idle returns or copy totals {totals[0]!r}. See {LOG}")
    print(totals[0].decode())
    memory = re.findall(rb"counter heap_live=(\d+) heap_peak=(\d+) stack_used=(\d+)", trace)
    latency = re.search(rb"input_commit_ns n=(\d+) p50=(\d+) p95=(\d+) p99=(\d+)", trace)
    if not memory or not latency:
        raise SystemExit(f"Missing memory or input measurements. See {LOG}")
    live, peak, stack = map(int, memory[-1])
    count, median, high, tail = map(int, latency.groups())
    if not (0 < live <= peak <= 4 << 20 and 0 < stack < 2 << 20
            and 0 < count <= 128 and 0 < median <= high <= tail):
        raise SystemExit(f"Invalid guest measurements. See {LOG}")
    print(f"Counter heap {live} B live, {peak} B peak, stack {stack} B. {latency[0].decode()}")


def check_clients(execute, command, verify, left, top, pitch):
    # Move from Add to the palette. Probe the underline, away from the cursor.
    def pixel(frame, x, y):
        start = y * pitch + 3 * x
        return frame[start:start + 3]

    def wait_for_palette(origin, selected, closed=False):
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            execute("screendump", filename=str(OUTPUT / "palette.ppm"))
            frame = read_ppm(OUTPUT / "palette.ppm")[1]
            markers = [pixel(frame, origin + 20 + 50 * index, 168) for index in range(4)]
            underline = bytes([255, 255, 255])
            if (
                markers[selected] == underline
                and markers.count(underline) == 1
                and pixel(frame, origin, 60) == bytes([112, 238, 224])
                and (not closed or pixel(frame, 460, 168) == pixel(frame, 0, 0))
            ):
                return frame
            time.sleep(0.05)
        raise SystemExit(f"Palette at {origin} did not show selection {selected}. See {LOG}")

    def counter_pixels(frame):
        stride, reference = read_ppm(REFERENCE)
        rows = len(reference) // stride
        return b"".join(
            frame[offset:offset + stride]
            for offset in (row * pitch + left * 3 for row in range(top, top + rows))
        )

    dx, dy = 510 - (left + 70), 120 - (top + 80)
    command(f"mouse_move {dx} {dy}")
    command("mouse_button 1")
    command("mouse_button 0")
    initial = counter_pixels(wait_for_palette(440, 0))
    command("sendkey spc")
    if counter_pixels(wait_for_palette(440, 1)) != initial:
        raise SystemExit("Palette input changed the counter")
    command("sendkey esc")
    wait_for_palette(704, 0, closed=True)
    command("sendkey ret")
    if counter_pixels(wait_for_palette(704, 1, closed=True)) != initial:
        raise SystemExit("Recreating the palette changed the counter")

    # Return to the original counter and verify both pointer and keyboard focus.
    command(f"mouse_move {-dx} {-dy}")
    command("mouse_button 1")
    command("mouse_button 0")
    command("sendkey spc")
    verify([b"1", b"2", b"0", b"1", b"2"])
    trace = LOG.read_bytes()
    reopened = trace.split(b"peer reopened old=")[-1]
    if b"peer focus=false" not in reopened or b"peer selected=2" in reopened:
        raise SystemExit("The palette retained keyboard focus")
    for marker in (b"peer isolation PASS", b"counter isolation and resize PASS",
                   b"peer reopened old="):
        if marker not in trace:
            raise SystemExit(f"Missing {marker!r}. See {LOG}")
    print("Two clients passed isolation, resize rejection, focus transfer and window recreation.")


def check_motion(execute):
    # The guest reports a burst when it drops the final deadline and
    # returns to blocking input. Do not assume a particular QEMU speed.
    settled = re.compile(rb"syna-probe: idle ticks=(\d+) commits=(\d+) pixels=(\d+)")
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        trace = LOG.read_bytes()
        if settled.search(trace.split(b"syna-probe: counter value=0")[-1]):
            break
        time.sleep(0.05)
    else:
        raise SystemExit(f"Animation failed to settle. See {LOG}")

    bursts = settled.findall(trace)
    ticks, commits, copied = (sum(map(int, column)) for column in zip(*bursts))
    _, reference = read_ppm(REFERENCE)
    full = commits * (len(reference) // 3)
    if ticks < 2 or commits < 2 or not 0 < copied < full:
        raise SystemExit(f"Expected scheduled animation and partial damage, got {bursts!r}")

    def capture():
        execute("screendump", filename=str(OUTPUT / "input.ppm"))
        return read_ppm(OUTPUT / "input.ppm")[1]

    # Let queued composition reach scanout before comparing idle frames.
    time.sleep(0.1)
    before = capture()
    time.sleep(0.25)
    after = LOG.read_bytes()
    if (
        settled.findall(after) != bursts
        or before != capture()
        or b"PANICKED:" in after
        or b"FAULT: syna_probe" in after
    ):
        raise SystemExit(f"Guest did not remain idle. See {LOG}")
    print(f"Motion settled after {ticks} timer samples. {commits} commits copied "
          f"{copied}/{full} pixels. Idle scanout stable.")


def check_display(guest, interactive, keyboard, mouse):
    def execute(command, **arguments):
        guest.stdin.write(json.dumps(dict(execute=command, arguments=arguments)).encode() + b"\n")
        guest.stdin.flush()
        for line in guest.stdout:
            response = json.loads(line)
            if "return" in response:
                return
            if "error" in response:
                raise SystemExit(response["error"])
        raise SystemExit("QEMU monitor disconnected")

    execute("qmp_capabilities")
    row_bytes, reference = read_ppm(REFERENCE)
    # A commit queues composition. Wait for scanout and discover window placement.
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        execute("screendump", filename=str(SCREEN))
        pitch, screen = read_ppm(SCREEN)
        start = screen.find(reference[:row_bytes])
        while start >= 0:
            if start % 3 == 0 and start % pitch + row_bytes <= pitch and all(
                screen[start + row * pitch:start + row * pitch + row_bytes]
                == reference[row * row_bytes:(row + 1) * row_bytes]
                for row in range(len(reference) // row_bytes)
            ):
                left, top = start % pitch // 3, start // pitch
                print(f"Counter matched scanout at ({left}, {top}). See {SCREEN}")
                wait_for_usb(keyboard, mouse)
                if not interactive:
                    check_input(execute, left, top, pitch, screen)
                return
            start = screen.find(reference[:row_bytes], start + 1)
        time.sleep(0.1)
    raise SystemExit(f"Counter missing or mismatched. Compare {SCREEN} with {REFERENCE}")


def usb_device(value):
    if not re.fullmatch(r"[0-9a-fA-F]{4}:[0-9a-fA-F]{4}", value):
        raise argparse.ArgumentTypeError("expected USB VID:PID in hex")
    if "0000" in value.split(":"):
        raise argparse.ArgumentTypeError("USB wildcard selectors are not allowed")
    return value.lower()


def usb_port(kind, selection):
    if selection is None:
        return kind
    vendor, product = selection.split(":")
    return f"usb-host,vendorid=0x{vendor},productid=0x{product}"


def boot(references, display, keyboard, mouse):
    command = [
        os.environ.get("QEMU", "qemu-system-aarch64"),
        "-M", "raspi3b", "-qmp", "stdio",
        "-device", "usb-hub,port=1",
        "-device", usb_port("usb-kbd", keyboard) + ",port=1.1",
        "-device", usb_port("usb-mouse", mouse) + ",port=1.2",
        "-chardev", f"file,path={LOG},mux=on,id=console", "-serial", "chardev:console",
        "-semihosting-config", "enable=on,userspace=on,chardev=console",
        "-dtb", "targets/bcm2710-rpi-3-b-plus.dtb", "-kernel", KERNEL,
    ]
    if not display:
        command.extend(["-display", "none"])
    LOG.write_bytes(b"")
    with LOG.open("rb") as reader:
        guest = subprocess.Popen(
            command, cwd=VESPER, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        )
        try:
            deadline = time.monotonic() + 60
            partial = b""
            expected = [
                STARTUP, COUNTER, WIDGETS,
                b"I syna-probe: shaping PASS " + references[0],
                b"I syna-probe: window PASS",
                b"I syna-probe: pixels PASS " + references[1],
            ]
            while time.monotonic() < deadline:
                trace = partial + reader.read()
                if b"PANICKED:" in trace or b"FAULT: syna_" in trace:
                    break
                while expected:
                    marker = expected[0]
                    if marker not in trace:
                        result = re.search(rb"I syna-probe: (shaping|pixels) PASS ([0-9a-f]{16})", trace)
                        if result and marker.startswith(result.group(0)[:-16]):
                            raise SystemExit(f"Expected {marker!r}, got {result.group(0)!r}. See {LOG}")
                        break
                    trace = trace.split(expected.pop(0), 1)[1]
                if not expected:
                    print(f"Metta shaping matched desktop {references[0].decode()}.")
                    print(f"Metta pixels matched desktop {references[1].decode()}.")
                    print(f"Guest log at {LOG}", flush=True)
                    check_display(guest, display, keyboard, mouse)
                    if display:
                        print("Click Sumar to add. Focus the palette and use Space to cycle or Escape to reopen it once.", flush=True)
                        if guest.wait() != 0:
                            raise SystemExit(f"QEMU failed. See {LOG}")
                    return
                partial = trace[-128:]
                if guest.poll() is not None:
                    break
                time.sleep(0.1)
            raise SystemExit(f"Missing guest log {expected[0]!r}. See {LOG}")
        finally:
            guest.terminate()
            try:
                guest.wait(timeout=3)
            except subprocess.TimeoutExpired:
                guest.kill()
                guest.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--hardware", action="store_true", help="build the Pi image without starting QEMU")
    mode.add_argument("--display", action="store_true", help="keep the QEMU display open after the replay")
    parser.add_argument("--keyboard", type=usb_device, metavar="VID:PID")
    parser.add_argument("--mouse", type=usb_device, metavar="VID:PID")
    args = parser.parse_args()
    if not args.display and (args.keyboard or args.mouse):
        parser.error("USB passthrough requires --display")
    os.environ.setdefault("RUSTUP_TOOLCHAIN", "nightly")
    output = VESPER / "target/syna-hw" if args.hardware else OUTPUT
    kernel = output / "syna.bin"
    output.mkdir(parents=True, exist_ok=True)
    references = subprocess.check_output(
        ["cargo", "run", "--quiet", "-p", "counter", "--features", "render",
         "--example", "counter-shaping"], cwd=METTA.parent, env={**os.environ, "SYNA_REFERENCE_PPM": str(output / "counter.ppm")},
    ).splitlines()
    if len(references) != 2 or not all(re.fullmatch(rb"[0-9a-f]{16}", value) for value in references):
        raise SystemExit(f"Invalid desktop results {references!r}")
    run("just", "_alruna")

    build = partial(build_component, output, [] if args.hardware else ["--rustflags", "--cfg qemu"])
    build("user", "--source", "syna", "syna-probe")
    build("nucleus", "nucleus")
    build("privileged", *components("privileged_components"))
    build("cpu-start", *components("cpu_start_components"))
    build("user", *components("driver_components"), "sdhost-bcm2835", "log-server", "fat-fs")
    build("kickstart", "--features", "image", "kickstart")
    run("rust-objcopy", "--strip-all", "-O", "binary",
        output / "aarch64-metta-none-eabi/release/kickstart", kernel)
    if args.hardware:
        print(f"{kernel} ({kernel.stat().st_size} bytes)")
        print(f"Expected shaping {references[0].decode()} and pixels {references[1].decode()}")
    else:
        boot(references, args.display, args.keyboard, args.mouse)
