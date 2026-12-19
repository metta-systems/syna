"""Compare complete replay artifacts while allowing provider-local node identities."""
import json
from pathlib import Path
import re
import sys


def tree(path):
    snapshot = json.loads(path.read_text())
    nodes = snapshot["nodes"]
    positions = {node["id"]: index for index, node in enumerate(nodes)}
    if len(positions) != len(nodes):
        raise ValueError(f"{path} contains duplicate node IDs")
    for field in ("root", "focus"):
        snapshot[field] = positions[snapshot[field]]
    for node in nodes:
        node["id"] = positions[node["id"]]
        node["children"] = [positions[child] for child in node["children"]]
        for point in node["selection"] or []:
            point["node"] = positions[point["node"]]
    return snapshot


def compare(reference, candidate, commands=True):
    trace = Path(__file__).with_name("comparison.kdl").read_text()
    files = re.findall(r'^(?:screenshot|dump-accessibility) "([^"]+)"', trace, re.M)
    if not files:
        raise ValueError("Empty comparison trace")
    for name in files + (["commands.txt"] if commands else []):
        read = tree if name.endswith(".json") else Path.read_bytes
        if read(reference / name) != read(candidate / name):
            raise SystemExit(f"{candidate / name} differs from {reference / name}")
    print(f"{candidate} matches {reference} at all {len(files)} captures" + (" and command trace" if commands else ""))


if __name__ == "__main__":
    for candidate in sys.argv[2:]:
        compare(Path(sys.argv[1]), Path(candidate))
