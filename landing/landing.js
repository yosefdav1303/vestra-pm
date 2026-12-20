const hero = document.querySelector(".hero");
const island = document.querySelector(".island");
const modes = [...hero.querySelectorAll(".notch-rail [aria-controls]")];
const previews = [...hero.querySelectorAll(".notch-rail [role=group] button")];
const idleVariants = [...hero.querySelectorAll(".idle > span")];
const stage = hero.querySelector(".stage");
const motion = hero.querySelector(".motion");
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
const clocks = island.querySelectorAll(".clock");
const timer = document.querySelector("#time-left");
const progress = document.querySelector("#focus progress");
const notchToggle = island.querySelector(".notch-toggle");
const panel = island.querySelector("#notch-panel");
const player = island.querySelector("#media");
const playTrack = player.querySelector(".play-track");
const playhead = player.querySelector("progress");
const elapsed = player.querySelector("#elapsed");
const tracks = [
  {
    title: "Sunset Lover",
    artist: "Petit Biscuit",
    seconds: 237,
    art: "album",
  },
  { title: "Afterglow", artist: "Vestra", seconds: 184, art: "afterglow" },
  { title: "Twilight", artist: "Vestra", seconds: 216, art: "twilight" },
];
let trackIndex = 0;
let trackPlaying = false;
let remaining = 1500;
let focusing = false;
let clockInterval;

function setExpanded(open) {
  if (island.classList.contains("open") === open) return;
  const restoreFocus = island.contains(document.activeElement);
  island.classList.toggle("open", open);
  notchToggle.setAttribute("aria-expanded", String(open));
  notchToggle.inert = open;
  panel.inert = !open;
  if (restoreFocus) {
    (open ? modes[0] : notchToggle).focus({ preventScroll: true });
  }
}

notchToggle.addEventListener("click", () => {
  startNotch();
  setExpanded(true);
  showPreview("today");
});
function closeNotch() {
  setExpanded(false);
  showIdle(0);
  if (notchStep) {
    lastStep = 0;
    window.scrollTo({ top: -notchTop, behavior: "instant" });
  }
}
island.querySelector("#close-notch").addEventListener("click", closeNotch);
island.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && !panel.inert) closeNotch();
});

function formatTime(seconds) {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

function changeTrack(delta) {
  trackIndex = (trackIndex + delta + tracks.length) % tracks.length;
  const track = tracks[trackIndex];
  island.querySelector("#music strong").textContent = track.title;
  island.querySelector("#music span").textContent = track.artist;
  island.querySelector(".cover").src = `assets/${track.art}.webp`;
  player.querySelector("#duration").textContent = formatTime(track.seconds);
  playhead.max = track.seconds;
  playhead.value = 0;
  elapsed.textContent = formatTime(0);
}

player
  .querySelector(".previous")
  .addEventListener("click", () => changeTrack(-1));
player.querySelector(".next").addEventListener("click", () => changeTrack(1));
playTrack.addEventListener("click", () => {
  trackPlaying = !trackPlaying;
  updateTrackPlayback();
});

function updateTrackPlayback() {
  island.classList.toggle("track-playing", trackPlaying);
  playTrack.setAttribute(
    "aria-label",
    trackPlaying ? "Pause music preview" : "Play music preview",
  );
  syncClock();
}

function showPreview(id, fromScroll = false) {
  island.dataset.mode = id;
  for (const mode of modes) {
    const target = mode.getAttribute("aria-controls");
    mode.setAttribute("aria-pressed", String(target === id));
    document.getElementById(target).hidden = target !== id;
  }
  if (id === "calendar") renderDay();
  if (id === "search") updateResults();
  if (!fromScroll) {
    const index = previews.findIndex(
      (button) => button.getAttribute("aria-controls") === id,
    );
    if (index !== -1) seekNotch(index);
    document
      .querySelector(`#${id} input:not([type=checkbox])`)
      ?.focus({ preventScroll: true });
  }
}

function setPaused(paused) {
  hero.classList.toggle("paused", paused);
  hero.classList.toggle("playing", !paused);
  document.body.classList.toggle("motion-paused", paused);
  motion.textContent = paused ? "Play animations" : "Pause animations";
  syncClock();
}

let waitingForScroll = true;

function startNotch() {
  if (!waitingForScroll) return;
  waitingForScroll = false;
  setPaused(reducedMotion.matches);
}

reducedMotion.addEventListener("change", () => {
  setPaused(waitingForScroll || reducedMotion.matches);
});
motion.addEventListener("click", () => {
  waitingForScroll = false;
  setPaused(!hero.classList.contains("paused"));
  if (!reducedMotion.matches) {
    layoutNotch();
    seekNotch(Math.max(0, lastStep - idleVariants.length));
  }
});
for (const mode of modes) {
  mode.addEventListener("click", () => {
    startNotch();
    showPreview(mode.getAttribute("aria-controls"));
  });
}

const dateLabel = new Intl.DateTimeFormat("en-GB", {
  weekday: "long",
  day: "numeric",
  month: "long",
});
let dayOffset = 1;
setPaused(true);

function updateClock() {
  const now = new Date();
  const time = now.toTimeString().slice(0, 5);
  if (clocks[0].textContent === time) return;
  for (const clock of clocks) clock.textContent = time;
  document.querySelector("#date").textContent = dateLabel.format(now);
  if (island.dataset.mode === "calendar") renderDay();
}

const focusButton = island.querySelector("#start-focus");
function renderFocus() {
  timer.textContent = formatTime(remaining).padStart(5, "0");
  progress.value = progress.max - remaining;
  const inProgress = remaining > 0 && remaining < 1500;
  focusButton.textContent = focusing
    ? "Pause"
    : inProgress
      ? "Resume"
      : "Start";
}

focusButton.addEventListener("click", () => {
  if (!remaining) remaining = 1500;
  focusing = !focusing;
  renderFocus();
  syncClock();
});
island.querySelector("#reset-focus").addEventListener("click", () => {
  focusing = false;
  remaining = 1500;
  renderFocus();
  syncClock();
});

function syncClock() {
  clearInterval(clockInterval);
  if (document.hidden || hero.classList.contains("offscreen")) return;
  updateClock();
  clockInterval = setInterval(
    () => {
      updateClock();
      if (focusing) {
        remaining--;
        if (!remaining) focusing = false;
        renderFocus();
      }
      if (trackPlaying) {
        playhead.value++;
        if (playhead.value === playhead.max) changeTrack(1);
        elapsed.textContent = formatTime(playhead.value);
      }
    },
    focusing || trackPlaying ? 1000 : 10000,
  );
}

const visibility = new IntersectionObserver(([entry]) => {
  hero.classList.toggle("offscreen", !entry.isIntersecting);
  syncClock();
});
visibility.observe(island);
document.addEventListener("visibilitychange", syncClock);

const pet = island.querySelector("#pet");
pet.addEventListener("change", () => {
  island.style.setProperty(
    "--pet-row",
    `${(pet.selectedIndex * 100) / (pet.length - 1)}%`,
  );
  island.querySelector(".agenda .sprite").setAttribute("aria-label", pet.value);
});

const temperatures = [29, 25, 23, 22, 21, 25, 24, 23, -2, 24];
let sky = 1;
island.querySelector(".weather").addEventListener("click", () => {
  sky = (sky + 1) % temperatures.length;
  island.style.setProperty(
    "--sky-row",
    `${(sky * 100) / (temperatures.length - 1)}%`,
  );
  for (const label of island.querySelectorAll(".temperature")) {
    label.textContent = `${temperatures[sky]}°`;
  }
});

const done = document.querySelector("#done");
const homeDone = document.querySelector("#home-done");
const capture = document.querySelector("#capture");
const kind = capture.querySelector("select");
const entry = capture.querySelector("input");
const samples = {
  Task: "Review sprint goals",
  Note: "Offer guest checkout",
  Reminder: "Plan user tests",
};
const saved = new Set();
const addTask = document.querySelector("#add-task");

function loadCapture() {
  entry.setCustomValidity("");
  entry.value = samples[kind.value];
  capture.querySelector(".due").hidden = kind.value === "Note";
}
kind.addEventListener("change", loadCapture);
addTask.addEventListener("click", () => {
  kind.value = "Task";
  loadCapture();
  showPreview("capture");
});
entry.addEventListener("input", () => entry.setCustomValidity(""));
capture.addEventListener("submit", (event) => {
  event.preventDefault();
  const text = entry.value.trim();
  if (!text) {
    entry.setCustomValidity("Enter a title.");
    entry.reportValidity();
    return;
  }
  const editingTask = kind.value === "Task" && saved.has("Task");
  samples[kind.value] = text;
  saved.add(kind.value);
  if (kind.value !== "Note") dayOffset = 0;
  const agendaTitle = document.querySelector("#agenda-title");
  agendaTitle.hidden = kind.value === "Task";
  if (kind.value === "Task") {
    document.querySelector("#tasks").hidden = false;
    addTask.textContent = "Edit task";
    document.querySelector("#tasks span").textContent = text;
    document.querySelector(".arrival span").textContent = text;
    document.querySelector(".quick-add .task-name").textContent = text;
    if (!editingTask) {
      done.checked = false;
      homeDone.checked = false;
    }
  } else {
    agendaTitle.textContent = `${kind.value} saved · ${text}`;
  }
  showPreview("today");
  addTask.focus({ preventScroll: true });
});
for (const checkbox of [done, homeDone]) {
  checkbox.addEventListener("change", () => {
    if (!saved.has("Task")) {
      saved.add("Task");
      dayOffset = 0;
      document.querySelector("#agenda-title").hidden = true;
      document.querySelector("#tasks").hidden = false;
      addTask.textContent = "Edit task";
    }
    done.checked = checkbox.checked;
    homeDone.checked = checkbox.checked;
    if (island.dataset.mode === "calendar") renderDay();
  });
}

function renderDay() {
  const day = new Date();
  day.setDate(day.getDate() + dayOffset);
  document.querySelector("#calendar-date").textContent = dateLabel.format(day);
  const events = [];
  if (dayOffset === 1) events.push("10:00 AM · Plan user tests");
  if (dayOffset === 0) {
    if (saved.has("Task") && !done.checked) events.push(samples.Task);
    if (saved.has("Reminder")) events.push(samples.Reminder);
    if (events.length) events.unshift("2:00 PM");
  }
  document.querySelector("#events").textContent =
    events.join(" · ") || "No events";
}
document.querySelector("#tomorrow").addEventListener("click", () => {
  dayOffset = 1;
  showPreview("calendar");
  island.querySelector("#next-day").focus({ preventScroll: true });
});
island.querySelector("#previous-day").addEventListener("click", () => {
  dayOffset--;
  renderDay();
});
island.querySelector("#next-day").addEventListener("click", () => {
  dayOffset++;
  renderDay();
});

function setupExamples(id, examples) {
  const view = document.getElementById(id);
  const buttons = view.querySelectorAll("button");
  buttons.forEach((button, index) => {
    button.addEventListener("click", () => {
      for (const option of buttons)
        option.setAttribute("aria-pressed", String(option === button));
      view.querySelector("span").textContent = examples[index][0];
      view.querySelector("strong").textContent = examples[index][1];
    });
  });
}
setupExamples("ask", [
  ["18% of 250", "45"],
  ["Bonjour", "Hello"],
]);
setupExamples("tray", [
  ["2 files", "Brief.pdf · Checkout.png"],
  ["Clipboard history", "Map cart flow"],
]);

const search = island.querySelector("#search input");
function updateResults() {
  const items = [
    ...Object.values(samples),
    "Checkout revamp",
    "Sprint 12",
    "Brief.pdf",
  ];
  const query = search.value.trim().toLowerCase();
  const hits = items.filter((item) => item.toLowerCase().includes(query));
  document.querySelector("#results").textContent =
    hits.slice(0, 2).join(" · ") || "No results";
}
search.addEventListener("input", updateResults);

const notchTour = document.querySelector("#notch");
let notchStep = 0;
let notchTop = 0;
let lastStep = 0;

function layoutNotch() {
  const paused = !waitingForScroll && hero.classList.contains("paused");
  notchStep =
    reducedMotion.matches || paused ? 0 : Math.round(hero.offsetHeight * 0.42);
  const center = stage.offsetTop + stage.offsetHeight / 2;
  notchTop =
    hero.offsetHeight <= window.innerHeight
      ? 0
      : Math.min(0, Math.floor(window.innerHeight / 2 - center));
  hero.style.top = `${notchTop}px`;
  const distance = (idleVariants.length / 2 + previews.length) * notchStep;
  notchTour.style.setProperty("--distance", `${distance}px`);
}

// A compact preview takes half the scroll distance of an open panel.
function seekNotch(index) {
  if (reducedMotion.matches) return;
  lastStep = idleVariants.length + index;
  window.scrollTo({
    top: (idleVariants.length / 2 + index + 0.25) * notchStep - notchTop,
    behavior: "instant",
  });
}

function showIdle(step) {
  idleVariants.forEach((variant, i) => {
    variant.hidden = i !== step;
  });
}

function scrubNotch() {
  if (!notchStep) return;
  const offset = notchTop + window.scrollY;
  const position = Math.max(0, offset / notchStep);
  const index = Math.floor(position - idleVariants.length / 2);
  const step =
    index < 0
      ? Math.floor(position * 2)
      : idleVariants.length + Math.min(index, previews.length - 1);
  if (step === lastStep) return;
  lastStep = step;
  if (index < 0) {
    setExpanded(false);
    showIdle(step);
    return;
  }
  setExpanded(true);
  const preview = previews[step - idleVariants.length];
  const focused = panel.contains(document.activeElement);
  showPreview(preview.getAttribute("aria-controls"), true);
  if (focused) preview.focus({ preventScroll: true });
}

const tour = document.querySelector("#pm");
const workspace = tour.querySelector(".workspace");
const tabs = [...workspace.querySelectorAll('[role="tab"]')];
let activeTab = tabs[0];
let stepHeight = 0;
let stickyTop = 0;
let frame;

function showWorkspace(tab) {
  if (tab === activeTab) return;
  const focusOnTab = tabs.includes(document.activeElement);
  activeTab = tab;
  for (const item of tabs) {
    item.setAttribute("aria-selected", String(item === tab));
    item.tabIndex = item === tab ? 0 : -1;
    const panel = document.getElementById(item.getAttribute("aria-controls"));
    panel.hidden = item !== tab;
  }
  if (focusOnTab) tab.focus({ preventScroll: true });
}

// Each panel has a one-second paused CSS timeline. Scroll distance sets its playhead.
function scrubTours() {
  frame = undefined;
  scrubNotch();
  if (!stepHeight) return;
  const offset = stickyTop - tour.getBoundingClientRect().top;
  const position = Math.max(0, Math.min(tabs.length, offset / stepHeight));
  const index = Math.min(tabs.length - 1, Math.floor(position));
  showWorkspace(tabs[index]);
  const delay = `-${Math.round((position - index) * 1000)}ms`;
  if (workspace.style.getPropertyValue("--seek") !== delay) {
    workspace.style.setProperty("--seek", delay);
  }
}

function scheduleScrub() {
  if (stepHeight && frame === undefined) {
    frame = requestAnimationFrame(scrubTours);
  }
}

function layoutTour() {
  layoutNotch();
  stepHeight = reducedMotion.matches
    ? 0
    : Math.round(workspace.offsetHeight * 0.65);
  stickyTop = Math.min(0, window.innerHeight - workspace.offsetHeight);
  workspace.style.top = `${stickyTop}px`;
  tour.style.setProperty("--distance", `${stepHeight * tabs.length}px`);
  scheduleScrub();
}

function selectTab(tab) {
  if (stepHeight) {
    const start = window.scrollY + tour.getBoundingClientRect().top - stickyTop;
    window.scrollTo({
      top: start + (tabs.indexOf(tab) + 0.9) * stepHeight,
      behavior: "instant",
    });
    scheduleScrub();
  }
  showWorkspace(tab);
}

layoutTour();
const tourObserver = new ResizeObserver(layoutTour);
tourObserver.observe(hero);
tourObserver.observe(workspace);
window.addEventListener("resize", layoutTour);
window.addEventListener(
  "scroll",
  () => {
    if (window.scrollY > 0) startNotch();
    scheduleScrub();
  },
  { passive: true },
);
reducedMotion.addEventListener("change", layoutTour);

document.querySelector(".source").addEventListener("click", () => {
  const scrum = document.querySelector("#tab-scrum");
  selectTab(scrum);
  scrum.focus({ preventScroll: true });
});

tabs.forEach((tab, index) => {
  tab.addEventListener("click", () => selectTab(tab));
  tab.addEventListener("keydown", (event) => {
    const target = {
      ArrowRight: (index + 1) % tabs.length,
      ArrowLeft: (index + tabs.length - 1) % tabs.length,
      Home: 0,
      End: tabs.length - 1,
    }[event.key];
    if (target === undefined) return;
    event.preventDefault();
    selectTab(tabs[target]);
  });
});

const menu = document.querySelector(".menu");
const links = document.querySelector(".links");
function toggleMenu(open) {
  links.classList.toggle("open", open);
  menu.setAttribute("aria-expanded", String(open));
}
menu.addEventListener("click", () => {
  const open = !links.classList.contains("open");
  toggleMenu(open);
  if (open) links.querySelector("a").focus();
});
document.addEventListener("click", (event) => {
  if (!menu.contains(event.target)) toggleMenu(false);
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && links.classList.contains("open")) {
    toggleMenu(false);
    menu.focus();
  }
});
document.addEventListener("focusin", (event) => {
  if (!links.contains(event.target) && event.target !== menu) toggleMenu(false);
});

// Clock heroes: mirrors digit_offset() in native/src/pages/notch_style.rs.
{
  const names = ["kilat", "bara", "duri", "salju", "lontar", "ombak"];
  const centers = [39, 48.5, 55.5, 62.5, 72];
  const line = document.querySelector(".line");
  const idle = line.querySelector(".px");
  const digits = [...line.querySelectorAll("b")];
  const choices = [...document.querySelectorAll(".hero-list button")];
  let chosen = 1;
  let started = performance.now();
  let timer;

  function offset(name, frame, column) {
    const delay = { salju: 0.1, ombak: 0.13, bara: 0.07, lontar: 0 }[name] ?? 0.05;
    const t = (frame * 50 - 1500) / 1000 - delay * column;
    if (t < 0) return [0, 0];
    const bounce = Math.exp(-4.5 * t) * Math.sin(17 * t);
    if (name === "lontar") {
      if (column > 2) return [0, 0];
      const release = Math.min(1, Math.max(0, (t - 0.3) / 0.15));
      return [-5 * (Math.min(1, t / 0.3) - release), 0];
    }
    if (name === "ombak" || name === "bara") return [0, -6.5 * bounce];
    if (name === "salju") return [0, 5 * bounce];
    if (name === "duri") return [2 * bounce, -4.5 * bounce];
    return [bounce, (column % 2 ? 4 : -6) * bounce];
  }

  // The app strikes every 30 seconds; here a strike plays, then the hero rests for three.
  function draw() {
    const frame = Math.floor((performance.now() - started) / 50) % 120;
    const striking = frame < 60 && !reducedMotion.matches;
    line.classList.toggle("idle", !striking);
    line.style.setProperty("--frame", frame);
    line.style.setProperty("--hero", chosen);
    idle.style.setProperty("--row", 24 + chosen);
    digits.forEach((digit, i) => {
      const [dx, dy] = striking ? offset(names[chosen], frame, i) : [0, 0];
      digit.style.left = `${(centers[i] - 6 + dx) * 4}px`;
      digit.style.translate = `0 ${dy * 4}px`;
    });
  }

  for (const choice of choices) {
    choice.addEventListener("click", () => {
      chosen = Number(choice.dataset.hero);
      started = performance.now();
      for (const other of choices) {
        other.setAttribute("aria-pressed", String(other === choice));
      }
      draw();
    });
  }
  draw();
  new IntersectionObserver(([entry]) => {
    clearInterval(timer);
    if (entry.isIntersecting)
      timer = setInterval(() => {
        if (!hero.classList.contains("paused")) draw();
      }, 50);
  }).observe(line);
}
