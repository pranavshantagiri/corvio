"""Download the JamendoLyrics test songs into bench/jamendo (never committed).

Used only to measure word timing. The code and timings are MIT; every song has
its own Creative Commons licence, listed in JamendoLyrics.csv.
Files already present are skipped, so it can be run again after a failure.
"""
import concurrent.futures as cf, json, pathlib, urllib.parse, urllib.request

REPO = "https://huggingface.co/datasets/jamendolyrics/jamendolyrics"
API = "https://huggingface.co/api/datasets/jamendolyrics/jamendolyrics?blobs=true"
OUT = pathlib.Path(__file__).resolve().parent.parent / "bench" / "jamendo"

files = json.load(urllib.request.urlopen(API))["siblings"]
want = {}
for f in files:
    name, size = f["rfilename"], f.get("size") or 0
    p = pathlib.PurePosixPath(name)
    if p.suffix == ".mp3":
        # Each song is listed several times; the short entries are only links.
        to = "mp3/" + p.name
        if size > want.get(to, ("", 0))[1]:
            want[to] = (name, size)
    elif name.startswith("annotations/") or p.name in ("LICENSE", "JamendoLyrics.csv", "README.md"):
        want.setdefault(name, (name, size))


def get(item):
    to, (name, size) = item
    if ".." in pathlib.PurePosixPath(to).parts or "\\" in to or ":" in to:
        return f"refused {to}"
    path = OUT / to
    if path.exists() and path.stat().st_size == size:
        return None
    path.parent.mkdir(parents=True, exist_ok=True)
    data = urllib.request.urlopen(f"{REPO}/resolve/main/{urllib.parse.quote(name)}", timeout=120).read()
    if len(data) != size:
        return f"wrong size {to}: {len(data)} instead of {size}"
    path.write_bytes(data)


print(len(want), "files,", round(sum(s for _, s in want.values()) / 1e6), "MB")
with cf.ThreadPoolExecutor(6) as pool:
    bad = [r for r in pool.map(get, want.items()) if r]
print("\n".join(bad).encode("ascii", "replace").decode() or "all files present")
