//! Desktop-only accents. The shared settings schema still stores a legacy palette index.
use std::{fs, io::ErrorKind, path::Path};

use anyhow::{Context, Result};
use gpui_kit::{Hsla, component::Colorize, rgb};
use serde_json::{Value, json};

pub const DEFAULT_ACCENT: u32 = 0xf77440;
const FILE: &str = "accents.json";

pub fn hex(value: u32) -> String {
    format!("#{value:06X}")
}

pub fn parse(text: &str) -> Option<u32> {
    let text = text.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Accents {
    pub light: u32,
    pub dark: u32,
}

impl Default for Accents {
    fn default() -> Self {
        Self {
            light: DEFAULT_ACCENT,
            dark: DEFAULT_ACCENT,
        }
    }
}

impl Accents {
    pub fn legacy(index: Option<u64>) -> Self {
        match index {
            Some(2) => Self {
                light: 0x007872,
                dark: 0x16cfbd,
            },
            Some(3) => Self {
                light: 0xb65500,
                dark: 0xffa81a,
            },
            _ => Self::default(),
        }
    }

    pub fn get(self, dark: bool) -> u32 {
        if dark { self.dark } else { self.light }
    }

    pub fn with(self, dark: bool, value: u32) -> Self {
        if dark {
            Self {
                dark: value,
                ..self
            }
        } else {
            Self {
                light: value,
                ..self
            }
        }
    }

    pub fn load(root: &Path, legacy: Self) -> Result<Self> {
        let bytes = match fs::read(root.join(FILE)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(legacy),
            Err(e) => return Err(e.into()),
        };
        let data: Value = serde_json::from_slice(&bytes)?;
        let read = |key: &str| {
            data[key]
                .as_str()
                .and_then(parse)
                .with_context(|| format!("{FILE} · {key}"))
        };
        Ok(Self {
            light: read("light")?,
            dark: read("dark")?,
        })
    }

    pub fn save(self, root: &Path) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer(
            &mut file,
            &json!({"light":hex(self.light),"dark":hex(self.dark)}),
        )?;
        file.persist(root.join(FILE))?;
        Ok(())
    }
}

fn luminance(color: Hsla) -> f32 {
    let linear = |n: f32| {
        if n <= 0.04045 {
            n / 12.92
        } else {
            ((n + 0.055) / 1.055).powf(2.4)
        }
    };
    let c = color.to_rgb();
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}

fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn ink(fill: Hsla) -> Hsla {
    let black = rgb(0).into();
    let white = rgb(0xffffff).into();
    if contrast(fill, black) >= contrast(fill, white) {
        black
    } else {
        white
    }
}

pub struct Palette {
    pub base: Hsla,
    pub on_base: Hsla,
    pub primary: Hsla,
    pub foreground: Hsla,
    pub hover: Hsla,
    pub active: Hsla,
    pub background: Hsla,
    pub sidebar: Hsla,
}

// Mixing with a neutral in Oklab preserves hue. Leave a small margin
// for rounding when the renderer converts to 8-bit channels.
pub fn readable(base: Hsla, sidebar: Hsla, dark: bool, tint: f32) -> Hsla {
    let target = rgb(if dark { 0xffffff } else { 0 }).into();
    for step in 0..50 {
        let text = if step == 0 {
            base
        } else {
            base.mix_oklab(target, 1. - step as f32 / 50.)
        };
        if contrast(text, sidebar.blend(text.opacity(tint))) >= 4.6 {
            return text;
        }
    }
    target
}

impl Palette {
    pub fn new(value: u32, dark: bool) -> Self {
        let background = rgb(if dark { 0x191921 } else { 0xfffefd }).into();
        let sidebar: Hsla = rgb(if dark { 0x22222d } else { 0xf5f5f9 }).into();
        let base: Hsla = rgb(value).into();
        let target = rgb(if dark { 0xffffff } else { 0 }).into();
        // Preserve the exact base for swatches and filled segments.
        let primary = readable(base, sidebar, dark, 0.20);
        let foreground = ink(primary);
        // Leave room for visibly different states even when the source is pure black or white.
        let direction = if contrast(primary.mix_oklab(foreground, 0.84), foreground) >= 4.5 {
            foreground
        } else {
            target
        };
        let state = |strength: f32| primary.mix_oklab(direction, 1. - strength);
        Self {
            base,
            on_base: ink(base),
            primary,
            foreground,
            hover: state(0.08),
            active: state(0.16),
            background,
            sidebar,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[gpui_kit::test]
    async fn status_text_is_readable_on_both_surfaces(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{AppContext, WindowOptions, component::ActiveTheme};
        cx.update(gpui_kit::init);
        let (handle, workspace) = cx
            .update(|c| {
                gpui_kit::open_window(WindowOptions::default(), c, |w, c| {
                    c.new(|c| crate::Workspace::new(None, w, c))
                })
            })
            .await
            .unwrap();
        cx.update_window(handle, |_, w, c| {
            workspace.update(c, |s, c| {
                for dark in [false, true] {
                    s.desk.settings["dark"] = dark.into();
                    s.apply_theme(w, c);
                    let t = c.theme();
                    for text in [t.warning, t.danger, t.success] {
                        for bg in [t.background, t.sidebar] {
                            let ratio = contrast(text, bg.blend(text.opacity(0.10)));
                            assert!(
                                ratio >= 4.5,
                                "{} on {} in dark={dark}: {ratio}",
                                text.to_hex(),
                                bg.to_hex()
                            );
                        }
                    }
                }
            })
        })
        .unwrap();
    }
    #[test]
    fn both_themes_use_the_brand_accent_for_default_and_unknown_settings() {
        for index in [None, Some(0), Some(1), Some(99)] {
            let colors = Accents::legacy(index);
            assert_eq!(hex(colors.light), "#F77440");
            assert_eq!(hex(colors.dark), "#F77440");
        }
    }

    #[test]
    fn independent_accents_survive_restart_and_single_theme_reset() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let old = Accents::legacy(Some(2));
        assert_eq!(
            Accents::load(root, old).unwrap(),
            Accents {
                light: 0x007872,
                dark: 0x16cfbd
            }
        );
        assert!(!root.join(FILE).exists());
        let next = old.with(true, 0x01020a).with(false, DEFAULT_ACCENT);
        next.save(root).unwrap();
        assert_eq!(Accents::load(root, old).unwrap(), next);
        next.with(true, DEFAULT_ACCENT).save(root).unwrap();
        assert_eq!(Accents::load(root, old).unwrap(), Accents::default());
        fs::write(root.join(FILE), r##"{"light":"#BBBBBB","dark":"oops"}"##).unwrap();
        assert!(Accents::load(root, old).is_err());
    }

    #[test]
    fn only_opaque_six_digit_hex_is_accepted() {
        assert_eq!(parse(" #0aBcDe "), Some(0x0abcde));
        assert_eq!(parse("000000"), Some(0));
        for s in [
            "#abc",
            "#ffffffff",
            "12345",
            "##000000",
            "00000g",
            "+00000",
            "",
        ] {
            assert_eq!(parse(s), None)
        }
    }

    #[test]
    fn contrast_and_interaction_states_hold_across_both_themes() {
        for dark in [false, true] {
            for n in (0..=0xffffff).step_by(25171).chain([
                DEFAULT_ACCENT,
                0xffffff,
                0x777777,
                0xffff00,
                0x191921,
            ]) {
                let p = Palette::new(n, dark);
                assert!(contrast(p.base, p.on_base) >= 4.5);
                for fill in [p.primary, p.hover, p.active] {
                    assert!(contrast(fill, p.foreground) >= 4.5, "{n:06x} {dark}");
                }
                assert!(contrast(p.primary, p.sidebar.blend(p.primary.opacity(0.20))) >= 4.5);
                assert_ne!(p.primary.to_hex(), p.hover.to_hex());
                assert_ne!(p.active.to_hex(), p.hover.to_hex());
            }
        }
    }
}
