/** Finds, pairs and forgets bridges. */

import { ask, el, icon, say } from "./kit.js";

const EVERY = 1000;
const PATIENCE = 60;

const LINKS = {
  connecting: "Connecting",
  connected: "Connected",
  unreachable: "Not reachable",
  stranger: "Another device has its address",
  refused: "It forgot this app, pair it again",
};

/** Opens the dialog that pairs a bridge. It ends when one is paired or the person gives up. */
export function addBridge() {
  const inside = el("div", { className: "stack" });
  const dialog = el("dialog", { ariaLabel: say("Add a bridge"), onclose: () => dialog.remove() }, inside);
  const cancel = () => el("button", { type: "button", className: "plain", onclick: () => dialog.close() }, say("Cancel"));
  const show = (...children) => inside.replaceChildren(...children.filter(Boolean));

  async function look() {
    show(el("h2", {}, say("Looking for bridges")), el("i", { className: "waiting" }), cancel());
    const found = await ask("GET", "bridges").catch(() => []);
    if (!dialog.open) {
      return;
    }
    if (found.length === 1) {
      press(found[0].address);
      return;
    }
    choose(found);
  }

  function choose(found, problem) {
    const address = el("input", {
      name: "address",
      placeholder: "192.168.1.2",
      inputMode: "decimal",
      autocomplete: "off",
      ariaLabel: say("Address of the bridge"),
      required: true,
    });
    show(
      el("h2", {}, say(found.length ? "Which bridge?" : "No bridge found")),
      problem && el("p", { className: "signal", role: "alert" }, say(problem)),
      ...found.map((bridge) =>
        el("button", { type: "button", className: "row", onclick: () => press(bridge.address) }, `${bridge.name}, ${bridge.address.split(":")[0]}`),
      ),
      !found.length && !problem && el("p", {}, say("Its address is in the Hue app, under the settings of the bridge")),
      el(
        "form",
        {
          className: "stack",
          onsubmit: (event) => {
            event.preventDefault();
            press(address.value);
          },
        },
        address,
        el("div", { className: "choices" }, cancel(), el("button", { className: "main" }, say("Connect"))),
      ),
    );
  }

  async function press(address) {
    show(
      el("h2", {}, say("Press the round button on the bridge")),
      el("i", { className: "bridge" }, icon("bridge", 72)),
      cancel(),
    );
    for (let left = PATIENCE; left > 0 && dialog.open; left -= 1) {
      try {
        await ask("POST", "bridges", { address });
        dialog.close();
        return;
      } catch (problem) {
        if (problem.code !== "button-not-pressed") {
          choose([], problem.message);
          return;
        }
      }
      await new Promise((resolve) => setTimeout(resolve, EVERY));
    }
    if (dialog.open) {
      choose([], "Nobody pressed the button");
    }
  }

  document.body.append(dialog);
  dialog.showModal();
  look();
}

function forget(bridge) {
  const dialog = el(
    "dialog",
    { ariaLabel: say("Forget this bridge?"), onclose: () => dialog.remove() },
    el(
      "div",
      { className: "stack" },
      el("h2", {}, say("Forget this bridge?")),
      el("p", {}, say("Its lights leave Open Home. Nothing changes in the Hue app.")),
      el(
        "div",
        { className: "choices" },
        el("button", { type: "button", className: "plain", onclick: () => dialog.close() }, say("Cancel")),
        el(
          "button",
          {
            type: "button",
            className: "main danger",
            onclick: () => ask("DELETE", `bridges/${bridge.id}`).finally(() => dialog.close()),
          },
          say("Forget"),
        ),
      ),
    ),
  );
  document.body.append(dialog);
  dialog.showModal();
}

/** The paired bridges, for whoever manages them. */
export const bridges = (home) =>
  el(
    "section",
    { className: "bridges" },
    el("h2", {}, say("Bridges")),
    home.bridges.map((bridge) =>
      el(
        "div",
        { className: "tile bridge" },
        el("strong", {}, bridge.name),
        el("small", { className: bridge.link === "connected" ? "on" : bridge.link === "connecting" ? "" : "signal" }, say(LINKS[bridge.link])),
        el("small", {}, bridge.address),
        el(
          "span",
          { className: "choices" },
          el("button", { type: "button", className: "plain", data: { key: `forget-${bridge.id}` }, onclick: () => forget(bridge) }, say("Forget")),
          bridge.link === "refused" &&
            el("button", { type: "button", className: "plain", onclick: addBridge }, say("Pair again")),
        ),
      ),
    ),
    el("button", { type: "button", className: "add", data: { key: "add" }, onclick: addBridge }, icon("plus"), say("Add a bridge")),
  );

/** What is there before the first bridge. */
export const welcome = (home) =>
  el(
    "section",
    { className: "welcome" },
    el("i", { className: "bridge" }, icon("bulb", 56)),
    el("h1", {}, say("No lights yet")),
    home.mayManage
      ? el("button", { type: "button", className: "main", data: { key: "add" }, onclick: addBridge }, say("Add a bridge"))
      : el("p", {}, say("Ask whoever manages this home to add a bridge")),
  );
