# Open Hue

Open Hue finds a Hue bridge on the LAN, pairs with it, and shows its lights, rooms, scenes and sensors as things of Open Home. The portal starts it as a process of its own and talks to it over the bus of the [Open Home SDK](https://github.com/ossa-org/open-home-sdk).

## Shape

```mermaid
flowchart LR
  page["Page and widgets in web"] --> plugin["crates/plugin"]
  portal["Open Home"] --> plugin
  plugin --> app["crates/app"]
  app --> domain["crates/domain"]
  infra["crates/infrastructure"] --> app
  plugin --> infra
  infra --> bridge["Hue bridge on the LAN"]
  infra --> documents["Documents in Open Home"]
```

`crates/domain` has no I/O. `crates/app` keeps the bridges connected and paces what they are asked, behind four ports. `crates/infrastructure` implements the ports. `crates/plugin` wires it together and is the only one that knows Open Home.

## Codemap

| Path | Holds |
| --- | --- |
| `crates/domain` | Ids, keys and fingerprints, lights, groups, scenes, sensors, what a change may do to which light, colors, and the addresses of a home network |
| `crates/app` | `Hue`, the bridges and the home as it is now; `Pace`, the queue in front of a bridge; the ports and their fakes |
| `crates/infrastructure` | Discovery, TLS with a pinned certificate, the API of the bridge, its resources read into a home, the documents |
| `crates/plugin` | Things with their properties, actions and widgets, the level a person has, the requests of the page |
| `crates/pretend` | A bridge with made-up rooms that speaks the same API over TLS |
| `web/page.js` | The page: rooms, one room, one light, sensors, bridges |
| `web/widgets.js` | The widgets of a room |
| `web/controls.js`, `web/paint.js` | Spots, sliders and scenes for both, and colors on a screen |
| `web/kit.js` | Words, elements, requests and icons |

## Flows

### Finding and pairing

Discovery listens for `_hue._tcp.local` with mDNS. When nobody is heard, as in a container, it asks port 443 of the addresses in the own subnets, and then of the networks homes usually have. A bridge tells its id, name and model without a key.

Pairing asks the bridge for a key. It only gives one when the round button was pressed just before, so the page asks once a second for a minute. The fingerprint of the certificate is kept with the key. An address outside the home network is refused before anything is sent. A typed address may also be the own machine, where a simulated bridge can run.

### Staying connected

The connection reads all resources once and then follows the event stream. An event holds only what changed, so it is merged into the raw resource, and the home is read from the resources again. A field this plugin does not know costs nothing. A bridge that was silent for a minute is asked for its name, so one that hangs is noticed. All resources are read again every ten minutes, in case an event was lost.

A broken connection is tried again with a growing pause. When the bridge does not answer, discovery looks for the same id at another address, and the certificate is compared before the key is sent there. A bridge that refuses the key is shown as one to pair again. Meanwhile its lights are still there, but out of reach.

### Changing a light

A bridge takes about ten changes of lights in a second and one of a group. `Pace` keeps one waiting change for each light and group. A newer one is folded into it, so a hand on a slider sends the first position, a few on the way, and always the last.

A bridge reports a change late and sometimes reports the old state first. So the home is shown the way it was asked to be until the change was done and one and a half seconds passed. A scene ends that at once, because it replaces what was asked before.

A color the light cannot show becomes the closest one it can. The triangle of colors comes from the light.

### Rights

The portal checks its own actions. The page asks this plugin, with the person in a header that the portal sets. A right on a room covers the lights in it, because whoever switches the room switches them anyway. A right on a light says nothing about its room. Pairing and forgetting need the right to manage the whole plugin.

## Data stores

A paired bridge is one document: its name, model, address, the fingerprint of its certificate, and the key. Open Home keeps it in the database chosen for the plugin and puts it in its backups. Nothing else is stored: lights, rooms and scenes live in the bridge.

## Invariants

- The key is never sent to a device with another certificate.
- Nothing outside the LAN is asked.
- Every change passes `Pace`, and every request of the page passes `rights.rs`.
- A lamp that was removed from the bridge is in no group and has no thing.
