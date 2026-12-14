/** The controls of a light and of a room, the same on the page and in a widget. */

import { ask, el, icon, say } from "./kit.js";
import { ofHue, ofPaint, ofScene, shared } from "./paint.js";

const STEP = 120;
let held = false;
let afterwards = () => undefined;
let complain = () => undefined;

/** Says what to do when a hand lets go, and where a failure is shown. */
export function prepare(released, failed) {
  afterwards = released;
  complain = failed;
}

/** While a hand holds a slider nothing is drawn again, or it would lose the slider. */
export const isHeld = () => held;

export const change = (id, values) => ask("POST", `things/${id}`, values).catch(complain);

export const lightsOf = (home, group) =>
  group.lights.map((id) => home.lights.find((light) => light.id === id)).filter(Boolean);

/** The ones that are on come first, because only so many fit. */
export const litFirst = (home, group, most) =>
  [...lightsOf(home, group)].sort((one, other) => other.isOn - one.isOn).slice(0, most);

export const nameOf = (group) => (group.kind === "home" ? say("All lights") : group.name);

export function status(home, group) {
  const lights = lightsOf(home, group);
  const lit = lights.filter(({ isOn, isReachable }) => isOn && isReachable).length;
  if (lights.length && lights.every(({ isReachable }) => !isReachable)) {
    return el("small", { className: "signal" }, say("Not reachable"));
  }
  return lit
    ? el("small", { className: "on" }, say("{lit} of {all} on", { lit, all: lights.length }))
    : el("small", {}, say("Off"));
}

/** A light as a round spot of its color. A tap switches it. */
export function spot(light, { size = 54, isButton = true } = {}) {
  const isLit = light.isOn && light.isReachable;
  const style = { "--size": `${size}px`, "--paint": isLit ? ofPaint(light.paint) : "var(--press)" };
  if (!isButton) {
    return el("i", { className: "spot", style, data: { lit: isLit } });
  }
  return el("button", {
    type: "button",
    className: "spot",
    style,
    data: { key: `spot-${light.id}`, lit: isLit },
    ariaLabel: light.name,
    ariaPressed: String(light.isOn),
    disabled: !light.mayChange || !light.isReachable,
    onclick: () => change(light.id, { on: !light.isOn }),
  });
}

export function power({ id, isOn, mayChange }) {
  return el(
    "span",
    { className: "pill" },
    el(
      "button",
      {
        type: "button",
        className: "power",
        data: { key: `power-${id}` },
        ariaLabel: say("On or off"),
        ariaPressed: String(isOn),
        disabled: !mayChange,
        onclick: () => change(id, { on: !isOn }),
      },
      icon("power"),
    ),
  );
}

/** Sends the way of a hand as it moves, but not faster than anybody can see, and then the end. */
function slider({ id, name, label, value, min, max, look, style, isOff, mayChange, toValues }) {
  let timer;
  const fill = (input) => {
    const part = (input.valueAsNumber - min) / (max - min);
    input.style.setProperty("--part", String(part));
  };
  const send = (input) => {
    clearTimeout(timer);
    timer = undefined;
    change(id, toValues(input.valueAsNumber));
  };
  const input = el("input", {
    type: "range",
    min,
    max,
    className: `slider ${look}`,
    style,
    data: { key: `${name}-${id}`, off: isOff === true },
    ariaLabel: label,
    disabled: !mayChange,
    onpointerdown: () => {
      held = true;
    },
    oninput: ({ target }) => {
      fill(target);
      timer ??= setTimeout(send, STEP, target);
    },
    onchange: ({ target }) => {
      send(target);
    },
  });
  for (const event of ["pointerup", "pointercancel"]) {
    input.addEventListener(event, () => {
      held = false;
      afterwards();
    });
  }
  input.value = value;
  fill(input);
  return input;
}

export const brightness = ({ id, brightness: level, isOn, mayChange }) =>
  level !== null &&
  slider({
    id,
    name: "brightness",
    label: say("Brightness"),
    value: level,
    min: 1,
    max: 100,
    look: "level",
    isOff: !isOn,
    mayChange,
    toValues: (brightness) => ({ brightness }),
  });

export function warmth({ id, warmth: range, paint, mayChange }) {
  const [min, max] = range?.map(Math.round) ?? [];
  return (
    range &&
    slider({
      id,
      name: "warmth",
      label: say("Warmth"),
      value: paint?.kelvin ?? (min + max) / 2,
      min,
      max,
      look: "knob warm",
      isOff: !paint?.kelvin,
      mayChange,
      toValues: (warmth) => ({ warmth }),
    })
  );
}

/** The hue, and beside it how strong it is once there is a color. */
export function color({ id, hasColor, paint, mayChange }) {
  if (!hasColor) {
    return [];
  }
  const { hue = 0, saturation = 100 } = paint ?? {};
  const common = { id, look: "knob", isOff: !paint || paint.hue === undefined, mayChange };
  return [
    slider({
      ...common,
      name: "hue",
      label: say("Color"),
      value: hue,
      min: 0,
      max: 360,
      look: "knob hue",
      toValues: (value) => ({ color: { hue: value, saturation } }),
    }),
    paint?.hue !== undefined &&
      slider({
        ...common,
        name: "saturation",
        label: say("Saturation"),
        value: saturation,
        min: 0,
        max: 100,
        look: "knob strength",
        style: { "--paint": ofHue(hue) },
        toValues: (value) => ({ color: { hue, saturation: value } }),
      }),
  ];
}

/** A room with what its lights have in common, so the controls of a light fit it. */
export function asLight(home, group) {
  const lights = lightsOf(home, group);
  const ranges = lights.map(({ warmth }) => warmth).filter(Boolean);
  return {
    ...group,
    paint: shared(lights),
    warmth: ranges.length
      ? [Math.min(...ranges.map(([warmest]) => warmest)), Math.max(...ranges.map(([, coolest]) => coolest))]
      : null,
    hasColor: lights.some(({ hasColor }) => hasColor),
  };
}

export const scenesOf = (home, group) => home.scenes.filter((scene) => scene.group === group.id);

const recall = (scene) => () => ask("POST", `scenes/${scene.id}`).catch(complain);

/** Scenes as round pictures. */
export const pictures = (home, group, most = Number.POSITIVE_INFINITY) =>
  el(
    "div",
    { className: "pictures" },
    inOrder(scenesOf(home, group))
      .slice(0, most)
      .map((scene) =>
        el(
          "button",
          {
            type: "button",
            className: "picture",
            data: { key: `scene-${scene.id}` },
            ariaPressed: String(scene.isActive),
            disabled: !group.mayChange,
            onclick: recall(scene),
          },
          el("i", { style: { background: ofScene(scene) } }, scene.followsTheDay && icon("day")),
          el("small", {}, scene.name),
        ),
      ),
  );

/** Scenes as words in one row. */
export const segments = (home, group, most) =>
  el(
    "div",
    { className: "segments" },
    inOrder(scenesOf(home, group))
      .slice(0, most)
      .map((scene) =>
        el(
          "button",
          {
            type: "button",
            data: { key: `scene-${scene.id}` },
            ariaPressed: String(scene.isActive),
            disabled: !group.mayChange,
            onclick: recall(scene),
          },
          scene.name,
        ),
      ),
  );

/** The active one is always among the first, or a small widget would not show it. */
const inOrder = (scenes) => {
  const at = scenes.findIndex(({ isActive }) => isActive);
  return at < 3 ? scenes : [scenes[at], ...scenes.filter((_, index) => index !== at)];
};
