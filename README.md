<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.svg">
  <img src="docs/images/banner-light.svg" width="100%" alt="Open Hue. Your Philips Hue lights, next to the things in your home. A lamp, a motion sensor, a smart plug and Open Home let go of lines that lead far away, and connect to the Open Hue mark, a light bulb with a round opening, instead.">
</picture>

A plugin of [Open Home](https://github.com/ossa-org/open-home).

[![CI](https://github.com/ossa-org/open-hue/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/ossa-org/open-hue/actions/workflows/ci.yml)
[![Licence](https://img.shields.io/badge/Licence-MIT%20or%20Apache--2.0-555?labelColor=333)](#license)

[Why](#why) · [What it does](#what-it-does) · [Devices](#devices) · [Getting started](#getting-started) · [Contributing](#contributing)

</div>

> [!NOTE]
> Open Hue has no release yet. It is tested against a made-up bridge that speaks the same API, and not yet against a real one.

## Why

The lights, the bridge and you are in the same home, so switching a lamp does not have to go further than that.

[Open Home](https://github.com/ossa-org/open-home) is a portal for the things in your home that runs on your own machine. Open Hue brings the lights of a Hue bridge into it. It talks to the bridge on your own network, so it needs no Hue account and no internet connection.

## What it does

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/rooms-dark.png">
  <img src="docs/images/rooms-light.png" alt="The page of Open Hue: a tile for each room, with its lights in the colours they have now, a slider for the brightness and a switch">
</picture>

Every room shows its lights in the colours they have now. Touch one to switch it, or open the room for colours, whites and scenes.

| You can | How |
| --- | --- |
| Switch and dim | One light, or a whole room or zone at once |
| Choose a colour or a white | Only what the light can show is offered |
| Set a scene | The scenes you made in the Hue app are there |
| Read the sensors | Motion, contact, temperature and brightness, with their batteries |
| Share a room | Each person gets the rooms or the lights you allow |

### On a dashboard

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/widgets-dark.png">
  <img src="docs/images/widgets-light.png" alt="The widgets of Open Hue: a room in three sizes, and the scenes of a room">
</picture>

**Room** comes in three sizes, and **Scenes** sets one with a single tap. Both work right on the dashboard.

## Devices

Any light, plug or sensor that is paired with a square Hue Bridge. The first, round bridge does not work, because it has no encrypted API. Lights that are connected over Bluetooth, without a bridge, do not work either.

## Getting started

The plugin will be in the catalog of Open Home after its first release. Until then, build the package. It needs [Docker](https://docs.docker.com/get-docker/).

```bash
git clone https://github.com/ossa-org/open-hue.git
cd open-hue
docker buildx build --output type=local,dest=package .
```

1. In Open Home, open **Settings, Plugins** and drop the file from `package` there.
2. Open the page of Open Hue and choose your bridge. If it is not found, type its address.
3. Press the round button on the bridge within a minute.

Open Hue keeps the key it gets from the bridge, and sends it only to a device with the same certificate.

## Contributing

Contributions are welcome, also from people without a bridge. This opens the page with made-up lights on `http://127.0.0.1:1440`:

```bash
cargo run -p open-hue-plugin --example workbench
```

| Document | What it is for |
| --- | --- |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to report, change and review something |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Crates, flows, where data lives |
| [AGENTS.md](AGENTS.md) | Rules for people and agents changing the repo |
| [docs/decisions/](docs/decisions/README.md) | Decisions that are hard to reverse |
| [MAINTAINERS.md](MAINTAINERS.md) | Who looks after what, and how decisions are made |
| [SECURITY.md](SECURITY.md) | How to report a vulnerability |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | How people treat each other here |

## Related projects

| Project | What it is |
| --- | --- |
| [Open Home](https://github.com/ossa-org/open-home) | The portal this plugin is for |
| [Open Home SDK](https://github.com/ossa-org/open-home-sdk) | What a plugin is built with |
| [Open Robot](https://github.com/ossa-org/open-robot) | Roomba and Braava robots, as a desktop app and as a plugin |
| [Open Klarta](https://github.com/ossa-org/open-klarta) | Klarta humidifiers, not ready yet |
| [Open Weather](https://github.com/ossa-org/open-weather) | The weather and the air outside |
| [Open MikroTik](https://github.com/ossa-org/open-mikrotik) | The metrics of a MikroTik router |

## License

Open Hue is a project of [OSSA](https://github.com/ossa-org), Open Source Software Anything.

Licensed under either of

- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/license/mit>)
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)

at your option. SPDX: `MIT OR Apache-2.0`.

The packages it is built from keep their own licences. [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) lists them with their texts.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

### Trademarks

Open Hue is an independent project. It is not made, endorsed or supported by Philips or Signify. Philips and Hue are trademarks of their owners and are used here only to say which lights the plugin works with.
