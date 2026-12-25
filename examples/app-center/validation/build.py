"""Compile the guest probe with the same dependencies as the Linux application."""
import json
from pathlib import Path
import subprocess
import sys

Path("target/phase47").mkdir(parents=True, exist_ok=True)
deps = {}
for line in sys.stdin:
    obj = json.loads(line)
    if obj["reason"] == "compiler-artifact":
        for path in obj["filenames"]:
            if path.endswith(".rlib"):
                deps[obj["target"]["name"]] = path

command = ["rustc", "--edition=2024", "-L", "dependency=target/debug/deps"]
for name in "hyper hyper_util http_body_util sha2 zune_core zune_jpeg syna syna_flutters syna_yaru syna_providers form_urlencoded chrono flate2 futures_util packagekit_zbus snapd_rs_artie zbus tokio ureq serde_json".split():
    command.extend(["--extern", f"{name}={deps[name]}"])
subprocess.run(command + ["examples/app-center/validation/guest.rs", "-o", "target/phase47/guest"], check=True)
