"""Build the external guest with Vesper's Alruna and verify its boot log."""

import argparse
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


def build(profile, *arguments):
    run(
        "target/debug/alruna",
        "--bsp", "build/bsp/raspberry-pi.kdl",
        "--profiles", "build/profiles.kdl",
        "--sources", METTA / "sources.compdl",
        "--image", METTA / "image.compdl",
        "build", "--boards", "rpi3+rpi4+rpi5", "--profile", profile,
        "--target-dir", OUTPUT, "--cargo-profile", "release",
        "--rustflags", "--cfg qemu", *arguments,
    )


def read_ppm(path):
    header, size, depth, pixels = path.read_bytes().split(b"\n", 3)
    width, height = map(int, size.split())
    if header != b"P6" or depth != b"255" or len(pixels) != width * height * 3:
        raise SystemExit(f"Invalid frame in {path}")
    return width * 3, pixels


def check_display(guest):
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
                print(f"Counter matched scanout at ({start % pitch // 3}, {start // pitch}). See {SCREEN}")
                return
            start = screen.find(reference[:row_bytes], start + 1)
        time.sleep(0.1)
    raise SystemExit(f"Counter missing or mismatched. Compare {SCREEN} with {REFERENCE}")


def boot(references, display):
    command = [
        os.environ.get("QEMU", "qemu-system-aarch64"),
        "-M", "raspi3b", "-qmp", "stdio",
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
                if b"PANICKED:" in trace or b"FAULT: syna_probe" in trace:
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
                    check_display(guest)
                    if display:
                        print("Counter replay complete. Close QEMU to exit.", flush=True)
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
    parser.add_argument("--display", action="store_true", help="keep the QEMU display open after the replay")
    args = parser.parse_args()
    os.environ.setdefault("RUSTUP_TOOLCHAIN", "nightly")
    OUTPUT.mkdir(parents=True, exist_ok=True)
    references = subprocess.check_output(
        ["cargo", "run", "--quiet", "-p", "counter", "--features", "render",
         "--example", "counter-shaping"], cwd=METTA.parent, env={**os.environ, "SYNA_REFERENCE_PPM": str(REFERENCE)},
    ).splitlines()
    if len(references) != 2 or not all(re.fullmatch(rb"[0-9a-f]{16}", value) for value in references):
        raise SystemExit(f"Invalid desktop results {references!r}")
    run("just", "_alruna")
    build("user", "--source", "syna", "syna-probe")
    build("nucleus", "nucleus")
    build("privileged", *components("privileged_components"))
    build("cpu-start", *components("cpu_start_components"))
    build("user", *components("driver_components"), "sdhost-bcm2835", "log-server", "fat-fs")
    build("kickstart", "--features", "image", "kickstart")
    run("rust-objcopy", "--strip-all", "-O", "binary",
        OUTPUT / "aarch64-metta-none-eabi/release/kickstart", KERNEL)
    boot(references, args.display)
