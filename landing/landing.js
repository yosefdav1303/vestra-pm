const hero = document.querySelector(".hero");
const island = document.querySelector(".island");
const modes = [...hero.querySelectorAll(".modes button")];
const motion = hero.querySelector(".motion");
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
const clock = document.querySelector(".clock");
const timer = document.querySelector("#time-left");
const progress = document.querySelector("#focus progress");
let remaining = 1499;
let clockInterval;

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
  motion.title = paused ? "Play animations" : "Pause animations";
  motion.setAttribute("aria-label", motion.title);
  syncClock();
}

setPaused(reducedMotion.matches);
reducedMotion.addEventListener("change", () =>
  setPaused(reducedMotion.matches),
);
motion.addEventListener("click", () =>
  setPaused(!hero.classList.contains("paused")),
);
for (const mode of modes) {
  mode.addEventListener("click", (event) => {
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
  if (island.dataset.mode === "pets") {
    updateClock();
    clockInterval = setInterval(updateClock, 1000);
  } else if (
    island.dataset.mode === "focus" &&
    !hero.classList.contains("paused")
  ) {
    clockInterval = setInterval(tickFocus, 1000);
  }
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

const workspace = document.querySelector(".workspace");
const tabs = [...workspace.querySelectorAll('[role="tab"]')];
const home = document.querySelector("#home");
const capture = new IntersectionObserver(
  ([entry]) => {
    if (!entry.isIntersecting) return;
    home.classList.add("receiving");
    capture.disconnect();
  },
  { rootMargin: "0px 0px 60px" },
);
capture.observe(homeDone);
home.addEventListener("animationend", (event) => {
  if (event.animationName === "capture") home.classList.remove("receiving");
});

function showWorkspace(tab) {
  for (const item of tabs) {
    item.setAttribute("aria-selected", String(item === tab));
    item.tabIndex = item === tab ? 0 : -1;
    const panel = document.getElementById(item.getAttribute("aria-controls"));
    panel.hidden = item !== tab;
  }
}

document.querySelector(".source").addEventListener("click", () => {
  const scrum = document.querySelector("#tab-scrum");
  showWorkspace(scrum);
  scrum.focus();
});

tabs.forEach((tab, index) => {
  tab.addEventListener("click", () => showWorkspace(tab));
  tab.addEventListener("keydown", (event) => {
    const target = {
      ArrowRight: (index + 1) % tabs.length,
      ArrowLeft: (index + tabs.length - 1) % tabs.length,
      Home: 0,
      End: tabs.length - 1,
    }[event.key];
    if (target === undefined) return;
    event.preventDefault();
    showWorkspace(tabs[target]);
    tabs[target].focus();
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
