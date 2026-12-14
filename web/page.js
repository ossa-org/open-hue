/** The page of the plugin. The address says which part of the home is shown, or which widget. */

import { bridges, welcome } from "./bridges.js";
import { asLight, brightness, change, color, isHeld, lightsOf, litFirst, nameOf, pictures, power, prepare, scenesOf, spot, status, warmth } from "./controls.js";
import { ask, el, icon, say, speak } from "./kit.js";
import { widget } from "./widgets.js";

const AWAY_AFTER = 3000;
const main = document.querySelector("main");
const asked = Object.fromEntries(new URLSearchParams(location.search));
document.documentElement.dataset.widget = asked.widget ?? "";
document.documentElement.dataset.size = asked.size ?? "";

let home;
let open = asked;

function go(to) {
  open = to;
  draw();
  scrollTo(0, 0);
}

/** The way back on the left, and on the right the switch of what is shown. */
const header = (title, under, thing) =>
  el(
    "header",
    { className: "bar" },
    el("button", { type: "button", className: "round", data: { key: "back" }, ariaLabel: say("Back"), onclick: () => go({}) }, icon("back")),
    el("span", {}, el("h1", {}, title), under),
    thing
      ? el(
          "button",
          {
            type: "button",
            className: "round power",
            data: { key: `power-${thing.id}` },
            ariaLabel: say("On or off"),
            ariaPressed: String(thing.isOn),
            disabled: !thing.mayChange,
            onclick: () => change(thing.id, { on: !thing.isOn }),
          },
          icon("power"),
        )
      : el("i", { className: "round" }),
  );

const room = (group) =>
  el(
    "section",
    { className: "tile room" },
    el(
      "button",
      { type: "button", className: "open", data: { key: `open-${group.id}` }, onclick: () => go({ group: group.id }) },
      el("strong", {}, nameOf(group)),
      status(home, group),
    ),
    el("div", { className: "spots" }, litFirst(home, group, 5).map((light) => spot(light, { size: 40 }))),
    brightness(group),
    power(group),
  );

function roomPage(group) {
  const all = asLight(home, group);
  return [
    header(nameOf(group), status(home, group), group),
    el("div", { className: "controls" }, brightness(group), warmth(all), ...color(all)),
    scenesOf(home, group).length > 0 && el("section", {}, el("h2", {}, say("Scenes")), pictures(home, group)),
    el(
      "section",
      { className: "lights" },
      lightsOf(home, group).map((light) =>
        el(
          "div",
          { className: "tile light" },
          spot(light),
          el(
            "button",
            { type: "button", className: "open", data: { key: `open-${light.id}` }, onclick: () => go({ light: light.id, from: group.id }) },
            el("strong", {}, light.name),
            lightStatus(light),
          ),
          brightness(light),
        ),
      ),
    ),
  ];
}

function lightStatus({ isReachable, isOn, brightness: level }) {
  if (!isReachable) {
    return el("small", { className: "signal" }, say("Not reachable"));
  }
  if (!isOn) {
    return el("small", {}, say("Off"));
  }
  return el("small", { className: "on" }, level === null ? say("On") : `${Math.round(level)}%`);
}

const EFFECTS = {
  candle: "Candle",
  cosmos: "Cosmos",
  enchant: "Enchant",
  fire: "Fireplace",
  glisten: "Glisten",
  opal: "Opal",
  prism: "Prism",
  sparkle: "Sparkle",
  sunbeam: "Sunbeam",
  underwater: "Underwater",
};

const lightPage = (light) => [
  header(light.name, lightStatus(light), light),
  el("div", { className: "controls" }, spot(light, { size: 96 }), brightness(light), warmth(light), ...color(light)),
  light.effects.length > 0 &&
    el(
      "section",
      {},
      el("h2", {}, say("Effect")),
      el(
        "div",
        { className: "chips" },
        ["no_effect", ...light.effects].map((effect) =>
          el(
            "button",
            {
              type: "button",
              data: { key: `effect-${effect}` },
              ariaPressed: String((light.effect ?? "no_effect") === effect),
              disabled: !light.mayChange,
              onclick: () => change(light.id, { effect }),
            },
            say(effect === "no_effect" ? "None" : (EFFECTS[effect] ?? effect)),
          ),
        ),
      ),
    ),
];

/** The bridge measures in Celsius, and each person chose in Open Home what to read. */
function degrees(celsius) {
  const isFahrenheit = window.openHome?.degrees === "fahrenheit";
  const value = isFahrenheit ? Math.round(celsius * 1.8 + 32) : celsius;
  const text = value.toLocaleString(document.documentElement.lang, { maximumFractionDigits: 1 });
  return `${text} ${isFahrenheit ? "°F" : "°C"}`;
}

function reading(sensor) {
  const parts = [
    sensor.isOpen !== null && say(sensor.isOpen ? "Open" : "Closed"),
    sensor.motion !== null && say(sensor.motion ? "Motion" : "No motion"),
    sensor.temperature !== null && degrees(sensor.temperature),
    sensor.lux !== null && `${Math.round(sensor.lux)} lx`,
    sensor.battery !== null && `${say("Battery")} ${sensor.battery}%`,
  ];
  return parts.filter(Boolean).join(", ");
}

const sensors = (all) =>
  all.length > 0 &&
  el(
    "section",
    { className: "sensors" },
    el("h2", {}, say("Sensors")),
    all.map((sensor) =>
      el(
        "div",
        { className: "tile sensor" },
        el("strong", {}, sensor.name),
        sensor.isReachable ? el("small", {}, reading(sensor)) : el("small", { className: "signal" }, say("Not reachable")),
      ),
    ),
  );

function overview() {
  if (!home.isPaired) {
    return [welcome(home)];
  }
  const inRooms = new Set(home.groups.flatMap(({ lights }) => lights));
  const alone = home.lights.filter(({ id }) => !inRooms.has(id));
  return [
    el("div", { className: "rooms" }, home.groups.map(room)),
    alone.length > 0 &&
      el("section", { className: "lights" }, alone.map((light) => el("div", { className: "tile light" }, spot(light), el("strong", {}, light.name), brightness(light)))),
    sensors(home.sensors),
    home.mayManage && bridges(home),
  ];
}

function content() {
  if (asked.widget) {
    return [widget(home, asked)];
  }
  const group = home.groups.find(({ id }) => id === open.group);
  const light = home.lights.find(({ id }) => id === open.light);
  const sensor = home.sensors.find(({ id }) => id === open.sensor);
  if (group) {
    return roomPage(group);
  }
  if (light) {
    return lightPage(light);
  }
  return sensor ? [header(sensor.name), sensors([sensor])] : overview();
}

/** Draws all of it again and gives the focus back. */
function draw() {
  if (!home || isHeld()) {
    return;
  }
  const focused = document.activeElement?.closest("main [data-key]")?.dataset.key;
  main.replaceChildren(...content().filter(Boolean));
  main.ariaBusy = "false";
  if (focused) {
    main.querySelector(`[data-key="${CSS.escape(focused)}"]`)?.focus({ preventScroll: true });
  }
}

async function refresh() {
  try {
    home = await ask("GET", "home");
    draw();
  } catch (problem) {
    complain(problem);
  }
}

let notice;

function complain(problem) {
  console.error(problem);
  notice?.remove();
  notice = el("p", { className: "notice", role: "alert" }, say(problem.message));
  document.body.append(notice);
  setTimeout((shown) => shown.remove(), 6000, notice);
  if (home) {
    draw();
  }
}

prepare(refresh, complain);
main.ariaBusy = "true";
await speak(document.documentElement.lang);
window.addEventListener("open-home", async ({ detail }) => {
  await speak(detail.language);
  draw();
});

let away;
const changes = new EventSource("api/changes");
changes.onmessage = refresh;
changes.onopen = () => {
  clearTimeout(away);
  away = undefined;
  document.documentElement.dataset.away = "false";
  refresh();
};
changes.onerror = () => {
  away ??= setTimeout(() => {
    document.documentElement.dataset.away = "true";
  }, AWAY_AFTER);
};
