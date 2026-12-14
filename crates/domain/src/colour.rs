//! People choose a hue and a saturation. A light takes a point on the CIE chromaticity diagram, and
//! each kind of light reaches only a triangle of it.

const TINY: f64 = 1e-9;

/// A point on the CIE 1931 chromaticity diagram.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Xy {
    pub x: f64,
    pub y: f64,
}

/// The colours a light can make: all between its red, its green and its blue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gamut {
    pub red: Xy,
    pub green: Xy,
    pub blue: Xy,
}

/// A colour at full brightness, as a person picks it: 0 to 360 degrees and 0 to 100 percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colour {
    pub hue: f64,
    pub saturation: f64,
}

/// The temperature of a white. Bridges count it in mireds, which is a million divided by it.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Kelvin(pub f64);

impl Kelvin {
    pub fn from_mirek(mirek: u32) -> Self {
        Self(1_000_000.0 / f64::from(mirek.max(1)))
    }

    /// The closest value a bridge knows, which is between 153 and 500.
    pub fn to_mirek(self) -> u32 {
        (1_000_000.0 / self.0.max(1.0)).round().clamp(153.0, 500.0) as u32
    }
}

impl Gamut {
    /// The gamut of today's lights, for one that does not tell its own.
    pub const WIDE: Self = Self {
        red: Xy {
            x: 0.6915,
            y: 0.3083,
        },
        green: Xy { x: 0.17, y: 0.7 },
        blue: Xy {
            x: 0.1532,
            y: 0.0475,
        },
    };

    /// Brings a colour into reach: the closest one that the light can make.
    pub fn fit(self, wanted: Xy) -> Xy {
        let sides = [
            (self.red, self.green),
            (self.green, self.blue),
            (self.blue, self.red),
        ];
        let turns = sides.map(|(start, end)| side(start, end, wanted));
        if turns.iter().all(|turn| *turn >= -TINY) || turns.iter().all(|turn| *turn <= TINY) {
            return wanted;
        }
        sides
            .map(|(start, end)| closest(start, end, wanted))
            .into_iter()
            .min_by(|one, other| distance(*one, wanted).total_cmp(&distance(*other, wanted)))
            .unwrap_or(wanted)
    }
}

/// On which side of a line a point is, and how far.
fn side(start: Xy, end: Xy, point: Xy) -> f64 {
    (end.x - start.x) * (point.y - start.y) - (end.y - start.y) * (point.x - start.x)
}

/// The point of a line between two points that is closest to another.
fn closest(start: Xy, end: Xy, point: Xy) -> Xy {
    let (x, y) = (end.x - start.x, end.y - start.y);
    let part = ((point.x - start.x) * x + (point.y - start.y) * y) / (x * x + y * y).max(TINY);
    let part = part.clamp(0.0, 1.0);
    Xy {
        x: start.x + x * part,
        y: start.y + y * part,
    }
}

fn distance(one: Xy, other: Xy) -> f64 {
    (one.x - other.x).hypot(one.y - other.y)
}

impl Colour {
    pub fn to_xy(self) -> Xy {
        let [red, green, blue] = self.to_rgb().map(to_linear);
        let x = 0.412_456_4 * red + 0.357_576_1 * green + 0.180_437_5 * blue;
        let y = 0.212_672_9 * red + 0.715_152_2 * green + 0.072_175 * blue;
        let z = 0.019_333_9 * red + 0.119_192 * green + 0.950_304_1 * blue;
        let sum = x + y + z;
        Xy {
            x: x / sum,
            y: y / sum,
        }
    }

    /// The colour on a screen that comes closest. A point has no brightness, so it is the brightest.
    pub fn from_xy(Xy { x, y }: Xy) -> Self {
        let y = y.max(TINY);
        let (big_x, big_z) = (x / y, (1.0 - x - y) / y);
        let linear = [
            3.240_454_2 * big_x - 1.537_138_5 - 0.498_531_4 * big_z,
            -0.969_266 * big_x + 1.876_010_8 + 0.041_556 * big_z,
            0.055_643_4 * big_x - 0.204_025_9 + 1.057_225_2 * big_z,
        ]
        .map(|part| part.max(0.0));
        let brightest = linear.iter().copied().fold(TINY, f64::max);
        Self::from_rgb(linear.map(|part| from_linear(part / brightest)))
    }

    fn to_rgb(self) -> [f64; 3] {
        let saturation = (self.saturation / 100.0).clamp(0.0, 1.0);
        let sixth = self.hue.rem_euclid(360.0) / 60.0;
        [5.0, 3.0, 1.0].map(|shift| {
            let place = (shift + sixth) % 6.0;
            1.0 - saturation * place.min(4.0 - place).clamp(0.0, 1.0)
        })
    }

    fn from_rgb([red, green, blue]: [f64; 3]) -> Self {
        let most = red.max(green).max(blue);
        let spread = most - red.min(green).min(blue);
        if spread < TINY {
            return Self {
                hue: 0.0,
                saturation: 0.0,
            };
        }
        let sixth = if most == red {
            (green - blue) / spread
        } else if most == green {
            2.0 + (blue - red) / spread
        } else {
            4.0 + (red - green) / spread
        };
        Self {
            hue: (sixth * 60.0).rem_euclid(360.0),
            saturation: spread / most * 100.0,
        }
    }
}

fn to_linear(part: f64) -> f64 {
    if part <= 0.040_45 {
        part / 12.92
    } else {
        ((part + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(part: f64) -> f64 {
    if part <= 0.003_130_8 {
        part * 12.92
    } else {
        1.055 * part.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Xy = Xy {
        x: 0.3127,
        y: 0.3290,
    };
    const OLD: Gamut = Gamut {
        red: Xy { x: 0.675, y: 0.322 },
        green: Xy { x: 0.409, y: 0.518 },
        blue: Xy { x: 0.167, y: 0.04 },
    };

    fn colour(hue: f64, saturation: f64) -> Colour {
        Colour { hue, saturation }
    }

    fn is_near(one: Xy, other: Xy) -> bool {
        (one.x - other.x).abs() < 0.002 && (one.y - other.y).abs() < 0.002
    }

    #[test]
    fn the_corners_of_srgb_are_where_the_standard_puts_them() {
        for (hue, x, y) in [(0.0, 0.64, 0.33), (120.0, 0.3, 0.6), (240.0, 0.15, 0.06)] {
            assert!(is_near(colour(hue, 100.0).to_xy(), Xy { x, y }), "{hue}");
        }
        assert!(is_near(colour(200.0, 0.0).to_xy(), WHITE));
    }

    #[test]
    fn a_colour_comes_back_as_it_was_picked() {
        for hue in (0..360).step_by(15).map(f64::from) {
            for saturation in [20.0, 60.0, 100.0] {
                let back = Colour::from_xy(colour(hue, saturation).to_xy());
                let turn = (back.hue - hue + 180.0).rem_euclid(360.0) - 180.0;
                assert!(turn.abs() < 0.5, "{hue} came back as {}", back.hue);
                assert!(
                    (back.saturation - saturation).abs() < 0.5,
                    "{hue} {saturation}"
                );
            }
        }
    }

    #[test]
    fn a_colour_in_reach_is_left_alone() {
        let warm = Xy { x: 0.45, y: 0.41 };
        assert!(is_near(OLD.fit(warm), warm));
        assert!(is_near(Gamut::WIDE.fit(WHITE), WHITE));
    }

    #[test]
    fn a_colour_out_of_reach_becomes_the_closest_one() {
        assert!(is_near(OLD.fit(colour(120.0, 100.0).to_xy()), OLD.green));
        let side = OLD.fit(Xy { x: 0.2, y: 0.3 });
        assert!(
            is_near(
                side,
                Xy {
                    x: 0.2785,
                    y: 0.2603
                }
            ),
            "{side:?}"
        );
        assert!(is_near(OLD.fit(Xy { x: 0.8, y: 0.2 }), OLD.red));
        let edge = OLD.fit(WHITE);
        assert!(is_near(edge, WHITE) && is_near(OLD.fit(edge), edge));
    }

    #[test]
    fn whites_are_counted_the_way_a_bridge_does() {
        assert_eq!(Kelvin(2700.0).to_mirek(), 370);
        assert_eq!(Kelvin(100.0).to_mirek(), 500);
        assert_eq!(Kelvin(20_000.0).to_mirek(), 153);
        assert!((Kelvin::from_mirek(250).0 - 4000.0).abs() < TINY);
    }
}
