#!/usr/bin/env python3
"""Writes the licenses of everything built into UniChat: the crates it links,
and the fonts some of them carry. With --go, in the backend's folder with its
modules vendored, those of everything built into the backend. Fails when one
ships no license text."""

import json
import pathlib
import subprocess
import sys

TEXTS = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "OFL", "UFL")


def metadata():
    command = ["cargo", "metadata", "--format-version", "1", "--locked",
               "--filter-platform", "x86_64-unknown-linux-gnu"]
    return json.loads(subprocess.check_output(command))


def linked(data):
    """The packages `unichat-app` links: not build or test dependencies."""
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    ids = {package["name"]: package["id"] for package in data["packages"]}
    seen, waiting = set(), [ids["unichat-app"]]
    while waiting:
        current = waiting.pop()
        if current in seen:
            continue
        seen.add(current)
        for dependency in nodes[current]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                waiting.append(dependency["pkg"])
    return seen


def is_license(path, directory):
    """By its name, or as the text that goes with a font."""
    name = path.name.upper()
    if path.suffix in (".rs", ".go") or not path.is_file():
        return False
    if name.startswith(TEXTS) or "LICENSE" in name:
        return True
    folders = path.relative_to(directory).parts[:-1]
    return path.suffix == ".txt" and any(f in ("fonts", "assets") for f in folders)


def texts(directory):
    """License files in a crate, its fonts, or the repository it came from."""
    found = [path for path in sorted(directory.rglob("*"))
             if is_license(path, directory)]
    for parent in directory.parents:
        if found or parent.name in ("checkouts", "src", "registry"):
            break
        found = [path for path in sorted(parent.glob("*"))
                 if path.is_file() and path.name.upper().startswith(TEXTS)]
    return found


def write(out, header, covers):
    sections = [f"{'=' * 72}\n" + "\n".join(titles) + f"\n{'-' * 72}\n{text}\n"
                for text, titles in covers.items()]
    pathlib.Path(out).write_text(header + "\n".join(sections))


def go(tags, out):
    """The modules `unichat-backend` links, and the Go standard library."""
    def run(*command):
        return subprocess.check_output(("go",) + command, text=True)

    listed = run("list", "-mod=vendor", "-tags", tags, "-deps", "-f",
                 "{{with .Module}}{{if not .Main}}{{.Path}} {{.Version}}{{end}}{{end}}",
                 "./cmd/unichat-backend")
    modules = sorted({tuple(line.split()) for line in listed.splitlines() if line})
    goroot = pathlib.Path(run("env", "GOROOT").strip())
    # Fedora's Go keeps its license apart from GOROOT.
    standard = next((path for path in (goroot / "LICENSE",
                                       pathlib.Path("/usr/share/licenses/golang/LICENSE"))
                     if path.is_file()), None)
    if standard is None:
        sys.exit("no license text for the Go standard library")
    covers = {standard.read_text().strip(): ["Go standard library: LICENSE"]}
    for module, version in modules:
        directory = pathlib.Path("vendor", module)
        files = [path for path in sorted(directory.rglob("*"))
                 if is_license(path, directory)]
        if not files:
            sys.exit(f"no license text: {module} {version}")
        for path in files:
            text = path.read_text(errors="replace").strip()
            covers.setdefault(text, []).append(
                f"{module} {version}: {path.relative_to(directory)}")
    header = ("Third-party software built into unichat-backend.\n\n"
              "SQLite, which is in the public domain, is also part of it.\n\n")
    write(out, header, covers)
    print(f"{len(modules)} modules, {len(covers)} license texts: {out}")


def main(out):
    data = metadata()
    wanted = linked(data)
    own = set(data["workspace_members"])
    # One copy of each text, with everything it covers.
    covers, packages, missing, apache = {}, 0, [], None
    for package in sorted(data["packages"], key=lambda p: (p["name"], p["version"])):
        if package["id"] not in wanted or package["id"] in own:
            continue
        packages += 1
        directory = pathlib.Path(package["manifest_path"]).parent
        title = f"{package['name']} {package['version']} ({package['license']})"
        files = texts(directory)
        if not files:
            if "Apache-2.0" not in (package["license"] or ""):
                sys.exit(f"no license text, and not under Apache-2.0: {title}")
            missing.append(title)
        for path in files:
            text = path.read_text(errors="replace").strip()
            if apache is None and "Version 2.0, January 2004" in text:
                apache = text
            covers.setdefault(text, []).append(f"{title}: {path.name}")
    if missing:
        if apache is None:
            sys.exit("no copy of the Apache License was found")
        covers[apache] += [f"{title}: ships no text, used under Apache-2.0" for title in missing]
    header = ("Third-party software and fonts built into UniChat.\n\n"
              "The Rust standard library is also part of it, under MIT OR Apache-2.0.\n\n")
    write(out, header, covers)
    print(f"{packages} packages, {len(covers)} license texts: {out}")


if __name__ == "__main__":
    if sys.argv[1] == "--go":
        go(*sys.argv[2:])
    else:
        main(sys.argv[1])
