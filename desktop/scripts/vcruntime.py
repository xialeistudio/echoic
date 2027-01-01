"""Fetch the Visual C++ runtime that ships beside the Windows program, from Microsoft.

Usage: vcruntime.py <arm64|x64> <output folder>
"""
import hashlib, io, json, pathlib, re, sys, urllib.request, zipfile

WANTED = ["msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll"]


def get(url):
    with urllib.request.urlopen(url, timeout=60) as r:
        return r.read()


arch, out = sys.argv[1], pathlib.Path(sys.argv[2])
if arch == "x64":
    WANTED.append("vcruntime140_1.dll")
if all((out / name).exists() for name in WANTED):
    sys.exit()
channel = json.loads(get("https://aka.ms/vs/17/release/channel"))
manifest = next(i for i in channel["channelItems"] if i["id"] == "Microsoft.VisualStudio.Manifests.VisualStudio")
packages = json.loads(get(manifest["payloads"][0]["url"]))["packages"]
pattern = re.compile(rf"Microsoft\.VC\.([\d.]+)\.CRT\.Redist\.{arch}\.base", re.I)
found = [(m, p) for p in packages if (m := pattern.fullmatch(p["id"]))]
# The newest: the runtime must not be older than the libraries the program was linked with.
_, package = max(found, key=lambda f: [int(n) for n in f[0][1].split(".")])
out.mkdir(parents=True, exist_ok=True)
for payload in package["payloads"]:
    data = get(payload["url"])
    if hashlib.sha256(data).hexdigest() != payload["sha256"].lower():
        sys.exit(f"{payload['fileName']} is damaged")
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for name in z.namelist():
            path = pathlib.PurePosixPath(name)
            if path.name.lower() in WANTED and re.search(r"/Microsoft\.VC\d+\.CRT/", name) and "onecore" not in name.lower():
                (out / path.name.lower()).write_bytes(z.read(name))
missing = [n for n in WANTED if not (out / n).exists()]
if missing:
    sys.exit(f"not in {package['id']}: {missing}")
print(package["id"])
