/** What every page of this plugin is made with: words, elements, requests and icons. */

let words = {};

/** Learns the language of the portal. The English text is the key, so a missing one is readable. */
export async function speak(language) {
  const answer = language && language !== "en" ? await fetch(`languages/${language}.json`) : null;
  words = answer?.ok ? await answer.json() : {};
}

export const say = (text, values = {}) =>
  (words[text] ?? text).replace(/\{(\w+)\}/g, (_, name) => values[name] ?? "");

/** Makes an element. A name that starts with `on` is an event, `data` and `style` take objects. */
export function el(tag, properties = {}, ...children) {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(properties)) {
    if (value === undefined || value === null) {
      continue;
    }
    if (name === "data") {
      Object.assign(element.dataset, value);
    } else if (name === "style") {
      for (const [key, part] of Object.entries(value)) {
        element.style.setProperty(key, part);
      }
    } else if (name.startsWith("on")) {
      element.addEventListener(name.slice(2), value);
    } else if (name in element) {
      element[name] = value;
    } else {
      element.setAttribute(name, value);
    }
  }
  element.append(...children.flat().filter((child) => child !== null && child !== undefined && child !== false));
  return element;
}

export class Refused extends Error {
  constructor({ code, message }) {
    super(message ?? "The portal does not answer");
    this.code = code;
  }
}

/** Asks the plugin. A refusal carries the code and the words of the plugin. */
export async function ask(method, path, body) {
  const answer = await fetch(`api/${path}`, {
    method,
    headers: { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await answer.text();
  const said = text && answer.headers.get("content-type")?.includes("json") ? JSON.parse(text) : undefined;
  if (!answer.ok) {
    throw new Refused(said ?? {});
  }
  return said;
}

const SHAPES = {
  back: "m15 18-6-6 6-6",
  bulb: "M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5M9 18h6M10 22h4",
  bridge: "M6 3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3zM12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z",
  day: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M6.3 17.7l-1.4 1.4M19.1 4.9l-1.4 1.4",
  plus: "M5 12h14M12 5v14",
  power: "M12 2v10M18.4 6.6a9 9 0 1 1-12.77.04",
};

export function icon(name, size = 20) {
  const space = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(space, "svg");
  const path = document.createElementNS(space, "path");
  path.setAttribute("d", SHAPES[name]);
  for (const [key, value] of Object.entries({ viewBox: "0 0 24 24", width: size, height: size, "aria-hidden": true })) {
    svg.setAttribute(key, value);
  }
  svg.append(path);
  return svg;
}
