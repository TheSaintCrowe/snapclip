use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SampledColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
}

pub fn format_hex(r: u8, g: u8, b: u8) -> String {
    format!("#{:02X}{:02X}{:02X}", r, g, b)
}

pub fn format_rgb(r: u8, g: u8, b: u8) -> String {
    format!("rgb({}, {}, {})", r, g, b)
}

pub fn format_hsl(r: u8, g: u8, b: u8) -> String {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let l = (max + min) / 2.0;

    let (h, s) = if delta.abs() < 1e-9 {
        (0.0, 0.0)
    } else {
        let s = delta / (1.0 - (2.0 * l - 1.0).abs());
        let raw_h = if (max - rf).abs() < 1e-9 {
            ((gf - bf) / delta) % 6.0
        } else if (max - gf).abs() < 1e-9 {
            (bf - rf) / delta + 2.0
        } else {
            (rf - gf) / delta + 4.0
        };
        let mut deg = raw_h * 60.0;
        if deg < 0.0 {
            deg += 360.0;
        }
        (deg, s)
    };

    format!(
        "hsl({}, {}%, {}%)",
        h.round() as u32 % 360,
        (s * 100.0).round() as u32,
        (l * 100.0).round() as u32
    )
}

pub fn sample_color_info(r: u8, g: u8, b: u8) -> SampledColor {
    SampledColor { r, g, b, hex: format_hex(r, g, b), rgb: format_rgb(r, g, b), hsl: format_hsl(r, g, b) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorFormat {
    Hex,
    Rgb,
    Hsl,
}

impl ColorFormat {
    pub fn next(self) -> Self {
        match self {
            ColorFormat::Hex => ColorFormat::Rgb,
            ColorFormat::Rgb => ColorFormat::Hsl,
            ColorFormat::Hsl => ColorFormat::Hex,
        }
    }

    pub fn write(self, r: u8, g: u8, b: u8) -> String {
        match self {
            ColorFormat::Hex => format_hex(r, g, b),
            ColorFormat::Rgb => format_rgb(r, g, b),
            ColorFormat::Hsl => format_hsl(r, g, b),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_formatters_produce_exact_hex_rgb_hsl() {
        assert_eq!(format_hex(0, 0, 0), "#000000");
        assert_eq!(format_rgb(0, 0, 0), "rgb(0, 0, 0)");
        assert_eq!(format_hsl(0, 0, 0), "hsl(0, 0%, 0%)");

        assert_eq!(format_hex(255, 255, 255), "#FFFFFF");
        assert_eq!(format_hsl(255, 255, 255), "hsl(0, 0%, 100%)");

        assert_eq!(format_hex(255, 0, 0), "#FF0000");
        assert_eq!(format_hsl(255, 0, 0), "hsl(0, 100%, 50%)");

        assert_eq!(format_hex(56, 189, 248), "#38BDF8");
        assert_eq!(format_rgb(56, 189, 248), "rgb(56, 189, 248)");
        assert_eq!(format_hsl(56, 189, 248), "hsl(198, 93%, 60%)");

        let info = sample_color_info(226, 232, 240);
        assert_eq!(info.hex, "#E2E8F0");
        assert_eq!(info.rgb, "rgb(226, 232, 240)");
        assert_eq!(info.hsl, "hsl(214, 32%, 91%)");
    }
}
