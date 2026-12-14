/** Turns what a light shows into a color of the screen. */

const channel = (value) => Math.round(Math.min(Math.max(value, 0), 1) * 255);
const css = (parts) => `rgb(${parts.map(channel).join(" ")})`;

/**
 * A white as it looks beside others. The true color of candle light on a screen is a loud orange,
 * so it is moved towards white.
 */
export function ofKelvin(kelvin) {
  const part = Math.min(Math.max((kelvin - 2000) / 4500, 0), 1);
  const stops = [
    [1, 0.75, 0.46],
    [1, 0.87, 0.67],
    [1, 0.96, 0.9],
    [0.84, 0.91, 1],
  ];
  const place = part * (stops.length - 1);
  const index = Math.min(Math.floor(place), stops.length - 2);
  const mix = place - index;
  return css(stops[index].map((value, at) => value + (stops[index + 1][at] - value) * mix));
}

export function ofHue(hue, saturation = 100) {
  const strength = (saturation / 100) * 0.85;
  return css(
    [5, 3, 1].map((shift) => {
      const place = (shift + hue / 60) % 6;
      return 1 - strength * Math.min(Math.max(Math.min(place, 4 - place), 0), 1);
    }),
  );
}

export const ofPaint = (paint) =>
  !paint ? "var(--ink)" : paint.kelvin ? ofKelvin(paint.kelvin) : ofHue(paint.hue, paint.saturation);

/** The picture of a scene, made of the colors it paints with. */
export function ofScene({ colors }) {
  const all = colors.length ? colors.map(ofPaint) : [ofKelvin(2700)];
  return all.length === 1 ? all[0] : `linear-gradient(135deg, ${all.join(", ")})`;
}

/** What most of the lit lights show. A slider for all of them starts there. */
export function shared(lights) {
  const lit = lights.filter(({ isOn, paint }) => isOn && paint).map(({ paint }) => paint);
  const white = lit.filter(({ kelvin }) => kelvin);
  const colored = lit.filter(({ kelvin }) => !kelvin);
  const most = white.length >= colored.length ? white : colored;
  return most[Math.floor(most.length / 2)];
}
