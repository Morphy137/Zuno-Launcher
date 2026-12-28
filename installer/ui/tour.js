/* The tour of the installer: Zuno's dock, window and widgets drawn as they come by default, and one pointer that
   goes through them. DATA (glyphs, subscription logos, strings) and HOST are injected in front of this file. */
const { glyphs: G, presets: P, strings: STRINGS } = DATA;
const LANG = HOST?.lang ?? (navigator.language.startsWith("es") ? "es" : "en");
const T = (key) => STRINGS[LANG][key];
const SW_ = 1040,
  SH = 556,
  $ = (s) => document.querySelector(s),
  calmQuery = matchMedia("(prefers-reduced-motion: reduce)"),
  stage = $("#stage");
let calm = calmQuery.matches;
const bez = (x1, y1, x2, y2) => (t) => {
  let a = 0,
    b = 1,
    m = t;
  for (let i = 0; i < 18; i++) {
    m = (a + b) / 2;
    const x = 3 * (1 - m) ** 2 * m * x1 + 3 * (1 - m) * m * m * x2 + m ** 3;
    x < t ? (a = m) : (b = m);
  }
  return 3 * (1 - m) ** 2 * m * y1 + 3 * (1 - m) * m * m * y2 + m ** 3;
};
const enter = bez(0.22, 0.9, 0.32, 1),
  std = bez(0.33, 0, 0.67, 1),
  lerp = (a, b, t) => a + (b - a) * t,
  clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const spring = (t) => (t < 0.5 ? 1.02 * enter(t * 2) : lerp(1.02, 1, std((t - 0.5) * 2)));
/* A value that heads for its target from wherever it is. */
const live = new Set();
let raf = 0;
function tick(n) {
  raf = 0;
  for (const v of [...live]) {
    const t = v.ms ? clamp((n - v.t0) / v.ms, 0, 1) : 1;
    v.v = lerp(v.from, v.to, v.ease(t));
    if (t >= 1) {
      v.v = v.to;
      live.delete(v);
      v.done && v.done();
    }
  }
  draw();
  if (live.size) raf = requestAnimationFrame(tick);
}
const val = (v) => ({
  v,
  to: v,
  go(to, ms, ease = enter, done) {
    if (calm) ms = 0;
    Object.assign(this, { from: this.v, to, ms, ease, done, t0: performance.now() });
    live.add(this);
    if (!raf) raf = requestAnimationFrame(tick);
  },
});

/* Sample content: made-up apps, real presets for the subscriptions. */
const A = (n, bg, d) => ({
  n,
  svg: `<svg viewBox="0 0 24 24"><rect width="24" height="24" rx="6" fill="${bg}"/>${d}</svg>`,
});
const w = 'fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"';
const SETS = [
  {
    n: T("sets")[0],
    apps: [
      A(
        0,
        "#2D7FF0",
        `<circle cx="12" cy="12" r="6.6" ${w}/><path d="M12 5.4c3.4 3.6 3.4 9.6 0 13.2M12 5.4c-3.4 3.6-3.4 9.6 0 13.2M5.6 12h12.8" ${w}/>`,
      ),
      A(1, "#12A594", `<path d="M5.5 7.5h13v9h-13zM5.8 8l6.2 5 6.2-5" ${w}/>`),
      A(2, "#30364A", `<path d="M9 8l-4 4 4 4M15 8l4 4-4 4" ${w}/>`),
      A(3, "#F2B01E", `<path d="M7 8h10M7 12h10M7 16h6" ${w}/>`),
    ],
  },
  {
    n: T("sets")[1],
    apps: [
      A(0, "#7446E0", `<path d="M12 5l6.5 7-6.5 7-6.5-7zM12 5v14" ${w}/>`),
      A(1, "#E5484D", `<path d="M7 19V5.5h10l-2 3.5 2 3.5H7" ${w}/>`),
      A(2, "#4B6BFB", `<path d="M5.5 7h13v8.5H12L8.5 18.5v-3h-3z" ${w}/>`),
    ],
  },
  {
    n: T("sets")[2],
    apps: [
      A(0, "#E2559B", `<path d="M5 17l4.5-5 3 3 2.5-2.5L19 17M15.5 8.5h.01" ${w}/>`),
      A(1, "#F76B15", `<path d="M6 18l1-4 8.5-8.5 3 3L10 17z" ${w}/>`),
      A(2, "#0E9F6E", `<path d="M9.5 7.5v9l7-4.5z" ${w}/>`),
      A(3, "#3E63DD", `<path d="M6 10v4M10 7v10M14 9v6M18 11v2" ${w}/>`),
      A(4, "#30A46C", `<path d="M6.5 12.5l3.5 3.5 7.5-8" ${w}/>`),
    ],
  },
];
SETS.forEach((s, i) =>
  s.apps.forEach((a) => {
    a.st = "";
    a.n = T("apps")[i][a.n];
  }),
);
SETS[0].apps[0].st = SETS[1].apps[2].st = "run";
const song = { t: T("song")[0], a: T("song")[1], len: 214, at: 78, on: true, vol: 0.6 };
const MW = 206,
  SW = 206;

let set = 0,
  shown = false,
  busy = false,
  hot = null,
  row,
  hide = 0,
  labelT = 0;
const W = val(0),
  show = val(0),
  fade = val(0),
  dx = val(0),
  dw = val(60),
  dy = val(-34),
  notch = val(1);
const width = () => {
  const n = SETS[set].apps.length;
  return 10 + 50 + 5 + 2 + 5 + n * 38 + (n - 1) * 6 + 5 + 2 + 5 + MW + 5 + SW + 10;
};

function outline(x, w, h, s, c) {
  return `M${x} 0A${s} ${s} 0 0 1 ${x + s} ${s}V${h - c}A${c} ${c} 0 0 0 ${x + s + c} ${h}H${x + w - s - c}A${c} ${c} 0 0 0 ${x + w - s} ${h - c}V${s}A${s} ${s} 0 0 1 ${x + w} 0Z`;
}
function draw() {
  const full = W.v + 20,
    t = show.v,
    cw = 48 + 20,
    cx = 520;
  const wd = Math.max(56, lerp(cw, full, t)),
    h = lerp(43, 48, clamp(t, 0, 1)),
    c = lerp(20, 10, clamp(t * 3, 0, 1));
  const b = $("#body");
  b.setAttribute("d", shown || fade.v > 0 ? outline(cx - wd / 2, wd, h, 10, c) : outline(cx - 28, 56, 8, 4, 3));
  b.style.opacity = shown || fade.v > 0 ? fade.v : 1;
  const o = clamp((t - 0.4) / 0.6, 0, 1);
  row.style.opacity = o * fade.v;
  row.style.left = cx - W.v / 2 + "px";
  row.style.width = W.v + "px";
  row.style.clipPath = t < 1 ? `inset(0 ${Math.max(0, (W.v - wd + 24) / 2)}px)` : "none";
  const l = $("#lab"),
    lw = dw.v,
    x = dx.v - lw / 2,
    y = dy.v;
  $("#drip path").setAttribute(
    "d",
    `M${x} ${y + 1}A10 10 0 0 1 ${x + 10} ${y + 11}V${y + 17}A13 13 0 0 0 ${x + 23} ${y + 30}H${x + lw - 23}A13 13 0 0 0 ${x + lw - 10} ${y + 17}V${y + 11}A10 10 0 0 1 ${x + lw} ${y + 1}Z`,
  );
  l.style.left = x + "px";
  l.style.width = lw + "px";
  l.style.top = y + "px";
}
$("#drip path").setAttribute("fill", "#E1F3FC");

function build() {
  const s = SETS[set],
    n = s.apps.length;
  let h = `<div id="open" class="glow g" data-c="open">${G.apps}</div>`;
  SETS.forEach(
    (d, i) =>
      (h += `<div class="dot ${i == set ? "on" : ""}" data-c="dot${i}" style="top:${10.5 + i * 9}px"><i></i></div>`),
  );
  h += '<div class="dv" style="left:65px"></div>';
  let x = 72;
  s.apps.forEach((a, i) => {
    h += `<div class="app glow ${a.st}" data-c="app${i}" style="left:${x}px"><div class="tile"></div><div class="ic">${a.svg}</div><div class="mk"></div></div>`;
    x += 44;
  });
  x += -6 + 5;
  h += `<div class="dv" style="left:${x}px"></div>`;
  x += 7;
  h += `<div class="well" data-c="media" style="left:${x}px;width:${MW}px"><div style="position:absolute;left:-14px;top:-16px;width:84px;height:66px;background:#F0547F;opacity:.35;filter:blur(18px)"></div><div class="art" style="position:absolute;left:4px;top:4px;width:26px;height:26px;border-radius:5px"></div><div class="ln w6" style="left:37px;top:4px;width:98px">${song.t}</div><div class="ln s" style="left:37px;top:17px;width:98px">${song.a}</div>${["previous", "play", "next"].map((k, i) => `<button class="mb ${k == "play" ? "pl" : ""} g" data-c="${k}" data-in="media" style="left:${139 + i * 21}px">${k == "play" ? G[song.on ? "pause" : "playFilled"] : G[k]}</button>`).join("")}</div>`;
  x += MW + 5;
  h += `<div class="well" data-c="subs" style="left:${x}px;width:${SW}px"><div style="position:absolute;left:7px;top:5px;width:24px;height:24px;border-radius:50%;background:#000;display:grid;place-items:center">${P.netflix.replace("<svg ", '<svg width="15" ')}</div><div class="ln w6" style="left:38px;top:4px">Netflix</div><div class="ln s" style="left:38px;top:17px"><b style="color:#A84D06">${T("inDays")}</b> · $15.49</div><div style="position:absolute;left:132px;top:8px;width:1px;height:18px;background:#102A3918"></div><div class="ln w6" style="left:139px;top:4px">$41.47</div><div class="ln s" style="left:139px;top:17px;color:#668495">${T("leftIn").replace("{month}", due({ month: "short" }))}</div></div>`;
  row.innerHTML = h;
}
function lean() {
  row.querySelectorAll(".app").forEach((e, i) => {
    const d = hot && hot.startsWith("app") ? Math.abs(i - +hot.slice(3)) : 9,
      k = d == 0 ? 1 : d == 1 ? 0.3 : 0;
    e.querySelector(".ic").style.transform = `translateY(${-1.5 * k}px) scale(${1 + 0.12 * k})`;
  });
}

function reveal() {
  clearTimeout(hide);
  hide = 0;
  if (shown) return;
  shown = true;
  busy = true;
  W.v = W.to = width();
  show.v = 0;
  fade.v = 0;
  fade.go(1, 70);
  show.go(1, 252, spring, () => {
    busy = false;
  });
}
function conceal() {
  hide = 0;
  if (!shown) return;
  setHot(null);
  label(null);
  busy = true;
  show.go(0, 200, std);
  fade.go(
    0,
    200,
    (t) => clamp((t - 0.55) / 0.45, 0, 1),
    () => {
      shown = false;
      busy = false;
      draw();
    },
  );
}
function leave() {
  if (!hide && shown) hide = setTimeout(conceal, 300);
}

function name(c) {
  return c == "open"
    ? T("openZuno")
    : c.startsWith("dot")
      ? SETS[+c.slice(3)].n
      : c.startsWith("app")
        ? SETS[set].apps[+c.slice(3)].n
        : null;
}
/* A charge in two days, written as Zuno does. */
const due = (o) => new Date(Date.now() + 1728e5).toLocaleDateString(LANG, o).replace(".", "");
const ruler = document.createElement("canvas").getContext("2d");
ruler.font = '600 12px "Segoe UI Variable Text","Segoe UI",system-ui';
function label(c) {
  clearTimeout(labelT);
  const n = c && name(c);
  if (!n) {
    labelT = setTimeout(() => dy.go(-34, 120, bez(0.55, 0, 0.8, 0.4)), 140);
    return;
  }
  const e = row.querySelector(`[data-c=${c}]`),
    wd = Math.max(46, Math.ceil(ruler.measureText(n).width) + 44),
    L = 520 - W.to / 2;
  const x = clamp(L + e.offsetLeft + e.offsetWidth / 2, L + 10 + wd / 2, L + W.to - 10 - wd / 2),
    up = dy.to == 0 && dy.v > -30;
  if (up) {
    dx.go(x, 190);
    dw.go(wd, 190);
  } else {
    dx.v = dx.to = x;
    dw.v = dw.to = wd;
    live.delete(dx);
    live.delete(dw);
  }
  const l = $("#lab");
  if (l.textContent != n) {
    l.textContent = n;
    l.animate([{ opacity: 0 }, { opacity: 1 }], 160);
  }
  dy.go(0, 190);
}
function setHot(c) {
  if (hot == c) return;
  hot = c;
  row.querySelectorAll(".hot").forEach((e) => e.classList.remove("hot"));
  if (c) {
    const e = row.querySelector(`[data-c=${c}]`);
    e && (e.classList.add("hot"), e.dataset.in && row.querySelector(`[data-c=${e.dataset.in}]`).classList.add("hot"));
  }
  lean();
  label(c);
}

const fmt = (s) => `${(s / 60) | 0}:${String((s % 60) | 0).padStart(2, "0")}`;
const each = (q, f) => stage.querySelectorAll(q).forEach(f);
function paint() {
  each("[data-s=at] i", (e) => (e.style.width = (song.at / song.len) * 100 + "%"));
  each(".el", (e) => (e.textContent = fmt(song.at)));
  each("[data-s=vol] i", (e) => (e.style.width = song.vol * 100 + "%"));
  each("[data-s=vol] u", (e) => (e.style.left = song.vol * 100 + "%"));
  stage.classList.toggle("playing", song.on);
  const g = G[song.on ? "pause" : "playFilled"];
  each(".pp", (e) => {
    if (e.dataset.on != song.on) {
      e.dataset.on = song.on;
      e.innerHTML = g;
    }
  });
}
function go(i) {
  if (i == set || busy) return;
  const dir = i > set ? 1 : -1;
  busy = true;
  row.querySelectorAll(".app").forEach((e) =>
    e.animate([{ opacity: 1 }, { opacity: 0, transform: `translateY(${-12 * dir}px)` }], {
      duration: 84,
      easing: "ease-in",
      fill: "forwards",
    }),
  );
  row.querySelectorAll(".dot").forEach((e, j) => e.classList.toggle("on", j == i));
  setTimeout(
    () => {
      set = i;
      busy = false;
      const h = hot;
      build();
      hot = null;
      W.go(width(), 190);
      row.querySelectorAll(".app").forEach((e, j) =>
        e.animate(
          [
            { opacity: 0, transform: `translateY(${16 * dir}px)` },
            { opacity: 1, transform: "none" },
          ],
          { duration: 190, delay: Math.min(j, 5) * 14, easing: "cubic-bezier(.22,.9,.32,1)", fill: "backwards" },
        ),
      );
      setHot(h && row.querySelector(`[data-c=${h}]`) ? h : null);
      redraw("sets");
    },
    calm ? 0 : 84,
  );
}
function mini() {
  const a = ALL.find((a) => a.st.includes("act")),
    off = mini_.classList.contains("off");
  if (a) {
    mini_.firstElementChild.innerHTML =
      a.svg +
      a.n +
      '<button class="hv" data-a="shut"><svg viewBox="0 0 12 12"><path d="M1.5 1.5l9 9m0-9l-9 9" stroke="currentColor"/></svg></button>';
    if (off) {
      mini_.style.left = open_() ? "96px" : "340px";
      mini_.style.top = open_() ? "232px" : "140px";
    }
    front(mini_);
  }
  mini_.classList.toggle("off", !a);
}
function launch(i) {
  const a = SETS[set].apps[i];
  if (a.st.includes("act")) {
    a.st = "run";
    sync();
  } else start(a);
}
function sync() {
  SETS[set].apps.forEach((a, i) => {
    const e = row.querySelector(`[data-c=app${i}]`);
    e && (e.className = `app glow ${a.st}${hot == "app" + i ? " hot" : ""}`);
  });
  mini();
}
function press(c) {
  if (!c) return;
  const e = row.querySelector(`[data-c=${c}] .ic, #open[data-c=${c}] svg`);
  e && e.animate([{}, { scale: 0.92, offset: 0.35 }, {}], 280);
  if (c == "open") showHub(!(open_() && (mini_.classList.contains("off") || +hub.style.zIndex > +mini_.style.zIndex)));
  else if (c.startsWith("dot")) go(+c.slice(3));
  else if (c.startsWith("app")) launch(+c.slice(3));
}

/* ---- Zuno's window, its panel and the desktop ------------------------------------------------ */
const ALL = SETS.flatMap((s, i) => s.apps.map((a, j) => Object.assign(a, { id: i + "." + j, set: i }))),
  app = (id) => ALL.find((a) => a.id == id);
const hub = $("#hub"),
  mini_ = $("#mini"),
  NAMES = ["media", "sets", "subs"],
  PH = { media: 176, sets: 82, subs: 84 };
const DK = { media: [211, 264, 0.8115], sets: [211, 176, 0.88], subs: [211, 197, 0.88] },
  TINT = ["#2F6BEB", "#7C3AED", "#DB2777"];
let panel = ["media", "sets", "subs"],
  z = 3;
const desk = {};
const open_ = () => !hub.classList.contains("off"),
  an = (e, k, ms, easing = "cubic-bezier(.22,.9,.32,1)") =>
    e.animate(k, { duration: calm ? 0 : ms, easing, fill: "backwards" });
const bar = (k, h, c = "") =>
  `<div class="hit" data-s="${k}" style="flex:1"><div class="tr" style="height:${h}px"><i data-f="${k}" class="acc" style="${c}"></i></div></div>`;
const mb = (k, s, x = "") =>
  `<button class="cb g" data-m="${k}" style="width:${s}px;height:${s}px;${x}">${k == "play" ? '<span class="pp" style="width:14px"></span>' : G[k]}</button>`;
const sets = (big) => {
  const l = SETS.map((s, i) => [s, i]).filter(([s]) => s.apps.some((a) => a.st));
  return l
    .map(([s, i]) => {
      const c = TINT[i],
        on = i == set;
      return `<div class="st" style="border-color:${c}${on ? "C0" : "40"};background:${on ? `linear-gradient(135deg,${c}3a,${c}1c)` : c + "16"}"><button class="hd" data-a="set:${i}"><span class="em g" style="background:${on ? c : c + "38"};color:${on ? "#fff" : c}">${G.layers}</span>${s.n}</button><div class="ap">${s.apps
        .slice(0, big ? 5 : 4)
        .map(
          (a) =>
            `<button data-a="app:${a.id}" class="${a.st ? "o" : ""}" ${a.st ? "" : `style="background:${c}14"`}>${a.svg}</button>`,
        )
        .join("")}</div></div>`;
    })
    .join("");
};
const seg = (h, r) =>
  `<div class="seg">${[
    ["#E50914", 15.49],
    ["#1ED760", 11.99],
    ["#FF0000", 13.99],
  ]
    .map(([a, n]) => `<i style="flex:${n};background:${a};height:${h}px;border-radius:${r}px"></i>`)
    .join("")}</div>`;
const nf = (d, x, y) =>
  `<div class="ab" style="left:${x}px;top:${y}px;width:${d}px;height:${d}px;border-radius:50%;background:#000;display:grid;place-items:center">${P.netflix.replace("<svg ", `<svg width="${d * 0.55}" `)}</div>`;
const BODY = {
  media: () =>
    `<div class="ab" style="inset:0;background:linear-gradient(#C7356F20,#C7356F08)"></div><div class="ab vin" style="left:46px;top:22px;width:76px;height:76px;box-shadow:0 3px 6px #1B263B40"><i class="art"></i></div><div class="ab art" style="left:11px;top:22px;width:76px;height:76px;border-radius:5px;box-shadow:0 2px 6px #1B263B30"></div><div class="ab g" style="left:135px;top:33px;width:14px;color:#C7356F">${G.music}</div><div class="ab w6" style="left:135px;top:55px;font-size:13px;line-height:18px">${song.t}</div><div class="ab" style="left:135px;top:73px;font-size:12px;line-height:15px;color:#3C6172">${song.a}</div><div class="ab" style="left:11px;right:11px;top:108px;display:flex;align-items:center;gap:8px;font-size:10px;color:#3C6172"><span class="el"></span>${bar("at", 3)}<span>${fmt(song.len)}</span></div><div class="ab g" style="left:6px;right:11px;top:130px;display:flex;align-items:center;gap:5px">${mb("previous", 30)}${mb("play", 34, "background:#C7356F;color:#fff;box-shadow:0 3px 8px #C7356F50")}${mb("next", 30)}<span style="width:14px;margin:0 2px 0 8px;color:#3C6172">${G.volume}</span>${bar("vol", 3, "background:#3C6172")}</div>`,
  sets: () => `<div class="ab" style="inset:9px;display:flex;gap:6px">${sets()}</div>`,
  subs: () =>
    `${nf(42, 9, 9)}<div class="ab w6" style="left:61px;top:13px;font-size:12px;line-height:16px">Netflix</div><div class="ab" style="left:61px;top:32px;color:#668495">${due({ weekday: "short", day: "numeric", month: "short" })}</div><div class="ab w6" style="right:10px;top:12px;color:#A84D06;font-size:11px"><b style="font-size:19px">2</b> ${T("days")}</div><div class="ab w6" style="right:10px;top:36px;color:#3C6172">$15.49</div><div class="ab" style="left:10px;right:10px;top:67px">${seg(6, 3)}</div>`,
};
const DESK = {
  media: () =>
    `<div style="width:260px;height:325px"><div class="ab" style="left:-40px;top:130px;width:240px;height:180px;background:#EC4F86;opacity:.16;filter:blur(40px)"></div><div class="deck"><div class="ab" style="left:12px;top:6px;width:156px;height:156px;border-radius:50%;background:linear-gradient(#C9CED6,#9AA1AD);box-shadow:0 3px 6px #1B263B40"></div><div class="ab vin spin" style="left:18px;top:12px;width:144px;height:144px"><i class="art"></i></div><div class="ab" style="left:183px;top:11px;width:30px;height:30px;border-radius:50%;background:#E4E7EC;border:1px solid #9AA1AD;box-shadow:0 2px 4px #1B263B33"></div><div class="ab" style="left:199px;top:129px;width:10px;height:10px;border-radius:50%;background:#B9C0CC;border:1px solid #fff"></div><svg viewBox="0 0 236 172" stroke-linecap="round" fill="none"><g class="arm"><path d="M215 12.6L142 120" stroke="#1B263B2e" stroke-width="4"/><path d="M213.2 8.6L140 116" stroke="#AEB5C1" stroke-width="4"/><path d="M140 116l-8.4 12.3" stroke="#535B69" stroke-width="8"/><circle cx="212.2" cy="7.6" r="6.5" fill="#535B69" stroke="#8A92A0"/></g><circle cx="199" cy="27" r="5" fill="#262D3A"/></svg><div class="ab" style="left:184px;top:148px;display:flex;gap:3px"><i class="acc" style="width:14px;height:8px;border-radius:2px"></i><i style="width:14px;height:8px;border-radius:2px;background:#B9C0CC"></i></div></div><div class="ab" style="left:16px;top:194px;font-size:15px;line-height:19px;font-weight:700">${song.t}</div><div class="ab" style="left:16px;top:213px;color:#3C6172">${song.a}</div><div class="ab" style="left:16px;right:16px;top:231px;display:flex">${bar("at", 3)}</div><div class="ab" style="left:16px;right:16px;top:246px;display:flex;justify-content:space-between;color:#668495"><span class="el"></span><span>${fmt(song.len)}</span></div><div class="ab g" style="left:12px;right:12px;top:268px;display:flex;align-items:center;justify-content:space-between"><span style="width:16px;margin:0 6px;color:#8AA2AF">${G.shuffle}</span>${mb("previous", 34)}${mb("play", 42, "background:#C7356F;color:#fff;box-shadow:0 4px 10px #C7356F50")}${mb("next", 34)}<span style="width:16px;margin:0 6px;color:#8AA2AF">${G.repeat}</span></div></div>`,
  sets: () =>
    `<div style="width:240px;height:200px;padding:12px;display:flex;flex-direction:column;gap:8px">${sets(1)}</div>`,
  subs: () =>
    `<div style="width:240px;height:224px">${nf(40, 12, 12)}<div class="ab w6" style="left:63px;top:15px;font-size:13px;line-height:17px">Netflix</div><div class="ab" style="left:63px;top:34px;color:#668495">${due({ weekday: "short", day: "numeric", month: "short" })}</div><div class="ab w6" style="right:12px;top:14px;color:#A84D06"><b style="font-size:20px">2</b> ${T("days")}</div><div class="ab" style="right:12px;top:35px;color:#3C6172">$15.49</div><div class="ab" style="left:12px;right:12px;top:64px;border-top:1px solid #102A3918;padding-top:9px">${[
      ["spotify", "Spotify", "3d", 11.99, "#A84D06"],
      ["youtube", "YouTube", "4d", 13.99, "#A84D06"],
      ["claude", "Claude", "9d", 100, "#3C6172"],
    ]
      .map(
        ([k, n, d, p, c]) =>
          `<div style="display:flex;align-items:center;height:26px">${P[k].replace("<svg ", '<svg width="16" height="16" ')}<span style="margin-left:9px;flex:1">${n}</span><span style="color:${c};width:40px">${d}</span><b style="font-weight:600;width:52px;text-align:right">$${p.toFixed(2)}</b></div>`,
      )
      .join(
        "",
      )}</div><div class="ab" style="left:12px;right:12px;top:162px;border-top:1px solid #102A3918;padding-top:9px">${seg(16, 5)}<div style="display:flex;justify-content:space-between;margin-top:7px"><span style="color:#3C6172">${T("paid")} <b style="color:#102A39">$0</b></span><span style="color:#3C6172">${T("left")} <b style="color:#2F6BEB">$41.47</b></span></div></div></div>`,
};
const tile = (a) => `<div class="tile hv"><span class="i">${a.svg}</span>${a.n}</div>`,
  folder = (s) =>
    `<div class="tile hv"><span class="i fo">${s.apps
      .slice(0, 4)
      .map((a) => a.svg)
      .join("")}</span>${s.n}</div>`;
function buildHub() {
  $("#tb").innerHTML =
    $("#logo").innerHTML +
    `<span style="flex:1">Zuno</span><button class="c hv" data-a="min"><svg viewBox="0 0 12 12"><path d="M1 6h10" stroke="currentColor"/></svg></button><button class="c hv" data-a="max"><svg viewBox="0 0 12 12"><rect x="1.5" y="1.5" width="9" height="9" fill="none" stroke="currentColor"/></svg></button><button class="c x hv" data-a="min"><svg viewBox="0 0 12 12"><path d="M1.5 1.5l9 9m0-9l-9 9" stroke="currentColor"/></svg></button>`;
  $("#q").innerHTML = G.search + T("search");
  $("#fb").insertAdjacentHTML(
    "beforeend",
    `<button class="sq hv g" data-a="all">${G.apps}</button><button class="sq hv g" data-a="gear">${G.settings}</button>`,
  );
  $("#ph").innerHTML =
    `<b>${T("widgets")}</b><button id="add" class="sq hv g">${G.plus}</button><button id="fold" class="sq hv g">${G.chevronLeft}</button>`;
  for (const k of NAMES) {
    $("#panel").insertAdjacentHTML(
      "beforeend",
      `<div class="pc" data-w="${k}" style="height:${PH[k]}px">${BODY[k]()}</div>`,
    );
  }
  $("#grid").innerHTML =
    SETS.map(folder).join("") + ["0.0", "0.1", "1.0", "2.1", "0.3", "2.4"].map((i) => tile(app(i))).join("");
  place();
  paint();
}
/* Where every card of the panel goes; the held one follows the pointer instead. */
function tops() {
  let y = 59;
  const o = {};
  panel.forEach((k) => {
    o[k] = y;
    y += PH[k] + 12;
  });
  return o;
}
function place() {
  const o = tops();
  for (const k of NAMES) {
    const e = $(`.pc[data-w=${k}]`),
      on = panel.includes(k);
    e.classList.toggle("gone", !on || !!(drag && drag.k == k));
    if (on) e.style.top = o[k] + "px";
  }
}
function redraw(k) {
  const p = $(`.pc[data-w=${k}]`),
    d = $(`.dk[data-w=${k}]`);
  if (p) p.innerHTML = BODY[k]();
  if (d) d.innerHTML = scaled(k);
  paint();
}
const scaled = (k) => DESK[k]().replace('style="', `style="zoom:${DK[k][2]};`);
function onDesk(k, x, y) {
  const e = document.createElement("div");
  e.className = "dk";
  e.dataset.w = k;
  Object.assign(e.style, { left: x + "px", top: y + "px", width: DK[k][0] + "px", height: DK[k][1] + "px" });
  e.innerHTML = scaled(k);
  cam.append(e);
  paint();
  return e;
}
function offDesk(k) {
  const e = $(`.dk[data-w=${k}]`);
  delete desk[k];
  if (e)
    an(e, [{}, { opacity: 0, transform: "scale(.94)" }], 240, "cubic-bezier(.55,0,.8,.4)").onfinish = () => e.remove();
}
function front(e) {
  e.style.zIndex = ++z > 5 ? ((z = 5), [hub, mini_].forEach((o) => (o.style.zIndex = 4)), 5) : z;
}
/* It grows out of the control that opens it, its content follows in order, and it goes back there. */
function showHub(on) {
  if (on == open_()) return;
  hub.style.transformOrigin = `${520 - W.to / 2 + 26 - 28}px -34px`;
  hub.classList.toggle("off", !on);
  if (!on) return;
  front(hub);
  hub.querySelectorAll(".tile").forEach((e, i) =>
    e.animate(
      [
        { opacity: 0, transform: "translateY(16px) scale(.92)" },
        { opacity: 1, transform: "none" },
      ],
      { duration: 420, delay: 110 + i * 28, easing: "cubic-bezier(.22,.9,.32,1)", fill: "backwards" },
    ),
  );
  hub.querySelectorAll(".pc").forEach((e, i) =>
    e.animate(
      [
        { opacity: 0, transform: "translateX(34px)" },
        { opacity: 1, transform: "none" },
      ],
      { duration: 480, delay: 170 + i * 70, easing: "cubic-bezier(.22,.9,.32,1)", fill: "backwards" },
    ),
  );
}
function start(a) {
  const others = ALL.filter((o) => o.st.includes("act")),
    up = () => {
      others.forEach((o) => (o.st = "run"));
      a.st = "run act";
      sync();
      redraw("sets");
    };
  if (a.st.includes("opening")) return;
  if (a.st) up();
  else {
    a.st = "opening";
    sync();
    setTimeout(up, calm ? 0 : 700);
  }
}
function act(s) {
  if (s == "shut") {
    ALL.filter((a) => a.st.includes("act")).forEach((a) => (a.st = ""));
    sync();
    redraw("sets");
  }
}

/* Dragging a card out of the panel: it is lifted, and past the window's edge it becomes the desktop card. */
let drag = null;
function grab(k, x, y) {
  const h = box(hub),
    e = $(`.pc[data-w=${k}]`),
    g = onDesk(k, 0, 0),
    old = document.createElement("div"),
    ph = PH[k];
  drag = { k, e, g, old, gx: x - (h.x + h.w - 262), gy: y - h.y - 34 - tops()[k] };
  g.style.width = "238px";
  g.style.height = ph + "px";
  g.firstElementChild.style.opacity = 0;
  old.style.cssText = `width:238px;height:${ph}px;background:linear-gradient(#FAFDFF,#E4F2F8);font-size:11px;line-height:13px`;
  old.innerHTML = BODY[k]();
  g.append(old);
  paint();
  void g.offsetWidth;
  g.classList.add("held", "rest");
  slotAt(k);
  hold(x, y);
  place();
}
function hold(x, y) {
  const d = drag,
    h = box(hub),
    [w, hh] = DK[d.k],
    ph = PH[d.k];
  if (!d.ghost && x - h.x - h.w > -24) {
    d.fx = d.gx / 238;
    d.fy = d.gy / ph;
    d.ghost = d.g;
    slotAt(null);
    /* The panel card turns into it: same place and size, one content over the other. */
    const g = d.g,
      o = { duration: 420, easing: "cubic-bezier(.22,.9,.32,1)", fill: "backwards" },
      old = d.old;
    g.style.width = w + "px";
    g.style.height = hh + "px";
    g.firstElementChild.style.opacity = "";
    old.style.opacity = 0;
    old.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 240, easing: "ease-out" }).onfinish = () => old.remove();
    g.firstElementChild.animate([{ opacity: 0 }, { opacity: 1 }], { ...o, delay: 60 });
    g.animate(
      [
        { width: "238px", height: ph + "px", translate: `${(w - 238) * d.fx}px ${(hh - ph) * d.fy}px` },
        { width: w + "px", height: hh + "px", translate: "0 0" },
      ],
      o,
    );
  }
  if (d.ghost) {
    d.g.style.left = Math.min(x - w * d.fx, SW_ - w - 4) + "px";
    d.g.style.top = Math.max(4, y - hh * d.fy) + "px";
  } else {
    d.g.style.left = x - d.gx + "px";
    d.g.style.top = y - d.gy + "px";
  }
}
function slotAt(k) {
  const s = $("#slot");
  s.classList.toggle("on", !!k);
  if (k) Object.assign(s.style, { top: tops()[k] + "px", height: PH[k] + "px" });
}
/* Let go: it lands in its place, and its record starts to turn. */
const SPOT = { media: [813, 62], sets: [813, 336] };
function drop() {
  const d = drag,
    e = d.g,
    [x, y] = SPOT[d.k];
  drag = null;
  e.classList.remove("held");
  void e.offsetWidth;
  e.style.left = x + "px";
  e.style.top = y + "px";
  desk[d.k] = { x, y };
  setTimeout(() => e.classList.remove("rest"), 260);
  panel.splice(panel.indexOf(d.k), 1);
  place();
}

setInterval(() => {
  if (song.on && !calm && tour.on && !document.hidden) {
    song.at = (song.at + 1) % song.len;
    paint();
  }
}, 1000);

/* ---- The tour: one pointer goes through Zuno, always the same way, and starts again ------------ */
const cam = $("#cam"),
  ghost = $("#ghost"),
  STEPS = T("steps");
const K = () => cam.getBoundingClientRect().width / SW_,
  box = (e) => ({
    x: parseFloat(getComputedStyle(e).left),
    y: parseFloat(getComputedStyle(e).top),
    w: e.offsetWidth,
    h: e.offsetHeight,
  });
/* Centre of an element in desktop px, whatever the camera does. */
const mid = (q) => {
  const b = cam.getBoundingClientRect(),
    r = $(q).getBoundingClientRect(),
    k = b.width / SW_;
  return [(r.left + r.width / 2 - b.left) / k, (r.top + r.height / 2 - b.top) / k];
};
/* The last element of a list under the pointer: by geometry, so it also works out of the viewport. */
function hit(q, x, y) {
  const b = cam.getBoundingClientRect(),
    k = b.width / SW_,
    X = b.left + x * k,
    Y = b.top + y * k;
  let f = null;
  cam.querySelectorAll(q).forEach((e) => {
    const r = e.getBoundingClientRect();
    if (X >= r.left && X <= r.right && Y >= r.top && Y <= r.bottom) f = e;
  });
  return f;
}
let lit = null;
function point(x, y) {
  if (drag) return hold(x, y);
  const top = y <= 52 && Math.abs(x - 520) < W.to / 2 + 14;
  if (!shown) {
    if (y <= 10) reveal();
  } else if (top) {
    clearTimeout(hide);
    hide = 0;
  } else leave();
  if (!busy) {
    const c = shown && top && hit("#row [data-c]", x, y);
    setHot(c ? c.dataset.c : null);
  }
  const v =
    top && shown
      ? null
      : open_()
        ? hit("#hub .hv,#hub .pc:not(.gone)", x, y) || hit(".dk", x, y)
        : hit("#mini:not(.off) .hv,.dk", x, y);
  if (v != lit) {
    lit && lit.classList.remove("hov");
    lit = v;
    v && v.classList.add("hov");
  }
}
const cam_ = (s, x = 520, y = 278) => {
  const w = SW_ / s,
    h = SH / s;
  cam.style.transform =
    s == 1 ? "none" : `scale(${s}) translate(${-clamp(x - w / 2, 0, SW_ - w)}px,${-clamp(y - h / 2, 0, SH - h)}px)`;
};
let prevStep = -1;
let pillAnim = null;
function step(i) {
  const e = $("#steps");
  if (i < 0) {
    e.classList.remove("on");
    delete e.dataset.ready;
    prevStep = -1;
    pillAnim?.cancel();
    pillAnim = null;
    return;
  }
  const opening = !e.classList.contains("on");
  e.querySelectorAll("b").forEach((b, j) => {
    const x = j < i ? j * 10 : j > i ? j * 10 + 15 : i * 10 + 7.5;
    b.style.setProperty("--x", `${x}px`);
    b.classList.toggle("on", j == i);
  });
  const pill = e.querySelector(".pill");
  const targetX = i * 10;
  pillAnim?.cancel();
  pillAnim = null;
  pill.style.transform = `translate3d(${targetX}px, 0, 0)`;
  if (!opening && !calm && prevStep >= 0 && prevStep !== i) {
    const fromX = prevStep * 10;
    const midX = (fromX + targetX) / 2 + 6.5;
    pillAnim = pill.animate(
      [
        { transform: `translate3d(${fromX}px, 0, 0) scaleX(1)` },
        { transform: `translate3d(${midX}px, 0, 0) scaleX(0.35)`, offset: 0.42 },
        { transform: `translate3d(${targetX}px, 0, 0) scaleX(1)` },
      ],
      { duration: 260, easing: "cubic-bezier(0.22, 1, 0.36, 1)" },
    );
  }
  prevStep = i;
  e.classList.add("on");
  const t = e.firstElementChild;
  t.textContent = STEPS[i];
  if (!opening) swap(t);
  else requestAnimationFrame(() => e.classList.contains("on") && (e.dataset.ready = "true"));
}
const tour = {
  id: 0,
  on: false,
  x: 0,
  y: 0,
  /* The pointer keeps its size while the camera comes closer. */
  see() {
    const s = stage.getBoundingClientRect(),
      b = cam.getBoundingClientRect(),
      z = s.width / SW_,
      k = b.width / SW_;
    ghost.style.transform = `translate(${(b.left - s.left + this.x * k) / z}px,${(b.top - s.top + this.y * k) / z}px)`;
  },
  async run() {
    if (this.on) return;
    if (calm) {
      this.on = true;
      return this.still();
    }
    this.on = true;
    const id = ++this.id,
      ease = bez(0.5, 0, 0.12, 1),
      live = () => id == this.id;
    const loop = () => {
      if (live()) {
        this.see();
        requestAnimationFrame(loop);
      }
    };
    const wait = (ms) =>
      new Promise((r) => {
        let t = 0,
          l = performance.now();
        const f = (n) => {
          if (!live()) return;
          t += Math.min(50, n - l);
          l = n;
          t < ms ? requestAnimationFrame(f) : r();
        };
        requestAnimationFrame(f);
      });
    /* A hand's path: a slight arc, and longer ways take longer, but not in proportion. */
    const move = (x, y, ms) =>
      new Promise((r) => {
        const x0 = this.x,
          y0 = this.y,
          dx = x - x0,
          dy = y - y0,
          d = Math.hypot(dx, dy) || 1,
          T = ms || 300 + d * 0.95 - d * d * 0.0004,
          bow = Math.min(44, d * 0.11) * (dx < 0 ? -1 : 1),
          cx = x0 + dx / 2 + (dy / d) * bow,
          cy = y0 + dy / 2 - (dx / d) * bow;
        let t = 0,
          l = performance.now();
        const f = (n) => {
          if (!live()) return;
          t += Math.min(50, n - l);
          l = n;
          const p = clamp(t / T, 0, 1),
            k = ease(p),
            q = 1 - k;
          this.x = q * q * x0 + 2 * q * k * cx + k * k * x;
          this.y = Math.max(3, q * q * y0 + 2 * q * k * cy + k * k * y);
          point(this.x, this.y);
          p < 1 ? requestAnimationFrame(f) : r();
        };
        requestAnimationFrame(f);
      });
    const to = (q, ox = 0, oy = 0, ms) => {
      const [x, y] = mid(q);
      return move(x + ox, y + oy, ms);
    };
    const ring = () =>
      ghost.firstElementChild.animate(
        [
          { opacity: 0.95, transform: "scale(.15)" },
          { opacity: 0, transform: "scale(1)" },
        ],
        { duration: 480, easing: "cubic-bezier(.16,.8,.3,1)" },
      );
    const click = async (f) => {
      ghost.classList.add("press");
      await wait(110);
      ring();
      f();
      ghost.classList.remove("press");
      await wait(90);
    };
    const carry = async (k, x, y, ms) => {
      await to(`.pc[data-w=${k}]`, -34, k == "media" ? -52 : -8);
      await wait(180);
      ghost.classList.add("press");
      ring();
      grab(k, this.x, this.y);
      await wait(170);
      await move(x, y, ms);
      await wait(140);
      ghost.classList.remove("press");
      drop();
      await wait(720);
    };
    loop();
    for (;;) {
      reset();
      this.x = 600;
      this.y = 395;
      this.see();
      ghost.style.opacity = 1;
      await wait(550);
      step(0);
      await wait(250);
      cam_(1.42, 520, 0);
      await move(528, 4, 1050);
      await wait(620);
      step(1);
      await to("[data-c=app0]", 14, 5);
      await wait(260);
      await to("[data-c=app1]", 14, 5, 430);
      await wait(420);
      await click(() => press("app1"));
      await wait(1650);
      step(2);
      await to("[data-c=dot1]", 2, 1);
      await wait(420);
      await click(() => press("dot1"));
      await wait(620);
      await to("[data-c=app1]", 14, 5, 620);
      await wait(620);
      step(3);
      await to("#open", 5, 4, 680);
      await wait(420);
      await click(() => press("open"));
      cam_(1);
      await wait(260);
      await move(430, 330, 900);
      await wait(420);
      step(4);
      await carry("media", 905, 96, 1150);
      await carry("sets", 905, 352, 950);
      await to("#tb .x", 3, 3);
      await wait(120);
      await click(() => showHub(false));
      await wait(260);
      await to("#mini [data-a]", 3, 3);
      await wait(120);
      await click(() => act("shut"));
      cam_(1.1, 930, 287);
      await move(690, 420, 900);
      await wait(1500);
      step(-1);
      ghost.style.opacity = 0;
      Object.keys(desk).forEach((k, i) => setTimeout(() => live() && offDesk(k), i * 110));
      cam_(1);
      await wait(1150);
    }
  },
  /* The whole of Zuno in one picture. */
  still() {
    reset();
    reveal();
    showHub(true);
    for (const k of ["media", "sets"]) {
      const [x, y] = SPOT[k];
      panel.splice(panel.indexOf(k), 1);
      desk[k] = { x, y };
      an(
        onDesk(k, x, y),
        [
          { opacity: 0, transform: "translateY(14px) scale(.94)" },
          { opacity: 1, transform: "none" },
        ],
        420,
      );
    }
    place();
  },
  rest() {
    const wait = calm || !shown ? 0 : 320;
    this.stop();
    const id = this.id;
    setTimeout(() => id == this.id && this.still(), wait);
  },
  /* Zuno goes away piece by piece. */
  leave() {
    const id = ++this.id,
      then = (ms, f) => setTimeout(() => id == this.id && f(), calm ? 0 : ms);
    then(150, () => showHub(false));
    then(600, () => offDesk("sets"));
    then(850, () => offDesk("media"));
    then(1200, conceal);
    then(1500, () => stage.classList.add("gone"));
  },
  gone() {
    this.leave();
  },
  stop() {
    this.on = false;
    this.id++;
    ghost.style.opacity = 0;
    ghost.classList.remove("press");
    step(-1);
    reset();
  },
};
function reset() {
  stage.classList.remove("gone");
  if (drag) {
    slotAt(null);
    drag = null;
  }
  conceal();
  showHub(false);
  cam_(1);
  cam.querySelectorAll(".dk").forEach((e) => e.remove());
  for (const k in desk) delete desk[k];
  panel = ["media", "sets", "subs"];
  ALL.forEach((a) => (a.st = a.id == "0.0" || a.id == "1.2" ? "run" : ""));
  set = 0;
  build();
  W.v = W.to = width();
  mini();
  redraw("sets");
  place();
  draw();
}
calmQuery.addEventListener("change", (ev) => {
  calm = ev.matches;
  if (!tour.on) return;
  tour.stop();
  tour.run();
});
