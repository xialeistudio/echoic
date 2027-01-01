#!/usr/bin/env python3
"""Write THIRD_PARTY_LICENSES.md and fail if anything needs a licence we cannot ship under MIT."""
import json, pathlib, re, subprocess, sys

root = pathlib.Path(__file__).resolve().parent.parent
ALLOWED = {
    "MIT", "MIT-0", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD", "Unlicense",
    "CC0-1.0", "Unicode-3.0", "Unicode-DFS-2016", "BSL-1.0", "MPL-2.0", "OFL-1.1", "NCSA", "bzip2-1.0.6",
    "Apache-2.0 WITH LLVM-exception", "CDLA-Permissive-2.0",
}

def ok(expression):
    """SPDX: every AND part needs one allowed OR choice."""
    text = expression.replace("/", " OR ")
    tokens = re.findall(r"\(|\)|\bAND\b|\bOR\b|[\w.\-+]+(?: WITH [\w.\-]+)?", text)
    python = " ".join(
        t.lower() if t in ("AND", "OR") else t if t in "()" else str(t in ALLOWED) for t in tokens
    )
    return bool(python) and eval(python, {"__builtins__": {}})

platforms = ["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"]
packages = {}
for platform in platforms:
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", platform],
        cwd=root, capture_output=True, text=True, check=True).stdout
    data = json.loads(out)
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    by_id = {p["id"]: p for p in data["packages"]}
    todo, seen = [data["resolve"]["root"]], set()
    while todo:
        node = todo.pop()
        if node in seen:
            continue
        seen.add(node)
        # Test-only dependencies are not shipped.
        todo += [d["pkg"] for d in nodes[node]["deps"] if any(k["kind"] != "dev" for k in d["dep_kinds"])]
    for i in seen - {data["resolve"]["root"]}:
        packages[(by_id[i]["name"], by_id[i]["version"])] = by_id[i]

bad = [f'{n} {v}: {p["license"]}' for (n, v), p in sorted(packages.items()) if not ok(p["license"] or "")]
if bad:
    sys.exit("Licences to look at:\n" + "\n".join(bad))

# What is not a crate. The kind is a text of the interface, `licences.<kind>`.
OTHERS = [
    ("models", "wav2vec2-lv-60-espeak-cv-ft", "Meta", "Apache-2.0", "https://huggingface.co/facebook/wav2vec2-lv-60-espeak-cv-ft", ["licenses/apache-2.0.txt"]),
    ("models", "wav2vec2-lv-60-espeak-cv-ft-ONNX", "ONNX Community", "Apache-2.0", "https://huggingface.co/onnx-community/wav2vec2-lv-60-espeak-cv-ft-ONNX", ["licenses/apache-2.0.txt"]),
    ("models", "Whisper base.en", "OpenAI", "MIT", "https://github.com/openai/whisper", ["licenses/whisper.txt"]),
    ("models", "Whisper base.en, ggml", "ggml-org", "MIT", "https://huggingface.co/ggerganov/whisper.cpp", ["licenses/whisper.cpp.txt"]),
    ("data", "CMU Pronouncing Dictionary", "Carnegie Mellon University", "BSD-2-Clause", "https://github.com/cmusphinx/cmudict", ["cmudict-LICENSE.txt"]),
    ("audio", "Words and Their Stories", "VOA Learning English", "Public domain", "https://learningenglish.voanews.com/p/6861.html", []),
    ("font", "Charis SIL", "SIL International", "OFL-1.1", "https://software.sil.org/charis", ["fonts/OFL.txt"]),
    ("icons", "Lucide", "Lucide Contributors", "ISC", "https://lucide.dev", ["LUCIDE"]),
    ("library", "ONNX Runtime", "Microsoft", "MIT", "https://github.com/microsoft/onnxruntime", ["licenses/onnxruntime.txt", "licenses/onnxruntime-notices.txt"]),
    ("library", "whisper.cpp", "ggml-org", "MIT", "https://github.com/ggml-org/whisper.cpp", ["licenses/whisper.cpp.txt"]),
    ("library", "DirectML (Windows)", "Microsoft", "Microsoft Software License", "https://www.nuget.org/packages/Microsoft.AI.DirectML", []),
    ("library", "Visual C++ Runtime (Windows)", "Microsoft", "Microsoft Software License", "https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist", []),
    ("library", "SQLite", "SQLite", "Public domain", "https://sqlite.org", []),
]

texts, places = [], {}

def keep(text):
    """Number of a licence text; the same text is stored once."""
    text = "\n".join(line.rstrip() for line in text.replace("\r", "").strip().splitlines())
    if text not in places:
        places[text] = len(texts)
        texts.append(text)
    return places[text]

NAMES = re.compile(r"^(licen[sc]e|copying|notice|unlicense|copyright)", re.I)

def shipped(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = [f for f in folder.iterdir() if f.is_file() and NAMES.match(f.name) and f.suffix not in (".rs", ".toml", ".json")]
    files += [f for d in folder.iterdir() if d.is_dir() and re.match(r"^licen[sc]es?$", d.name, re.I) for f in d.iterdir() if f.is_file()]
    return sorted({keep(f.read_text(errors="replace")) for f in files})

entries = []
for kind, name, author, licence, link, files in OTHERS:
    def read(name):
        if name == "LUCIDE":
            kit = next(p for (n, _), p in packages.items() if n == "gpui-kit-assets")
            return (pathlib.Path(kit["manifest_path"]).parent / "LICENSE-LUCIDE").read_text()
        return (root / "assets" / name).read_text(errors="replace")
    entries.append({"kind": kind, "name": name, "by": author, "licence": licence, "link": link,
                    "texts": [keep(read(f)) for f in files]})
missing = 0
for (name, version), p in sorted(packages.items()):
    found = shipped(p)
    missing += not found
    entries.append({"kind": "library", "name": name, "by": version, "licence": p["license"],
                    "link": p["repository"] or f"https://crates.io/crates/{name}", "texts": found})
(root / "assets/licenses.json").write_text(json.dumps({"entries": entries, "texts": texts}, ensure_ascii=False, separators=(",", ":")))

others = "\n".join(f"| {e['name']} | {e['by']} | {e['licence']} | {e['link']} |" for e in entries[: len(OTHERS)])
rows = "\n".join(f"| {e['name']} | {e['by']} | {e['licence']} | {e['link']} |" for e in entries[len(OTHERS):])
(root / "THIRD_PARTY_LICENSES.md").write_text(f"""# Third-party software in Echoic for the desktop

Echoic itself is MIT. It includes or downloads what is listed here. The full texts are in the app
under Settings, Licences. Written by `scripts/licenses.py`.

| What | By | Licence | Source |
|---|---|---|---|
{others}

## Rust crates

| Crate | Version | Licence | Source |
|---|---|---|---|
{rows}
""")
print(f"{len(packages)} crates, all fine; {len(texts)} different texts, {missing} crates ship none")
