"""Collect the licences of every library in the Windows build into one file.
Run: python tools/licences.py OUT.txt"""
import collections, json, pathlib, re, subprocess, sys

meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--offline", "--format-version", "1",
     "--filter-platform", "x86_64-pc-windows-msvc"],
    capture_output=True, check=True).stdout)
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
# Follow normal dependencies only: build and test tools are not shipped.
todo, seen = list(meta["workspace_members"]), set()
while todo:
    i = todo.pop()
    if i in seen:
        continue
    seen.add(i)
    todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
texts, bare = collections.defaultdict(list), []
for p in sorted(meta["packages"], key=lambda p: p["name"]):
    if p["id"] not in seen or p["source"] is None:
        continue
    name = f'{p["name"]} {p["version"]} ({p["license"]}) {p["repository"] or ""}'.strip()
    root = pathlib.Path(p["manifest_path"]).parent
    files = [f for f in root.rglob("*") if f.is_file()
             and re.search(r"licen[cs]e|copying|notice|^ofl|^ufl", f.name, re.I)
             and f.suffix.lower() in ("", ".txt", ".md") or f.name.endswith(("-MIT", "-APACHE"))]
    for f in files:
        texts[f.read_text("utf-8", "replace").strip()].append(name)
    if not files:
        bare.append(name)
with open(sys.argv[1], "w", encoding="utf-8", newline="\n") as out:
    out.write("Corvio is built with these libraries. Source code for each is at the address shown\n"
              "or on https://crates.io. Libraries under the MPL-2.0 are used unmodified.\n")
    if bare:
        out.write("\nNo licence file in the package; the licence it declares is shown:\n" + "\n".join(bare) + "\n")
    for t, names in sorted(texts.items(), key=lambda x: -len(x[1])):
        out.write("\n" + "=" * 78 + "\n" + "\n".join(sorted(set(names))) + "\n" + "-" * 78 + "\n" + t + "\n")
print(len(seen), "packages,", len(texts), "texts,", len(bare), "without a file")
