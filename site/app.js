const data = JSON.parse(document.getElementById("data").textContent);
const demo = document.getElementById("demo");
const detail = document.getElementById("detail");
const sound = document.getElementById("sound");
const play = document.getElementById("play");
const all = (q) => [...demo.querySelectorAll(q)];
const make = (tag, text, cls) => Object.assign(document.createElement(tag), { textContent: text, className: cls || "" });

function pick(index) {
  const word = data.words[index];
  demo.classList.add("picked");
  for (const x of all("[data-w]")) x.classList.toggle("on", x.dataset.w === String(index));
  for (const b of all(".sentence button")) b.setAttribute("aria-pressed", b.dataset.w === String(index));
  const list = document.createElement("ul");
  for (const [symbol, score] of word.p) {
    const item = make("li", symbol, symbol === word.bad ? "bad" : "");
    item.append(make("small", score));
    list.append(item);
  }
  const text = document.createElement("p");
  if (word.bad) {
    const name = word.t.replace(/[.,]/g, "");
    text.append(make("strong", data.in.replace("{s}", word.sp[1]).replace("{w}", name)), " ", data.tips[word.bad]);
  } else text.textContent = data.fine;
  detail.replaceChildren(list, text);
}
demo.addEventListener("click", (event) => {
  const word = event.target.closest(".sentence button, .labels span");
  if (word) pick(Number(word.dataset.w));
});
pick(3);

const bars = all(".orig");
function draw() {
  const at = sound.currentTime / (sound.duration || 4.57);
  bars.forEach((bar, i) => bar.classList.toggle("past", (i + 0.5) / bars.length <= at));
  if (!sound.paused) requestAnimationFrame(draw);
}
function state(on) {
  demo.classList.toggle("playing", on);
  play.setAttribute("aria-pressed", on);
  play.querySelector("span").textContent = on ? data.stop : data.play;
}
play.addEventListener("click", () => {
  if (sound.paused) {
    sound.currentTime = 0;
    sound.play().catch(() => state(false));
  } else sound.pause();
});
sound.addEventListener("play", () => { state(true); draw(); });
sound.addEventListener("pause", () => state(false));

// Offer the file for this computer; every file stays listed below.
const get = document.getElementById("get");
const here = (row, label) => {
  for (const item of document.querySelectorAll(".files .here")) item.classList.remove("here");
  const item = document.getElementById("get-" + row);
  item.classList.add("here");
  get.textContent = label;
  get.href = item.querySelector("a").href;
};
const agent = navigator.userAgent;
// Only some browsers tell the processor.
const chip = (value, row, label) =>
  navigator.userAgentData?.getHighEntropyValues(["architecture"]).then((v) => {
    if (v.architecture === value) here(row, label);
  }).catch(() => {});
if (/Windows/.test(agent)) {
  here("x64", data.win);
  chip("arm", "arm", data.win);
} else if (/Macintosh/.test(agent) && navigator.maxTouchPoints === 0) {
  here("mac", data.mac);
  chip("x86", "intel", data.intel);
}
