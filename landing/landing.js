const hero = document.querySelector(".hero");
const island = document.querySelector(".island");
const modes = [...hero.querySelectorAll(".modes button")];
const motion = hero.querySelector(".motion");
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
const clock = document.querySelector(".clock");
const timer = document.querySelector("#time-left");
const progress = document.querySelector("#focus progress");
const notchToggle = island.querySelector(".notch-toggle");
const player = island.querySelector("#player");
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
let trackPaused = false;
let remaining = 1499;
let clockInterval;

function setExpanded(open) {
  if (!open && player.contains(document.activeElement)) {
    notchToggle.focus({ preventScroll: true });
  }
  island.classList.toggle("open", open);
  notchToggle.setAttribute("aria-expanded", String(open));
  notchToggle.setAttribute(
    "aria-label",
    open ? "Collapse Notch" : "Expand Notch",
  );
  player.inert = !open;
  syncClock();
}

notchToggle.addEventListener("click", () => {
  startNotch();
  setExpanded(player.inert);
});
island.addEventListener("keydown", (event) => {
  if (event.key === "Escape") setExpanded(false);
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
  player.querySelector(".track").textContent =
    `${track.title} · ${track.artist}`;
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
  trackPaused = island.classList.contains("track-playing");
  setPaused(false);
});

function showPreview(button, moveFocus = false) {
  const active = document.getElementById(button.getAttribute("aria-controls"));
  island.dataset.mode = button.getAttribute("aria-controls");
  for (const mode of modes) {
    mode.setAttribute("aria-pressed", String(mode === button));
    document.getElementById(mode.getAttribute("aria-controls")).hidden =
      mode !== button;
  }
  syncClock();
  if (moveFocus) active.querySelector("button,input")?.focus();
}

function setPaused(paused) {
  hero.classList.toggle("paused", paused);
  hero.classList.toggle("playing", !paused);
  const playing = !paused && !trackPaused;
  island.classList.toggle("track-playing", playing);
  playTrack.setAttribute(
    "aria-label",
    playing ? "Pause music preview" : "Play music preview",
  );
  motion.title = paused ? "Play animations" : "Pause animations";
  motion.setAttribute("aria-label", motion.title);
  syncClock();
}

let waitingForScroll = true;

function startNotch() {
  if (!waitingForScroll) return;
  waitingForScroll = false;
  setPaused(reducedMotion.matches);
}

setPaused(true);
reducedMotion.addEventListener("change", () => {
  setPaused(waitingForScroll || reducedMotion.matches);
});
motion.addEventListener("click", () => {
  waitingForScroll = false;
  setPaused(!hero.classList.contains("paused"));
});
for (const mode of modes) {
  mode.addEventListener("click", (event) => {
    startNotch();
    showPreview(mode, event.detail === 0);
  });
}

function updateClock() {
  clock.textContent = new Date().toTimeString().slice(0, 5);
}

function tickFocus() {
  remaining = remaining > 0 ? remaining - 1 : 1500;
  const minutes = String(Math.floor(remaining / 60)).padStart(2, "0");
  const seconds = String(remaining % 60).padStart(2, "0");
  timer.textContent = `${minutes}:${seconds}`;
  progress.value = progress.max - remaining;
}

function syncClock() {
  clearInterval(clockInterval);
  if (document.hidden || hero.classList.contains("offscreen")) return;
  const pets = island.dataset.mode === "pets";
  const focus =
    island.dataset.mode === "focus" && !hero.classList.contains("paused");
  const music = !player.inert && island.classList.contains("track-playing");
  if (pets) updateClock();
  if (!pets && !focus && !music) return;
  clockInterval = setInterval(() => {
    if (pets) updateClock();
    if (focus) tickFocus();
    if (music) {
      playhead.value++;
      if (playhead.value === playhead.max) changeTrack(1);
      elapsed.textContent = formatTime(playhead.value);
    }
  }, 1000);
}

const visibility = new IntersectionObserver(([entry]) => {
  hero.classList.toggle("offscreen", !entry.isIntersecting);
  syncClock();
});
visibility.observe(island);
document.addEventListener("visibilitychange", syncClock);

function setupSprites(id, names, onChange) {
  const panel = document.getElementById(id);
  const sprite = panel.querySelector(".sprite");
  const [previous, next] = panel.querySelectorAll("button");
  let row = 0;
  function move(delta) {
    row = (row + delta + names.length) % names.length;
    sprite.style.setProperty("--row", `${(100 * row) / (names.length - 1)}%`);
    sprite.setAttribute("aria-label", names[row]);
    onChange?.(row);
  }
  previous.addEventListener("click", () => move(-1));
  next.addEventListener("click", () => move(1));
}

setupSprites("pets", [
  "Orange cat",
  "Corgi",
  "Rabbit",
  "Panda",
  "Owl",
  "Penguin",
  "Capybara",
  "Whale",
]);
const forecasts = ["Sunny", "Cloudy", "Rain", "Storm", "Fog", "Clear"];
setupSprites("weather", forecasts, (row) => {
  document.querySelector("#forecast").textContent = forecasts[row];
  document.querySelector("#weather strong").textContent =
    `${[26, 21, 18, 17, 11, 16][row]}°C`;
});

const done = document.querySelector("#done");
const homeDone = document.querySelector("#home-done");
for (const checkbox of [done, homeDone]) {
  checkbox.addEventListener("change", () => {
    done.checked = checkbox.checked;
    homeDone.checked = checkbox.checked;
    document.querySelector("#tasks span").textContent = done.checked
      ? "Completed"
      : "Today · 2:00 PM";
  });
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
function scrubWorkspace() {
  frame = undefined;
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
    frame = requestAnimationFrame(scrubWorkspace);
  }
}

function layoutTour() {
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
new ResizeObserver(layoutTour).observe(workspace);
window.addEventListener("resize", layoutTour);
let pastOpening = false;
window.addEventListener(
  "scroll",
  () => {
    if (window.scrollY > 0) startNotch();
    if (!pastOpening && window.scrollY >= 32) {
      pastOpening = true;
      if (!reducedMotion.matches && hero.classList.contains("playing")) {
        setExpanded(true);
      }
    } else if (pastOpening && window.scrollY <= 0) {
      pastOpening = false;
      if (!reducedMotion.matches) setExpanded(false);
    }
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
