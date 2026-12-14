/** The widgets of a room, for a dashboard of Open Home. */

import { asLight, brightness, change, litFirst, nameOf, pictures, power, scenesOf, segments, spot, status, warmth } from "./controls.js";
import { el, say } from "./kit.js";

function small(home, group) {
  const level = group.isOn && group.brightness !== null ? `${Math.round(group.brightness)}%` : null;
  return el(
    "button",
    {
      type: "button",
      className: "face",
      data: { key: "face" },
      ariaPressed: String(group.isOn),
      ariaLabel: nameOf(group),
      disabled: !group.mayChange,
      onclick: () => change(group.id, { on: !group.isOn }),
    },
    el("span", { className: "chain" }, litFirst(home, group, 3).map((light) => spot(light, { size: 52, isButton: false }))),
    el("strong", {}, nameOf(group)),
    level ? el("small", { className: "on" }, level) : status(home, group),
  );
}

const heading = (home, group) => el("header", {}, el("strong", {}, nameOf(group)), status(home, group));

const wide = (home, group) =>
  el(
    "div",
    { className: "face halves" },
    el("div", { className: "spots" }, litFirst(home, group, 4).map((light) => spot(light))),
    el("div", { className: "stack" }, heading(home, group), brightness(group), power(group)),
  );

const large = (home, group) =>
  el(
    "div",
    { className: "face stack" },
    heading(home, group),
    el(
      "div",
      { className: "named" },
      litFirst(home, group, 4).map((light) => el("span", {}, spot(light), el("small", {}, light.name))),
    ),
    brightness(group),
    warmth(asLight(home, group)),
    scenesOf(home, group).length > 0 && segments(home, group, 3),
    power(group),
  );

const scenes = (home, group) =>
  el("div", { className: "face stack" }, pictures(home, group, 4), el("small", {}, nameOf(group)));

/** Draws the widget that the portal asked for. */
export function widget(home, { group: id, widget: name, size }) {
  const group = home.groups.find((one) => one.id === id);
  if (!group) {
    return el("p", { className: "face" }, say("This room is gone"));
  }
  if (name === "scenes") {
    return scenes(home, group);
  }
  return ({ small, large }[size] ?? wide)(home, group);
}
