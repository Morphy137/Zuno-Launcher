/* The installer's screens. The host (crates/zuno-setup) injects HOST and exchanges JSON messages; without
   it the page runs in any browser with made-up progress and a bar to visit every screen. */
const host = HOST && window.chrome?.webview;
const info = HOST || { mode: "install", version: "0.4.0", installed: "0.3.3", size: 15, dir: "%LOCALAPPDATA%\\Zuno" };
const options = { desktop: true, startup: true, wipe: false };
const send = (cmd, data) => (host ? host.postMessage(JSON.stringify({ cmd, ...data })) : fake(cmd));
const fill = (key) => T(key).replace(/\{(\w+)\}/g, (_, name) => info[name]);

const SCREENS = {
  install: () => ({
    title: "Zuno",
    hint: fill("about"),
    actions: [
      ["options", "options"],
      ["install", "start", 1],
    ],
  }),
  update: () => ({
    title: `Zuno ${info.version}`,
    hint: info.installed === info.version ? T("sameVersion") : fill("installed"),
    actions: [
      ["later", "close"],
      [info.installed === info.version ? "reinstall" : "update", "start", 1],
    ],
  }),
  working: () => ({
    title: T(info.mode === "update" ? "updating" : "installing"),
    hint: "0 %",
    busy: true,
    actions: [],
  }),
  done: () => ({ title: T("done"), hint: T("doneHint"), actions: [["open", "open", 1]] }),
  uninstall: () => ({
    title: T("removeTitle"),
    hint: T("removeHint"),
    scene: "rest",
    actions: [
      ["cancel", "close"],
      ["remove", "start", 1],
    ],
  }),
  removing: () => ({ title: T("removing"), hint: "0 %", busy: true, scene: "leave", actions: [] }),
  removed: () => ({
    title: T("removed"),
    hint: T(options.wipe ? "removedWiped" : "removedHint"),
    scene: "gone",
    actions: [["close", "close", 1]],
  }),
  error: () => ({
    title: T(failure),
    hint: T(`${failure}Hint`),
    scene: "rest",
    dim: true,
    actions: [
      ["cancel", "close"],
      ["retry", "start", 1],
    ],
  }),
};
let current = "";
let failure = "errorRunning";

const swap = (e) => {
  e.classList.remove("swap");
  void e.offsetWidth;
  e.classList.add("swap");
};
const toggle = (key) =>
  `<button class="t" role="switch" aria-checked="${options[key]}" data-t="${key}"><i></i>${T(key)}</button>`;
const setText = (e, text) => e.textContent !== text && (e.textContent = text);

/* Options take the middle of the footer, where the tour's captions are: the window never changes its size. */
function showOptions(on) {
  const box = $("#opt");
  box.classList.toggle("on", on);
  box.inert = !on;
  $("#foot").classList.toggle("options", on);
  $("[data-go=options]")?.setAttribute("aria-expanded", on);
}

function screen(key) {
  const s = SCREENS[key]();
  const initial = !current;
  current = key;
  $("#h").textContent = s.title;
  $("#p").textContent = s.hint;
  if (!initial) swap($("#txt"));
  $("#acts").innerHTML = s.actions
    .map(([text, go, main]) => `<button class="b ${main ? "m" : "q"}" data-go="${go}">${T(text)}</button>`)
    .join("");
  if (!initial) swap($("#acts"));
  $("#x").disabled = !!s.busy;
  const box = $("#opt");
  if (key === "install") {
    box.innerHTML = `<div class="path"><span></span><button data-go="browse">${T("change")}</button></div>${toggle("desktop")}${toggle("startup")}`;
    showDir();
  } else if (key === "uninstall") box.innerHTML = toggle("wipe");
  showOptions(key === "uninstall");

  stage.classList.toggle("dim", !!s.dim);
  if (s.scene) tour[s.scene]();
  else tour.run();
  $("#seam i").style.opacity = s.busy ? 1 : 0;
  if (s.busy) progress.start();
  else progress.stop();
  if (key === "done" && !calm) {
    $("#logo").classList.remove("beat");
    void $("#logo").offsetWidth;
    $("#logo").classList.add("beat");
  }
  document.querySelectorAll("#states button").forEach((b) => b.setAttribute("aria-pressed", b.dataset.screen === key));
}

function showDir() {
  const path = $("#opt .path span");
  if (path) {
    path.textContent = info.dir;
    path.title = info.dir;
  }
}

/* The installer reports a few milestones; the bar glides to each one and creeps a little further meanwhile. */
const progress = {
  id: 0,
  start() {
    const id = ++this.id;
    const began = performance.now();
    let last = began;
    let shown_ = 0;
    this.goal = 0;
    this.end = null;
    const frame = (now) => {
      if (id !== this.id) return;
      if (calm) {
        shown_ = this.goal;
      } else {
        const dt = Math.min(50, now - last);
        last = now;
        const glide = (this.goal - shown_) * (1 - Math.exp(-dt / 260));
        const creep = shown_ < Math.min(this.goal + 12, 96) ? dt * 0.004 : 0;
        shown_ = Math.min(100, shown_ + Math.max(glide, creep, 0));
      }
      $("#seam i").style.transform = `scaleX(${shown_ / 100})`;
      setText($("#p"), `${Math.round(shown_)} %`);
      /* Long enough to be read, even when the files are copied in an instant. */
      if (this.end && (calm || (shown_ > 99.4 && now - began > 2200))) this.end();
      else requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  },
  stop() {
    this.id++;
  },
};

/* What the host says. */
function receive(m) {
  if (m.event === "progress") progress.goal = Math.max(progress.goal, m.value);
  if (m.event === "done") {
    progress.goal = 100;
    const id = progress.id;
    progress.end = () => id === progress.id && screen(info.mode === "uninstall" ? "removed" : "done");
    /* A minimised window draws no frames, and the bar would never arrive. */
    setTimeout(progress.end, 4000);
  }
  if (m.event === "error") {
    failure = m.running ? "errorRunning" : info.mode === "uninstall" ? "errorRemove" : "errorInstall";
    screen("error");
  }
  if (m.event === "dir") {
    info.dir = m.dir;
    showDir();
  }
}
host?.addEventListener("message", (e) => receive(e.data));

const ACTIONS = {
  options: () => showOptions(!$("#opt").classList.contains("on")),
  start: () => {
    screen(info.mode === "uninstall" ? "removing" : "working");
    send("start", options);
  },
  browse: () => send("browse"),
  open: () => send("open"),
  close: () => send("close"),
};

document.addEventListener("click", (e) => {
  const go = e.target.closest("[data-go]");
  const t = e.target.closest("[data-t]");
  if (go) ACTIONS[go.dataset.go]();
  if (t) {
    options[t.dataset.t] = !options[t.dataset.t];
    t.setAttribute("aria-checked", options[t.dataset.t]);
  }
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !$("#x").disabled) send("close");
  if (e.key === "Enter" && !document.activeElement?.closest("button")) $("#acts .m")?.click();
});
/* The window has no title bar: any empty part moves it. */
document.addEventListener("mousedown", (e) => {
  if (e.button === 0 && !e.target.closest("button")) send("drag");
});

/* A browser instead of the host: made-up progress and every screen one click away. */
function fake(cmd) {
  if (cmd === "close" || cmd === "open") screen(info.mode);
  if (cmd !== "start") return;
  const id = progress.id;
  [
    [300, 12],
    [1100, 40],
    [1900, 75],
    [2600, 90],
  ].forEach(([ms, value]) => setTimeout(() => id === progress.id && receive({ event: "progress", value }), ms));
  setTimeout(() => id === progress.id && receive({ event: "done" }), 3200);
}
if (!HOST) {
  $("#states").innerHTML = Object.keys(SCREENS)
    .map((k) => `<button data-screen="${k}">${k}</button>`)
    .join("");
  $("#states").addEventListener("click", (e) => {
    const key = e.target.dataset.screen;
    if (!key) return;
    info.mode = key.startsWith("un") || key.startsWith("remov") ? "uninstall" : key === "update" ? "update" : "install";
    screen(key);
    if (key === "working" || key === "removing") fake("start");
  });
}

/* The page is drawn at 1040 px; a smaller window (small or very magnified displays) scales it whole. */
const fit = () => $("#win").style.setProperty("--z", HOST ? HOST.zoom : clamp((innerWidth - 28) / SW_, 0.3, 1));
document.title = T("title");
document.documentElement.lang = LANG;
document.body.classList.toggle("host", !!HOST);
$("#win").setAttribute("aria-label", T("title"));
$("#x").innerHTML = G.close;
$("#x").setAttribute("aria-label", T("close"));
fit();
addEventListener("resize", fit);
row = $("#row");
build();
buildHub();
W.v = W.to = width();
draw();
screen(info.mode);
/* Not from a frame callback: the window is still hidden, and hidden pages draw no frames. */
if (host) send("ready");
