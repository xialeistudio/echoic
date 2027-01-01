#!/usr/bin/env python3
"""Build dist/ (English at /, Chinese at /zh/). Publish with: npx wrangler deploy"""
import html, json, re, shutil, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.dont_write_bytecode = True
from guide import GUIDE

HERE = Path(__file__).parent
DIST = HERE / "dist"
SITE = "https://echoic.ddhigh.com"
REPO = "https://github.com/xialeistudio/echoic"
VERSION = re.search(r'^version = "(.+)"', (HERE / "../desktop/Cargo.toml").read_text(), re.M)[1]
FILES = f"{REPO}/releases/download/desktop-v{VERSION}"
DEMO = json.loads((HERE / "demo.json").read_text())

TEXT = {
    "en": {
        "lang": "en", "path": "/", "other": ("/zh/", "中文", "zh"),
        "title": "Echoic: English pronunciation practice for macOS and Windows",
        "h1": "English pronunciation practice, scored sound by sound",
        "lead": "Echoic plays a sentence, records you repeating it, and marks the sounds that need work. It is a free desktop app for macOS and Windows, and everything is processed on your computer.",
        "get": "Download", "get_mac": "Download for Apple silicon", "get_intel": "Download for Intel Mac", "get_win": "Download for Windows", "source": "Source on GitHub",
        "demo_label": "Example of a scored sentence", "original": "Original", "you": "You", "play": "Play original", "stop": "Stop",
        "accuracy": "Accuracy", "fluency": "Fluency", "complete": "Complete",
        "fine": "No sound in this word was marked wrong.", "in": "{s} in {w}", "pick": "Select a word to see its sounds.",
        "tips": {"oʊ": "Close the lips from a large circle to a small one", "ɔːɹ": "Round the lips, then curl the tongue back"},
        "credit": "Sentence and audio from VOA Learning English. The scores are Echoic’s own, for a synthetic voice reading the sentence.",
        "how": "Practising a sentence",
        "steps": [("Listen", "Play the original at full or reduced speed, once or in a loop."),
                  ("Repeat", "Recording stops by itself when you finish speaking."),
                  ("Correct", "Each word and sound gets a score. Sounds marked red come with a hint, and the word can be practised on its own.")],
        "track": "Progress and weak sounds",
        "track_p": "The home page shows a daily goal, your streak and a year of practice. Sounds you often miss are collected into drills, using sentences from your own lessons.",
        "home_alt": "Home page with streak, statistics, practice calendar and sounds to work on", "sample": "Shown with sample data.",
        "lessons": "Lessons",
        "lessons_p": "Import episodes of VOA Learning English and BBC Learning English inside the app, or open your own audio files. Echoic recognises the speech and splits it into sentences.",
        "gallery_alt": "List of episodes from VOA and BBC Learning English",
        "private": "What stays on your computer",
        "private_p": "Recognition and scoring run locally, without an account or a server. Recordings are never uploaded. The app goes online to fetch lessons, to download two speech models (466 MB, once), and once a day to check for a new version, which can be turned off.",
        "download": "Download", "version": "Version",
        "rows": [("mac", "macOS 13 or later", "Apple silicon", "echoic-macos-arm64.dmg", "22 MB", "Not notarised by Apple. If it is blocked, open System Settings, Privacy & Security, and choose Open Anyway."),
                 ("intel", "macOS 13.4 or later", "Intel", "echoic-macos-x64.dmg", "27 MB", "If it is blocked, allow it in the same way."),
                 ("x64", "Windows", "Intel or AMD with AVX2", "echoic-windows-x64.zip", "30 MB", "Unzip the folder and run Echoic.exe. If SmartScreen appears, choose More info, then Run anyway."),
                 ("arm", "Windows 11 on Arm", "", "echoic-windows-arm64.zip", "29 MB", "Unzip the folder and run Echoic.exe. SmartScreen may appear here too.")],
        "limits": "The desktop app teaches English only. The interface is in English, Chinese (Simplified and Traditional), Japanese and Korean.",
        "web": "Web version",
        "web_p": "Echoic also exists as a web app that you run with Docker. It covers nine languages, and adds speaking tasks and AI sentence analysis.",
        "web_links": [("On your own computer", "local", "one command, no password needed"), ("On a server or NAS", "server", "with HTTPS and a password")],
        "foot": "MIT licence", "third": "Third-party licences",
    },
    "zh": {
        "lang": "zh-CN", "path": "/zh/", "other": ("/", "English", "en"),
        "title": "Echoic：macOS 和 Windows 英语跟读与发音评分",
        "h1": "<span>英语跟读练习，</span><span>逐个音评分</span>",
        "lead": "Echoic 播放一句原声，录下你的跟读，并标出需要改进的发音。这是一款免费的桌面应用，支持 macOS 和 Windows，所有处理都在本机完成。",
        "get": "下载", "get_mac": "下载 Apple 芯片版", "get_intel": "下载 Intel Mac 版", "get_win": "下载 Windows 版", "source": "GitHub 源码",
        "demo_label": "评分示例", "original": "原声", "you": "跟读", "play": "播放原声", "stop": "停止",
        "accuracy": "准确", "fluency": "流利", "complete": "完整",
        "fine": "这个单词没有需要改进的发音。", "in": "{w} 中的 {s}", "pick": "选择单词，查看每个音的得分。",
        "symbols": {"oʊ": "əʊ", "ɔːɹ": "ɔːr"},
        "tips": {"əʊ": "嘴唇由大圆收到小圆，别读成单个「欧」", "ɔːr": "先收圆嘴唇，结尾舌头往后卷"},
        "credit": "例句和音频来自 VOA Learning English。评分由 Echoic 给出，跟读部分为合成语音。",
        "how": "一句话的练习过程",
        "steps": [("听原声", "支持原速、慢速和循环播放。"),
                  ("跟读", "说完后自动停止录音。"),
                  ("改进发音", "每个单词和音都有得分。标红的音附有发音提示，也可以单独练习这个单词。")],
        "track": "学习记录与薄弱发音",
        "track_p": "首页显示每日目标、连续学习天数和全年练习记录。经常读错的音会整理成专项练习，例句取自你自己的素材。",
        "home_alt": "首页：连续学习天数、统计数据、练习日历和需要加强的发音", "sample": "图中为示例数据。",
        "lessons": "学习素材",
        "lessons_p": "可以在应用内导入 VOA Learning English 和 BBC Learning English 的节目，也可以导入自己的音频文件。Echoic 会自动识别语音并切分成句子。",
        "gallery_alt": "VOA 和 BBC Learning English 节目列表",
        "private": "数据保存在本机",
        "private_p": "语音识别和评分都在本机运行，无需账号或服务器，录音不会上传。应用仅在以下情况联网：获取素材、首次下载两个语音模型（共 466 MB），以及每天检查一次新版本（可关闭）。",
        "download": "下载", "version": "版本",
        "rows": [("mac", "macOS 13 及以上", "Apple 芯片", "echoic-macos-arm64.dmg", "22 MB", "应用未经 Apple 公证。如果被拦截，请前往“系统设置 > 隐私与安全性”，选择“仍要打开”。"),
                 ("intel", "macOS 13.4 及以上", "Intel 处理器", "echoic-macos-x64.dmg", "27 MB", "如果被拦截，处理方法同上。"),
                 ("x64", "Windows", "支持 AVX2 的 Intel 或 AMD 处理器", "echoic-windows-x64.zip", "30 MB", "解压整个文件夹后运行 Echoic.exe；如果出现 SmartScreen 提示，请选择“更多信息 > 仍要运行”。"),
                 ("arm", "Windows 11 ARM 版", "", "echoic-windows-arm64.zip", "29 MB", "解压整个文件夹后运行 Echoic.exe，同样可能出现 SmartScreen 提示。")],
        "limits": "桌面版目前仅支持学习英语。界面语言包括简体中文、繁体中文、英语、日语和韩语。",
        "web": "网页版",
        "web_p": "Echoic 另有使用 Docker 运行的网页版，支持九种语言，并提供口语练习和 AI 句子分析。",
        "web_links": [("在本机使用", "local", "一条命令启动，无需密码"), ("部署到服务器或 NAS", "server", "包含 HTTPS 和密码")],
        "foot": "MIT 许可证", "third": "第三方许可证",
    },
}
e = html.escape


def bars(values, top, height, cls):
    step = 1000 / len(values)
    out = []
    for i, v in enumerate(values):
        h = max(2.6, v / 100 * height)
        word = next((n for n, w in enumerate(DEMO["words"]) if w["a"] <= (i + 0.5) / len(values) <= w["b"] + 0.006), None)
        mark = f' data-w="{word}"' if word is not None else ""
        bad = " bad" if cls == "mine" and word is not None and DEMO["words"][word]["bad"] else ""
        out.append(f'<rect class="{cls}{bad}"{mark} x="{i * step + step * .22:.1f}" y="{top + (height - h) / 2:.1f}" width="{step * .56:.1f}" height="{h:.1f}" rx="{min(step * .28, h / 2):.1f}"/>')
    return "".join(out)


def radar():
    import math
    points = lambda values: " ".join(f"{70 + 58 * v / 100 * math.sin(a):.1f},{68 - 58 * v / 100 * math.cos(a):.1f}" for v, a in zip(values, (0, 4 * math.pi / 3, 2 * math.pi / 3)))
    v = (DEMO["accuracy"], DEMO["fluency"], DEMO["completeness"])
    return f'<svg viewBox="0 0 140 110" aria-hidden="true"><polygon class="net" points="{points((100,) * 3)}"/><polygon class="net" points="{points((50,) * 3)}"/><polygon class="area" points="{points(v)}"/></svg>'


# The sound before which the stress mark goes.
STRESS = {"opponents": 1, "easily": 0}


def spoken(t):
    """The sample's words with the phonetic symbols that the readers of a page know."""
    known = lambda s: t.get("symbols", {}).get(s, s)
    return [{**w, "bad": known(w["bad"]), "p": [[known(s), n] for s, n in w["p"]]} for w in DEMO["words"]]


def demo(t):
    words = []
    for i, w in enumerate(DEMO["words"]):
        inner = e(w["t"])
        if w["sp"]:
            a, b, c = w["sp"]
            inner = f"{a}<em>{b}</em>{c}"
        words.append(f'<button type="button" data-w="{i}">{inner}</button>')
    labels = "".join(
        f'<span class="{"bad" if w["bad"] else ""}" data-w="{i}" style="left:{(w["a"] + w["b"]) * 50:.1f}%"><b>{w["s"]}</b><i>{"".join(("ˈ" if STRESS.get(w["t"]) == n else "") + (f"<u>{p[0]}</u>" if p[0] == w["bad"] else p[0]) for n, p in enumerate(w["p"]))}</i></span>'
        for i, w in enumerate(spoken(t)))
    return f"""<section class="screen" id="demo" aria-label="{t['demo_label']}">
<p class="sentence" lang="en">{' '.join(words)}</p>
<div class="tracks">
<div class="track"><span class="who">{t['original']}</span><svg viewBox="0 0 1000 70" preserveAspectRatio="none" aria-hidden="true">{bars(DEMO['original'], 0, 70, 'orig')}</svg></div>
<div class="labels" aria-hidden="true"><div>{labels}</div></div>
<div class="track"><span class="who">{t['you']}</span><svg viewBox="0 0 1000 70" preserveAspectRatio="none" aria-hidden="true">{bars(DEMO['mine'], 0, 70, 'mine')}</svg></div>
</div>
<div class="result">
<button type="button" class="play" id="play" aria-pressed="false"><svg viewBox="0 0 24 24" aria-hidden="true"><path class="go" d="M8 5.5v13l11-6.5z"/><path class="halt" d="M7 6h3.6v12H7zM13.4 6H17v12h-3.6z"/></svg><span>{t['play']}</span></button>
<div class="detail" id="detail" aria-live="polite"><p>{t['pick']}</p></div>
<div class="scores">{radar()}<dl><div><dt>{t['accuracy']}</dt><dd>{DEMO['accuracy']}</dd></div><div><dt>{t['fluency']}</dt><dd>{DEMO['fluency']}</dd></div><div><dt>{t['complete']}</dt><dd>{DEMO['completeness']}</dd></div></dl></div>
</div>
</section>
<p class="credit">{t['credit']}</p>"""


def page(key):
    t = TEXT[key]
    steps = "".join(f"<li><h3>{a}</h3><p>{b}</p></li>" for a, b in t["steps"])
    rows = "".join(
        f'<li id="get-{i}"><div><h3>{name}</h3><p>{cpu}</p></div><p class="note">{note}</p><a class="button quiet" href="{FILES}/{f}">{t["get"]}<small>{f.rsplit(".", 1)[1]}, {size}</small></a></li>'
        for i, name, cpu, f, size, note in t["rows"])
    links = "".join(f'<li><a href="{t["path"]}deploy/#{a}">{n}</a><span>{d}</span></li>' for n, a, d in t["web_links"])
    data = json.dumps({"words": spoken(t), "tips": t["tips"], "fine": t["fine"], "in": t["in"], "play": t["play"], "stop": t["stop"], "mac": t["get_mac"], "intel": t["get_intel"], "win": t["get_win"], "files": FILES}, ensure_ascii=False).replace("<", "\\u003c")
    main = f"""<div class="intro"><h1>{t['h1']}</h1><div><p>{t['lead']}</p><p class="actions"><a class="button" id="get" href="#download">{t['get']}</a><a href="{REPO}">{t['source']}</a></p></div></div>
{demo(t)}
<section class="how"><h2>{t['how']}</h2><ol>{steps}</ol></section>
<section class="shown"><div><h2>{t['track']}</h2><p>{t['track_p']}</p><p class="small">{t['sample']}</p></div><img src="/assets/home-{key}.webp" width="1600" height="1024" alt="{t['home_alt']}" loading="lazy"></section>
<section class="shown flip"><div><h2>{t['lessons']}</h2><p>{t['lessons_p']}</p></div><img src="/assets/gallery-{key}.webp" width="1600" height="720" alt="{t['gallery_alt']}" loading="lazy"></section>
<section class="plain"><h2>{t['private']}</h2><p>{t['private_p']}</p></section>
<section id="download"><h2>{t['download']}</h2><p class="small">{t['version']} {VERSION}</p><ul class="files">{rows}</ul><p>{t['limits']}</p></section>
<section class="plain"><h2>{t['web']}</h2><div><p>{t['web_p']}</p><ul class="links">{links}</ul></div></section>"""
    end = f"""<audio id="sound" src="/assets/original.mp3" preload="none"></audio>
<script type="application/json" id="data">{data}</script>
<script src="/app.js" defer></script>"""
    return shell(key, "", t["title"], t["lead"], main, end)


def shell(key, path, title, about, main, end=""):
    t = TEXT[key]
    other, label, code = t["other"]
    about = e(re.sub("<[^>]+>", "", about))
    return f"""<!DOCTYPE html>
<html lang="{t['lang']}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{about}">
<link rel="canonical" href="{SITE}{t['path']}{path}">
<link rel="alternate" hreflang="en" href="{SITE}/{path}">
<link rel="alternate" hreflang="zh" href="{SITE}/zh/{path}">
<link rel="icon" href="/assets/icon.svg" type="image/svg+xml">
<meta property="og:type" content="website">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{about}">
<meta property="og:url" content="{SITE}{t['path']}{path}">
<meta property="og:image" content="{SITE}/assets/preview.png">
<meta name="color-scheme" content="light dark">
<link rel="stylesheet" href="/style.css">
</head>
<body>
<header><a class="brand" href="{t['path']}"><img src="/assets/icon.svg" alt="" width="34" height="34">Echoic</a>
<nav><a href="{t['path']}#download">{t['download']}</a><a href="{t['path']}deploy/">{GUIDE[key]['nav']}</a><a href="{REPO}">GitHub</a><a href="{other}{path}" lang="{code}" hreflang="{code}">{label}</a></nav></header>
<main>
{main}
</main>
<footer><span>{t['foot']}</span><a href="{REPO}/blob/main/desktop/THIRD_PARTY_LICENSES.md">{t['third']}</a><a href="{REPO}/issues">GitHub Issues</a></footer>
{end}
</body>
</html>
"""


def guide(key):
    g = GUIDE[key]
    code = lambda text: f'<pre tabindex="0"><code>{e(text)}</code></pre>'

    def block(b):
        if isinstance(b, str):
            return f"<p>{b}</p>"
        kind, body = b
        if kind == "code":
            return code(body)
        if kind == "steps":
            return '<ol class="steps">' + "".join(f"<li><p>{text}</p>{code(c)}</li>" for text, c in body) + "</ol>"
        if kind == "qa":
            return "".join(f"<h3>{q}</h3><p>{a}</p>" for q, a in body)
        return "<ul>" + "".join(f"<li>{x}</li>" for x in body) + "</ul>"

    toc = "".join(f'<li><a href="#{i}">{h}</a></li>' for i, h, _ in g["parts"])
    parts = "".join(f'<section id="{i}"><h2>{h}</h2>{"".join(map(block, blocks))}</section>' for i, h, blocks in g["parts"])
    main = f'<div class="guide"><nav class="toc" aria-label="{g["nav"]}"><ul>{toc}</ul></nav><article><h1>{g["title"]}</h1><p>{g["lead"]}</p>{parts}</article></div>'
    return shell(key, "deploy/", f'{g["title"]} | Echoic', g["lead"], main)


shutil.rmtree(DIST, ignore_errors=True)
shutil.copytree(HERE / "assets", DIST / "assets", ignore=shutil.ignore_patterns(".*"))
for name in ("style.css", "app.js", "_headers"):
    shutil.copy(HERE / name, DIST / name)
(DIST / "deploy").mkdir()
(DIST / "zh/deploy").mkdir(parents=True)
(DIST / "index.html").write_text(page("en"))
(DIST / "zh/index.html").write_text(page("zh"))
(DIST / "deploy/index.html").write_text(guide("en"))
(DIST / "zh/deploy/index.html").write_text(guide("zh"))
(DIST / "404.html").write_text('<!DOCTYPE html><meta charset="utf-8"><title>404</title><link rel="stylesheet" href="/style.css"><main><h1>404</h1><p><a href="/">Echoic</a></p></main>')
(DIST / "robots.txt").write_text(f"User-agent: *\nAllow: /\nSitemap: {SITE}/sitemap.xml\n")
urls = "".join(f"<url><loc>{SITE}{p}</loc></url>" for p in ("/", "/zh/", "/deploy/", "/zh/deploy/"))
(DIST / "sitemap.xml").write_text(f'<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{urls}</urlset>')
print("dist for version", VERSION)
