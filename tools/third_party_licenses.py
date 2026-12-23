"""Print the licences of every library built into the programs, for one target platform.

Usage: python tools/third_party_licenses.py x86_64-pc-windows-msvc > THIRD-PARTY-LICENSES.txt
"""

import json
import pathlib
import subprocess
import sys

NAMES = ("license", "licence", "copying", "notice", "unlicense")


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", sys.argv[1]],
            check=True,
            stdout=subprocess.PIPE,
        ).stdout
    )
    # Follow normal dependencies only: build tools and test helpers aren't in the programs.
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo, used = [meta["resolve"]["root"]], set()
    while todo:
        i = todo.pop()
        if i not in used:
            used.add(i)
            todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]

    print("Gorgon Chat includes these libraries. Their licences follow.\n")
    texts: dict[str, list[str]] = {}
    for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
        if p["id"] not in used or p["id"] == meta["resolve"]["root"]:
            continue
        title = f"{p['name']} {p['version']} ({p['license'] or 'see its licence file'})"
        print(f"  {title}  {p['repository'] or ''}")
        for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir()):
            if f.is_file() and f.name.lower().startswith(NAMES):
                # Many libraries share the same text: print each one once.
                texts.setdefault(f.read_text(encoding="utf-8", errors="replace").strip(), []).append(title)
    for text, titles in texts.items():
        print("\n" + "=" * 100)
        print("\n".join(dict.fromkeys(titles)))
        print("=" * 100 + "\n")
        print(text)


main()
