"""Check Syna's dependency direction and optionally refresh the Mermaid edges."""

import json
from pathlib import Path
import subprocess
import sys


def workspace_crates():
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]
    )
    return {
        package["name"]: package["dependencies"]
        for package in json.loads(metadata)["packages"]
        if package["name"] == "syna" or package["name"].startswith("syna-")
    }


def check_dependencies(crates):
    # Cargo reports the package name even when a dependency is renamed.
    violations = sorted(
        name for name, dependencies in crates.items()
        if name != "syna" and any(dep["name"] == "syna" for dep in dependencies)
    )
    if violations:
        sys.exit(f"{', '.join(violations)} must depend directly on subcrates. See ADR 0094.")


# Each entry lists the crates owned by the section and any useful reference
# nodes from other sections. Names omit the common syna- prefix.
SECTIONS = [
    ("Core and state", "core world reactive commands providers providers-macros", "layout paint text"),
    ("Layout", "layout layout-common layout-absolute layout-fit layout-flex layout-grid "
     "layout-intrinsic layout-overflow layout-sizing layout-stack layout-viewport layout-wrap", ""),
    ("Rendering", "extract scene render wgpu paint animation assets", "core text"),
    ("Style and themes", "style style-css theme yaru", "world animation"),
    ("Text and input", "text text-field edit input", "commands widgets core"),
    ("Accessibility", "a11y a11y-accesskit a11y-web", "edit core"),
    ("Hosts", "host host-winit host-web host-headless host-android host-ios", "a11y-accesskit a11y-web wgpu"),
    ("Widgets and composition", "widgets widget-datetime components declarative contracts a2ui", ""),
    ("Documents", "markdown markdown-view mermaid pdf pdf-view", "components"),
    ("UI adapters", "ui-dioxus ui-gtkbuilder ui-leptos ui-qml ui-qtdesigner ui-slint flutters", "syntax providers"),
    ("Localization and syntax", "l10n l10n-macros syntax", ""),
    ("Inspection and reload", "inspect live-inspector mcp reload patch patch-macros messaging", ""),
]


def dependencies(name, crates):
    for dependency in crates[name]:
        target = dependency["name"]
        if target in crates:
            kind = dependency["kind"] or ("optional" if dependency["optional"] else "required")
            yield target, kind


def diagram(members, references, crates):
    direction = "TD" if "syna-widgets" in members else "LR"
    lines = ["```mermaid", f"flowchart {direction}"]
    families = ("a11y", "host", "layout", "style", "text", "ui", "widgets", "l10n")
    remaining = set(members)
    for family in families:
        base = "syna-" + family
        prefix = "syna-widget" if family == "widgets" else base
        group = [name for name in members if name == base or name.startswith(prefix + "-")]
        if not group:
            continue
        lines.append(f'    subgraph family_{family}["{base}"]')
        if family == "layout":
            lines.append("        direction LR")
        for name in group:
            label = "base" if name == base else ".." + name[len(prefix):]
            lines.append(f'        {name}["{label}"]:::local')
            remaining.remove(name)
        lines.append("    end")
        lines.append(f"    style family_{family} fill:#f0f9ff,stroke:#94a3b8,color:#0f172a")
    for name in sorted(remaining):
        lines.append(f'    {name}["{name}"]:::local')
    for name in references:
        lines.append(f'    {name}["{name}"]:::reference')
    lines.append("    classDef local fill:#e0f2fe,stroke:#0369a1,color:#0f172a")
    if references:
        lines.append("    classDef reference fill:#f8fafc,stroke:#94a3b8,color:#334155")
    arrows = {"required": "-->", "optional": "-.->", "dev": "-. dev .->", "build": "-- build -->"}
    for name in members:
        for target, kind in sorted(dependencies(name, crates)):
            if target in members or target in references:
                lines.append(f"    {name} {arrows[kind]} {target}")
    lines.append("```")
    return "\n".join(lines)


def dependency_table(members, references, crates):
    rows = []
    for name in members:
        groups = {}
        for target, kind in dependencies(name, crates):
            if target not in members and target not in references:
                groups.setdefault(kind, set()).add(target)
        for kind in ("required", "optional", "dev", "build"):
            if kind in groups:
                targets = ", ".join(f"`{target[5:]}`" for target in sorted(groups[kind]))
                rows.append(f"| `{name}` | {kind} | {targets} |")
    if rows:
        return "\n".join(["| Crate | Kind | Other dependencies |", "|---|---|---|", *rows])


def refresh_diagram(crates):
    path = Path(__file__).with_suffix(".md")
    header, marker, _ = path.read_text().partition("<!-- Generated by just crates -->")
    sections = []
    owners = {"syna"}
    for title, local, external in SECTIONS:
        members = ["syna-" + suffix for suffix in local.split()]
        references = ["syna-" + suffix for suffix in external.split()]
        for name in members:
            if name in owners or name not in crates:
                sys.exit(f"Duplicate or unknown crate in {title} — {name}")
            owners.add(name)
        sections.extend([f"## {title}", diagram(members, references, crates)])
        table = dependency_table(members, references, crates)
        if table:
            sections.append(table)
    if not marker or owners != crates.keys():
        sys.exit(f"Check the diagram marker and unassigned crates {sorted(crates.keys() - owners)}")
    sections.extend(["## Application facade", dependency_table(["syna"], [], crates)])
    links = [f"[{title}](#{title.lower().replace(' ', '-')})"
             for title, _, _ in SECTIONS]
    links.append("[Application facade](#application-facade)")
    path.write_text(header + marker + "\n\n" + " · ".join(links) + "\n\n" + "\n\n".join(sections) + "\n")


if __name__ == "__main__":
    packages = workspace_crates()
    check_dependencies(packages)
    if "--write" in sys.argv:
        refresh_diagram(packages)
