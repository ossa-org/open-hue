# Local bridges only

## Context

A Hue bridge can be reached over the LAN or through the cloud of the maker. The local API has two generations. The older one answers without encryption and has to be asked again and again. The newer one needs TLS and reports changes by itself. The certificate of a bridge is signed by the maker or, on older software, by the bridge.

## Decision

The plugin speaks the newer API on the LAN. It looks for bridges with mDNS and by asking the addresses of the home network, and an address can be typed in.

At pairing the plugin keeps the fingerprint of the certificate. From then on the key is only sent to a device that shows the same certificate.

## Rejected

- **The cloud of the maker.** It needs an account and a registered app, and the lights would depend on the internet.
- **The discovery address of the maker.** It is quick, but tells a server outside which home asks.
- **The older API.** Older bridges would work, but without encryption, and a change made elsewhere would be seen late.
- **Trusting the certificate authority of the maker.** Bridges that sign for themselves would be refused, and the authority proves that a device is a bridge, not that it is this one.

## Consequences

- The first, round bridge does not work.
- A bridge that gets a new certificate, after a reset for example, has to be paired again.
- Whoever answers in place of the bridge at the moment of pairing is trusted. The button has to be pressed on the real one for anything to work, so the mistake shows.
- Without an internet connection everything works.
