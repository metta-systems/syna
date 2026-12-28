"""Build the external guest with Vesper's Alruna and verify its boot log."""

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


def boot(references):
    command = [
        os.environ.get("QEMU", "qemu-system-aarch64"),
        "-M", "raspi3b", "-display", "none", "-monitor", "none",
        "-chardev", "stdio,mux=on,id=console", "-serial", "chardev:console",
        "-semihosting-config", "enable=on,userspace=on,chardev=console",
        "-dtb", "targets/bcm2710-rpi-3-b-plus.dtb", "-kernel", KERNEL,
    ]
    with LOG.open("wb") as output, LOG.open("rb") as reader:
        guest = subprocess.Popen(
            command, cwd=VESPER, stdin=subprocess.DEVNULL,
            stdout=output, stderr=subprocess.STDOUT,
        )
        try:
            deadline = time.monotonic() + 60
            partial = b""
            expected = [STARTUP, COUNTER, WIDGETS]
            results = list(zip((b"shaping", b"pixels"), references))
            while time.monotonic() < deadline:
                trace = partial + reader.read()
                if b"PANICKED:" in trace or b"FAULT: syna_probe" in trace:
                    break
                while expected and expected[0] in trace:
                    trace = trace.split(expected.pop(0), 1)[1]
                while not expected and results:
                    stage, reference = results[0]
                    match = re.search(rb"I syna-probe: " + stage + rb" PASS ([0-9a-f]{16})", trace)
                    if not match:
                        break
                    actual = match.group(1)
                    if actual != reference:
                        raise SystemExit(
                            f"{stage.decode()} mismatch. Desktop {reference.decode()}, "
                            f"Metta {actual.decode()}. See {LOG}"
                        )
                    print(f"Metta {stage.decode()} matched desktop {reference.decode()}.")
                    trace = trace[match.end():]
                    results.pop(0)
                if not results:
                    print(f"Guest log at {LOG}")
                    return
                partial = trace[-128:]
                if guest.poll() is not None:
                    break
                time.sleep(0.1)
            missing = expected[0] if expected else results[0][0] + b" PASS"
            raise SystemExit(f"Missing guest log {missing!r}. See {LOG}")
        finally:
            guest.terminate()
            try:
                guest.wait(timeout=3)
            except subprocess.TimeoutExpired:
                guest.kill()
                guest.wait()


if __name__ == "__main__":
    os.environ.setdefault("RUSTUP_TOOLCHAIN", "nightly")
    references = subprocess.check_output(
        ["cargo", "run", "--quiet", "-p", "counter", "--features", "render",
         "--example", "counter-shaping"], cwd=METTA.parent,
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
    boot(references)
