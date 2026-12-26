/// An sRGB color with channels and alpha in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

fn linear(channel: f64) -> f64 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn gamma(channel: f64) -> f64 {
    let value = if channel <= 0.003_130_8 {
        channel * 12.92
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    };
    value.clamp(0.0, 1.0)
}

fn byte(channel: f64) -> u8 {
    (channel * 255.0).round() as u8
}

fn from_hex(digits: &str) -> Option<Color> {
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let long: String = match digits.len() {
        3 | 4 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => digits.to_string(),
        _ => return None,
    };
    let channel =
        |at: usize| Some(f64::from(u8::from_str_radix(long.get(at..at + 2)?, 16).ok()?) / 255.0);
    Some(Color {
        r: channel(0)?,
        g: channel(2)?,
        b: channel(4)?,
        a: channel(6).unwrap_or(1.0),
    })
}

/// Arguments of `name(a, b, c / d)`, each with whether it was written as a percentage.
fn arguments(text: &str, name: &str) -> Option<Vec<(f64, bool)>> {
    let body = text.strip_prefix(name)?;
    let body = body.strip_prefix('a').unwrap_or(body).trim_start();
    let body = body.strip_prefix('(')?.strip_suffix(')')?;
    let values: Option<Vec<(f64, bool)>> = body
        .split([',', ' ', '/'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let number = part.trim_end_matches(['%', 'g', 'e', 'd']);
            let value: f64 = number.parse().ok().filter(|v: &f64| v.is_finite())?;
            Some((value, part.ends_with('%')))
        })
        .collect();
    values.filter(|v| (3..=4).contains(&v.len()))
}

fn alpha(values: &[(f64, bool)]) -> f64 {
    values.get(3).map_or(1.0, |&(v, percent)| {
        if percent { v / 100.0 } else { v }.clamp(0.0, 1.0)
    })
}

impl Color {
    pub fn parse(text: &str) -> Option<Color> {
        let text = text.trim().to_ascii_lowercase();
        if let Some(digits) = text.strip_prefix('#') {
            return from_hex(digits);
        }
        if let Some(v) = arguments(&text, "rgb") {
            let channel = |(v, percent): (f64, bool)| {
                (v / if percent { 100.0 } else { 255.0 }).clamp(0.0, 1.0)
            };
            return Some(Color {
                r: channel(v[0]),
                g: channel(v[1]),
                b: channel(v[2]),
                a: alpha(&v),
            });
        }
        if let Some(v) = arguments(&text, "hsl") {
            let (h, s, l) = (
                v[0].0.rem_euclid(360.0),
                (v[1].0 / 100.0).clamp(0.0, 1.0),
                (v[2].0 / 100.0).clamp(0.0, 1.0),
            );
            let channel = |n: f64| {
                let k = (n + h / 30.0) % 12.0;
                l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
            };
            return Some(Color {
                r: channel(0.0),
                g: channel(8.0),
                b: channel(4.0),
                a: alpha(&v),
            });
        }
        let v = arguments(&text, "oklch")?;
        let lightness = if v[0].1 { v[0].0 / 100.0 } else { v[0].0 };
        let (sin, cos) = v[2].0.to_radians().sin_cos();
        let (a, b) = (v[1].0 * cos, v[1].0 * sin);
        let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
        let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
        let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
        Some(Color {
            r: gamma(4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s),
            g: gamma(-1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s),
            b: gamma(-0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s),
            a: alpha(&v),
        })
    }

    pub fn rgba_bytes(self) -> [u8; 4] {
        [byte(self.r), byte(self.g), byte(self.b), byte(self.a)]
    }

    pub fn hex(self) -> String {
        let [r, g, b, a] = self.rgba_bytes();
        if a == 255 {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
        }
    }

    fn oklab(self) -> (f64, f64, f64) {
        let (r, g, b) = (linear(self.r), linear(self.g), linear(self.b));
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        (
            0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
            1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
            0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
        )
    }

    /// Hue in degrees, with the channel maximum and the chroma.
    fn hue(self) -> (f64, f64, f64) {
        let max = self.r.max(self.g).max(self.b);
        let delta = max - self.r.min(self.g).min(self.b);
        let hue = if delta == 0.0 {
            0.0
        } else if max == self.r {
            ((self.g - self.b) / delta).rem_euclid(6.0)
        } else if max == self.g {
            (self.b - self.r) / delta + 2.0
        } else {
            (self.r - self.g) / delta + 4.0
        };
        (hue * 60.0, max, delta)
    }

    /// Every notation shown to the user, as (name, value).
    pub fn formats(self) -> Vec<(&'static str, String)> {
        let [r, g, b, _] = self.rgba_bytes();
        let a = (self.a * 100.0).round() / 100.0;
        let opaque = self.rgba_bytes()[3] == 255;
        let slash = if opaque {
            String::new()
        } else {
            format!(" / {a}")
        };
        let (hue, max, delta) = self.hue();
        let lightness = max - delta / 2.0;
        let saturation = if delta == 0.0 {
            0.0
        } else {
            delta / (1.0 - (2.0 * lightness - 1.0).abs())
        };
        let value_saturation = if max == 0.0 { 0.0 } else { delta / max };
        let (lab_l, lab_a, lab_b) = self.oklab();
        let chroma = lab_a.hypot(lab_b);
        let lab_hue = if chroma < 0.0001 {
            0.0
        } else {
            lab_b.atan2(lab_a).to_degrees().rem_euclid(360.0)
        };
        let key = 1.0 - max;
        let ink = |channel: f64| {
            if max == 0.0 {
                0.0
            } else {
                (max - channel) / max * 100.0
            }
        };
        let pc = |v: f64| (v * 100.0).round();
        let lin = |v: f64| format!("{:.3}", linear(v));
        vec![
            ("HEX", self.hex()),
            (
                "RGB",
                if opaque {
                    format!("rgb({r}, {g}, {b})")
                } else {
                    format!("rgba({r}, {g}, {b}, {a})")
                },
            ),
            (
                "HSL",
                format!(
                    "hsl({:.0} {}% {}%{slash})",
                    hue,
                    pc(saturation),
                    pc(lightness)
                ),
            ),
            (
                "HSV",
                format!("hsv({:.0} {}% {}%)", hue, pc(value_saturation), pc(max)),
            ),
            (
                "OKLCH",
                format!(
                    "oklch({:.1}% {:.3} {:.1}{slash})",
                    lab_l * 100.0,
                    chroma,
                    lab_hue
                ),
            ),
            (
                "OKLAB",
                format!(
                    "oklab({:.1}% {:.3} {:.3}{slash})",
                    lab_l * 100.0,
                    lab_a,
                    lab_b
                ),
            ),
            (
                "CMYK",
                format!(
                    "cmyk({:.0}%, {:.0}%, {:.0}%, {}%)",
                    ink(self.r),
                    ink(self.g),
                    ink(self.b),
                    pc(key)
                ),
            ),
            (
                "Linear RGB",
                format!(
                    "color(srgb-linear {} {} {}{slash})",
                    lin(self.r),
                    lin(self.g),
                    lin(self.b)
                ),
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(color: Color, name: &str) -> String {
        color
            .formats()
            .into_iter()
            .find(|(n, _)| *n == name)
            .unwrap()
            .1
    }

    #[test]
    fn converts_pure_red() {
        let red = Color::parse("#f00").unwrap();
        assert_eq!(value(red, "RGB"), "rgb(255, 0, 0)");
        assert_eq!(value(red, "HSL"), "hsl(0 100% 50%)");
        assert_eq!(value(red, "OKLCH"), "oklch(62.8% 0.258 29.2)");
        assert_eq!(value(red, "CMYK"), "cmyk(0%, 100%, 100%, 0%)");
    }

    #[test]
    fn reads_every_input_notation() {
        let hex = Color::parse("#FF6363").unwrap().hex();
        for text in [
            "rgb(255, 99, 99)",
            "hsl(0 100% 69.4%)",
            &value(Color::parse("#ff6363").unwrap(), "OKLCH"),
        ] {
            assert_eq!(Color::parse(text).unwrap().hex(), hex, "{text}");
        }
        assert_eq!(Color::parse("#ff000080").unwrap().hex(), "#FF000080");
    }

    #[test]
    fn rejects_what_is_not_a_color() {
        for text in ["#12", "#ggg", "#ábc", "rgb(1,2)", "red", "ff0000"] {
            assert_eq!(Color::parse(text), None, "{text}");
        }
    }
}
