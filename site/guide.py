"""The deployment guide. Each part: id, heading, and blocks; a block is text, ("code", ...), ("steps", ...) or ("list", ...)."""
REPO = "https://github.com/xialeistudio/echoic"


def env(domain, keep):
    return f"""COMPOSE_FILE=docker-compose.yml:docker-compose.selfhost.yml
ECHOIC_DOMAIN=echoic.example.com   # {domain}
ECHOIC_USER=me
ECHOIC_PASSWORD_HASH='$2a$14$...'  # {keep}"""


CLONE = f"git clone {REPO}.git\ncd echoic"
HASH = "docker run --rm -it caddy:2 caddy hash-password"
UP = "docker compose up -d --build"
BACKUP = """mkdir backup
docker compose exec -T db pg_dump -U echoic echoic > backup/echoic.sql
docker compose cp app:/app/backend/storage backup/"""
RESTORE = """docker compose up -d --wait db
docker compose exec -T db psql -U echoic echoic < backup/echoic.sql
docker compose up -d --build
docker compose cp backup/storage/. app:/app/backend/storage"""

GUIDE = {
    "en": {
        "title": "Deploy the Echoic web version", "nav": "Deploy",
        "lead": "The web version runs with Docker, on your own computer or on a server. If you only want to learn English on one computer, the <a href=\"/#download\">desktop app</a> needs none of this.",
        "parts": [
            ("local", "On your own computer", [
                "You need <a href=\"https://docs.docker.com/get-docker/\">Docker</a>. No password or certificate is required.",
                ("code", CLONE + "\ndocker compose up"),
                "Open <code>http://localhost:8000</code>. The speech models are downloaded when they are first used."]),
            ("server", "On a server or NAS", [
                "Use this when a phone or another computer should reach Echoic. Echoic has no login of its own, and browsers allow the microphone only over HTTPS, so <a href=\"https://caddyserver.com\">Caddy</a> runs in front of it: it obtains the certificate and asks for a password.",
                ("list", ["Docker Compose 2.24 or later", "4 GB of memory and 20 GB of free disk space", "Ports 80 and 443 open", "A domain name that points to the server"]),
                ("steps", [("Get the code and turn your password into a hash.", CLONE + "\n" + HASH),
                           ("Create <code>.env</code> in the project folder, with your domain, a user name and the hash.", env("your domain", "keep the single quotes")),
                           ("Start it.", UP)]),
                "Open <code>https://</code> followed by your domain and sign in. Port 8000 is not published, so the password cannot be bypassed, and without a password in <code>.env</code> nothing starts.",
                "Everybody who signs in shares the same lessons, recordings and history."]),
            ("upgrade", "Upgrading", ["Your data is kept.", ("code", "git pull\n" + UP)]),
            ("backup", "Backing up and restoring", [
                "Lessons and scores are in the database; audio and recordings are files. Run this in the project folder while Echoic is running:",
                ("code", BACKUP),
                "To restore on a new machine, prepare the code and <code>.env</code> as above, copy the <code>backup</code> folder there, and run this before the first start. The database has to be empty.",
                ("code", RESTORE)]),
            ("questions", "Common problems", [
                ("qa", [("The page opens, but recording does not work", "The address has to start with <code>https://</code>, or be <code>localhost</code>. Browsers block the microphone on any other address, such as <code>http://192.168.1.10:8000</code>."),
                        ("There is no public domain", "Use a name ending in <code>.home.arpa</code> that your router resolves to the server. Caddy then signs the certificate itself, and the browser warns about it."),
                        ("The first import or score takes long", "The models, about 2.6 GB, are downloaded at that moment. Later ones are faster."),
                        ("The password is lost", "Create a new hash, replace it in <code>.env</code>, and run <code>docker compose up -d</code>."),
                        ("AI sentence analysis", f"It needs OpenAI or Ollama. The settings are listed in the <a href=\"{REPO}#environment-variables\">README</a> and go into the same <code>.env</code>.")]),
                f"For anything else, open an <a href=\"{REPO}/issues\">issue on GitHub</a>."]),
        ],
    },
    "zh": {
        "title": "部署 Echoic 网页版", "nav": "部署",
        "lead": "网页版使用 Docker 运行，可以放在自己的电脑或服务器上。如果只在一台电脑上学英语，使用<a href=\"/zh/#download\">桌面版</a>即可，无需部署。",
        "parts": [
            ("local", "在本机使用", [
                "需要安装 <a href=\"https://docs.docker.com/get-docker/\">Docker</a>，无需密码和证书。",
                ("code", CLONE + "\ndocker compose up"),
                "浏览器打开 <code>http://localhost:8000</code>。语音模型会在首次使用时下载。"]),
            ("server", "部署到服务器或 NAS", [
                "适用于用手机或其他电脑访问的情况。Echoic 本身没有登录功能，浏览器也只允许 HTTPS 网页使用麦克风，因此在前面加了一层 <a href=\"https://caddyserver.com\">Caddy</a>，负责申请证书和验证密码。",
                ("list", ["Docker Compose 2.24 或更高版本", "4 GB 内存，20 GB 可用磁盘空间", "开放 80 和 443 端口", "一个指向服务器的域名"]),
                ("steps", [("下载代码，并生成密码的哈希值。", CLONE + "\n" + HASH),
                           ("在项目目录创建 <code>.env</code>，填入域名、用户名和哈希值。", env("你的域名", "保留单引号")),
                           ("启动。", UP)]),
                "浏览器打开 <code>https://</code> 加你的域名并登录。8000 端口不对外开放，无法绕过密码；<code>.env</code> 中没有设置密码时不会启动。",
                "所有登录的人共用相同的素材、录音和练习记录。"]),
            ("upgrade", "升级", ["升级后数据会保留。", ("code", "git pull\n" + UP)]),
            ("backup", "备份与恢复", [
                "素材信息和评分保存在数据库中，音频和录音以文件保存。在 Echoic 运行时，于项目目录执行：",
                ("code", BACKUP),
                "恢复到新机器时，先按上文准备好代码和 <code>.env</code>，将 <code>backup</code> 文件夹复制过去，并在首次启动前执行以下命令。数据库必须为空。",
                ("code", RESTORE)]),
            ("questions", "常见问题", [
                ("qa", [("页面能打开，但无法录音", "网址必须以 <code>https://</code> 开头，或者是 <code>localhost</code>。使用其他地址时（例如 <code>http://192.168.1.10:8000</code>），浏览器会禁用麦克风。"),
                        ("没有公网域名", "使用以 <code>.home.arpa</code> 结尾的名称，并在路由器中解析到服务器。此时证书由 Caddy 自行签发，浏览器会显示警告。"),
                        ("首次导入或评分很慢", "此时正在下载语音模型，共约 2.6 GB，之后会变快。"),
                        ("忘记密码", "重新生成哈希值，替换 <code>.env</code> 中的旧值，然后执行 <code>docker compose up -d</code>。"),
                        ("AI 句子分析", f"需要 OpenAI 或 Ollama。配置项见 <a href=\"{REPO}/blob/main/README_CN.md#环境变量\">README</a>，写入同一个 <code>.env</code> 即可。")]),
                f"其他问题请在 <a href=\"{REPO}/issues\">GitHub Issues</a> 反馈。"]),
        ],
    },
}
