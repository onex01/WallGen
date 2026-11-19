//! Палитры: именованные наборы цветов + построение 256-битной LUT-текстуры.

use anyhow::{Context, Result, bail};
use crate::recipe::PaletteSpec;

/// Именованная палитра: упорядоченные sRGB-стопы от «тени» к «свету».
pub struct Palette {
    pub name: &'static str,
    pub stops: &'static [u32],
}

const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    (r << 16) | (g << 8) | b
}

pub const PALETTES: &[Palette] = &[
    Palette {
        name: "monty",
        stops: &[rgb(0x00,0x1f,0x25), rgb(0x00,0x2f,0x3b), rgb(0x00,0x3d,0x4d), rgb(0x00,0x4f,0x72), rgb(0x08,0x5c,0x8f), rgb(0x1e,0x86,0xb8)],
    },
    Palette {
        name: "violet",
        stops: &[rgb(0x02,0x02,0x03), rgb(0x0e,0x0c,0x15), rgb(0x1e,0x18,0x3b), rgb(0x38,0x2c,0x67), rgb(0x5d,0x4a,0x97), rgb(0x8e,0x78,0xc4)],
    },
    Palette {
        name: "plum",
        stops: &[rgb(0x32,0x16,0x5f), rgb(0x49,0x23,0xa8), rgb(0x64,0x3a,0x5b), rgb(0x59,0x39,0x8c), rgb(0x68,0x4a,0xb5), rgb(0x9b,0x74,0x7d)],
    },
    Palette {
        name: "magenta",
        stops: &[rgb(0x2a,0x02,0x26), rgb(0xa3,0x02,0x8d), rgb(0xdb,0x0f,0x84), rgb(0xe1,0x2f,0x70), rgb(0xdb,0x64,0x71), rgb(0xdb,0xa9,0xbc)],
    },
    Palette {
        name: "sunset",
        stops: &[rgb(0x1a,0x06,0x12), rgb(0x4d,0x0f,0x2b), rgb(0x9e,0x26,0x2f), rgb(0xd8,0x4b,0x33), rgb(0xf0,0x8a,0x45), rgb(0xff,0xc9,0x92)],
    },
    Palette {
        name: "aurora",
        stops: &[rgb(0x26,0x11,0x49), rgb(0x2c,0x47,0x86), rgb(0x3c,0x6f,0xa8), rgb(0x4f,0x96,0xb4), rgb(0xb9,0x3f,0x86), rgb(0xc6,0xb4,0xc1)],
    },
    Palette {
        name: "bluepink",
        stops: &[rgb(0x3c,0x03,0x6b), rgb(0x06,0x33,0x8c), rgb(0x01,0x57,0xac), rgb(0x74,0x01,0x8f), rgb(0xb0,0x04,0x8f), rgb(0xeb,0x04,0x6d)],
    },
    Palette {
        name: "cyber",
        stops: &[rgb(0x08,0x04,0x1e), rgb(0x14,0x07,0x4e), rgb(0x0f,0x1f,0x99), rgb(0x20,0x3e,0xcc), rgb(0x52,0x0d,0x82), rgb(0xc8,0x60,0xe6)],
    },
    Palette {
        name: "mono",
        stops: &[rgb(0x00,0x00,0x00), rgb(0x0a,0x0a,0x0c), rgb(0x1c,0x1c,0x22), rgb(0x3a,0x3a,0x44), rgb(0x7a,0x7a,0x88), rgb(0xd8,0xd8,0xe0)],
    },
];

impl Palette {
    pub fn find(name: &str) -> Option<&'static Palette> {
        PALETTES.iter().find(|p| p.name == name)
    }

    pub fn names() -> Vec<&'static str> {
        PALETTES.iter().map(|p| p.name).collect()
    }

    /// 256 записей RGBA8, интерполяция в sRGB-пространстве.
    pub fn lut(&self, reverse: bool) -> Vec<u8> {
        let mut stops: Vec<[f32; 3]> = self
            .stops
            .iter()
            .map(|c| {
                [
                    ((c >> 16) & 0xff) as f32,
                    ((c >> 8) & 0xff) as f32,
                    (c & 0xff) as f32,
                ]
            })
            .collect();
        if reverse {
            stops.reverse();
        }

        let n = 256usize;
        let segs = stops.len().saturating_sub(1).max(1);
        let mut out = Vec::with_capacity(n * 4);
        for i in 0..n {
            let t = i as f32 / (n - 1) as f32;
            let pos = t * segs as f32;
            let seg = (pos.floor() as usize).min(segs - 1);
            let f = pos - seg as f32;
            let a = stops[seg];
            let b = stops[(seg + 1).min(stops.len() - 1)];
            for ch in 0..3 {
                out.push((a[ch] + (b[ch] - a[ch]) * f).round().clamp(0.0, 255.0) as u8);
            }
            out.push(255);
        }
        out
    }
}

/// Разобрать `#rrggbb`/`#rgb` в u32.
pub fn parse_hex(s: &str) -> Result<u32> {
    let h = s.trim().trim_start_matches('#');
    let expanded;
    let h = if h.len() == 3 {
        expanded = h.chars().flat_map(|c| [c, c]).collect::<String>();
        expanded.as_str()
    } else {
        h
    };
    if h.len() != 6 {
        bail!("неверный цвет `{s}`: ожидался #rrggbb");
    }
    u32::from_str_radix(h, 16).with_context(|| format!("неверный цвет `{s}`"))
}

/// Построить LUT по спецификации палитры.
pub fn lut_for(spec: &PaletteSpec, reverse: bool) -> Result<Vec<u8>> {
    match spec {
        PaletteSpec::Name(name) => {
            let p = Palette::find(name).with_context(|| {
                format!(
                    "нет палитры `{name}`; доступны: {}",
                    Palette::names().join(", ")
                )
            })?;
            Ok(p.lut(reverse))
        }
        PaletteSpec::Stops(stops) => {
            if stops.len() < 2 {
                bail!("палитра должна содержать минимум 2 цвета");
            }
            let codes = stops
                .iter()
                .map(|s| parse_hex(s))
                .collect::<Result<Vec<_>>>()?;
            let p = Palette {
                name: "custom",
                stops: Box::leak(codes.into_boxed_slice()),
            };
            Ok(p.lut(reverse))
        }
    }
}
