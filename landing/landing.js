const hero = document.querySelector(".hero");
const island = document.querySelector(".island");
const modes = [...hero.querySelectorAll(".modes button")];
const motion = hero.querySelector(".motion");
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
const clock = document.querySelector(".clock");
const timer = document.querySelector("#time-left");
const progress = document.querySelector("#focus progress");
let tourSeconds = 0;
let touring = !reducedMotion.matches;
let remaining = 1499;

function showPreview(button, moveFocus = false) {
  const active = document.getElementById(button.getAttribute("aria-controls"));
  island.dataset.mode = button.getAttribute("aria-controls");
  for (const mode of modes) {
    mode.setAttribute("aria-pressed", String(mode === button));
    document.getElementById(mode.getAttribute("aria-controls")).hidden =
      mode !== button;
  }
  clock.textContent = new Date().toTimeString().slice(0, 5);
  if (moveFocus) active.querySelector("button,input")?.focus();
}

function stopTour() {
  touring = false;
}

function setPaused(paused) {
  hero.classList.toggle("paused", paused);
  hero.classList.toggle("playing", !paused);
  motion.title = paused ? "Play animations" : "Pause animations";
  motion.setAttribute("aria-label", motion.title);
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
    stopTour();
    showPreview(mode, event.detail === 0);
  });
}

island.addEventListener("focusin", stopTour);
island.addEventListener("pointerdown", stopTour);

setInterval(() => {
  if (document.hidden) return;
  if (!hero.classList.contains("paused")) {
    // Play through the modes once, returning to music unless a visitor takes control.
    if (touring && ++tourSeconds % 7 === 0) {
      const next = tourSeconds / 7;
      showPreview(modes[next % modes.length]);
      if (next === modes.length) stopTour();
    }
    if (island.dataset.mode === "focus") {
      remaining = remaining > 0 ? remaining - 1 : 1500;
      const minutes = String(Math.floor(remaining / 60)).padStart(2, "0");
      const seconds = String(remaining % 60).padStart(2, "0");
      timer.textContent = `${minutes}:${seconds}`;
      progress.value = progress.max - remaining;
    }
  }
  if (island.dataset.mode === "pets")
    clock.textContent = new Date().toTimeString().slice(0, 5);
}, 1000);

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
done.addEventListener("change", () => {
  document.querySelector("#tasks span").textContent = done.checked
    ? "Completed"
    : "Today · 2:00 PM";
});

const workspace = document.querySelector(".workspace");
const tourControl = workspace.querySelector(".motion");
const tabs = [...workspace.querySelectorAll('[role="tab"]')];
let manualPreview = false;

function setWorkspaceMotion(state) {
  const label = {
    playing: "Pause workspace tour",
    paused: "Resume workspace tour",
    static: "Play workspace tour",
  }[state];
  workspace.classList.toggle("paused", state !== "playing");
  workspace.classList.toggle("static", state === "static");
  tourControl.title = label;
  tourControl.setAttribute("aria-label", label);
}

function followMotionPreference() {
  manualPreview = false;
  setWorkspaceMotion(reducedMotion.matches ? "static" : "playing");
}
followMotionPreference();
reducedMotion.addEventListener("change", followMotionPreference);

const visibility = new IntersectionObserver(
  ([entry]) => {
    workspace.classList.toggle("offscreen", entry.intersectionRatio < 0.25);
  },
  { threshold: 0.25 },
);
visibility.observe(workspace.querySelector(".previews"));

function showWorkspace(tab) {
  for (const item of tabs) {
    item.setAttribute("aria-selected", String(item === tab));
    item.tabIndex = item === tab ? 0 : -1;
    document.getElementById(item.getAttribute("aria-controls")).hidden =
      item !== tab;
  }
}

function selectPreview(tab) {
  manualPreview = true;
  showWorkspace(tab);
  setWorkspaceMotion(reducedMotion.matches ? "static" : "playing");
}

tourControl.addEventListener("click", () => {
  if (workspace.classList.contains("static")) {
    manualPreview = false;
    showWorkspace(tabs[0]);
  }
  setWorkspaceMotion(
    workspace.classList.contains("paused") ? "playing" : "paused",
  );
});

workspace.addEventListener("animationend", (event) => {
  if (event.animationName !== "advance") return;
  const next = tabs[tabs.indexOf(event.target) + 1];
  if (manualPreview || event.target === document.activeElement) {
    setWorkspaceMotion("static");
    return;
  }
  showWorkspace(next ?? tabs[0]);
  if (!next) setWorkspaceMotion("static");
});
workspace.querySelector(".previews").addEventListener("focusin", () => {
  manualPreview = true;
});

tabs.forEach((tab, index) => {
  tab.addEventListener("click", () => selectPreview(tab));
  tab.addEventListener("keydown", (event) => {
    const target = {
      ArrowRight: (index + 1) % tabs.length,
      ArrowLeft: (index + tabs.length - 1) % tabs.length,
      Home: 0,
      End: tabs.length - 1,
    }[event.key];
    if (target === undefined) return;
    event.preventDefault();
    selectPreview(tabs[target]);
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
