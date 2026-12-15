//! Windows 11 Task Manager's palette, typography settings and motion helpers.
//!
//! A light shell around white pages, one accent color for emphasis and a
//! heat wash for the resource columns. Dark mode keeps the same structure
//! with its own ramp. The accent is the user's choice among `THEME_COLORS`;
//! selection and heat are mixed from it so every page follows the same color.

use std::rc::Rc;

use nsh_core::EllipsizeMode;
use nsh_core::element::StyleRefinement;
use nsh_core::prelude::*;

/// The colors one frame draws with.
#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub shell: Hsla,
    pub page: Hsla,
    pub card: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub subtle: Hsla,
    pub hover: Hsla,
    pub selected: Hsla,
    pub accent: Hsla,
    pub accent_text: Hsla,
    pub heat: Hsla,
    pub rail_active: Hsla,
    pub danger: Hsla,
}

fn col(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn light() -> Palette {
    Palette {
        dark: false,
        shell: col(0xF3F3F3),
        page: col(0xFFFFFF),
        card: col(0xFBFBFB),
        border: col(0xE3E3E3),
        text: col(0x1A1A1A),
        muted: col(0x5F5F5F),
        subtle: col(0xF7F7F7),
        hover: col(0xF2F2F2),
        selected: col(0xE5F3FC),
        accent: col(0x0067C0),
        accent_text: col(0xFFFFFF),
        heat: col(0xD8F0FE),
        rail_active: col(0x0067C0),
        danger: col(0xC42B1C),
    }
}

fn dark_palette() -> Palette {
    Palette {
        dark: true,
        shell: col(0x202020),
        page: col(0x272727),
        card: col(0x2E2E2E),
        border: col(0x3C3C3C),
        text: col(0xFFFFFF),
        muted: col(0xB4B4B4),
        subtle: col(0x2D2D2D),
        hover: col(0x333333),
        selected: col(0x17364A),
        accent: col(0x4CC2FF),
        accent_text: col(0x00243F),
        heat: col(0x0E3B58),
        rail_active: col(0x4CC2FF),
        danger: col(0xFF99A4),
    }
}

/* ------------------------------------------------------------ theme colors */

/// The accents Settings offers, default first.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ThemeColor {
    #[default]
    Orange,
    Blue,
    Teal,
    Green,
    Purple,
    Pink,
    Red,
}

#[derive(Clone, Copy)]
pub struct ThemeColorOption {
    pub id: ThemeColor,
    pub name: &'static str,
    pub slug: &'static str,
    /// The accent in the light appearance.
    pub light: u32,
    /// The accent in the dark appearance.
    pub dark: u32,
}

pub const THEME_COLORS: [ThemeColorOption; 7] = [
    ThemeColorOption {
        id: ThemeColor::Orange,
        name: "Orange",
        slug: "orange",
        light: 0xCA5010,
        dark: 0xFFA364,
    },
    ThemeColorOption {
        id: ThemeColor::Blue,
        name: "Blue",
        slug: "blue",
        light: 0x0067C0,
        dark: 0x4CC2FF,
    },
    ThemeColorOption {
        id: ThemeColor::Teal,
        name: "Teal",
        slug: "teal",
        light: 0x038387,
        dark: 0x4ED6D6,
    },
    ThemeColorOption {
        id: ThemeColor::Green,
        name: "Green",
        slug: "green",
        light: 0x107C10,
        dark: 0x6CCB5F,
    },
    ThemeColorOption {
        id: ThemeColor::Purple,
        name: "Purple",
        slug: "purple",
        light: 0x8764B8,
        dark: 0xC3A6F0,
    },
    ThemeColorOption {
        id: ThemeColor::Pink,
        name: "Pink",
        slug: "pink",
        light: 0xC239B3,
        dark: 0xEE9BE6,
    },
    ThemeColorOption {
        id: ThemeColor::Red,
        name: "Red",
        slug: "red",
        light: 0xC42B1C,
        dark: 0xFF8B84,
    },
];

pub fn is_theme_color(id: &str) -> Option<ThemeColor> {
    THEME_COLORS
        .iter()
        .find(|option| option.slug == id)
        .map(|option| option.id)
}

/// The accent the window draws with; Settings owns and persists it.
pub fn theme_color() -> Signal<ThemeColor> {
    global::<ThemeColor>()
}

pub fn set_theme_color(color: ThemeColor) {
    theme_color().set(color);
}

/* ---------------------------------------------------------------- motion */

#[derive(Clone, Copy)]
struct Animations(bool);

impl Default for Animations {
    fn default() -> Self {
        Self(true)
    }
}

/// Whether hover, state changes and movement animate; Settings owns it.
pub fn animations_enabled() -> bool {
    global::<Animations>().get().0
}

pub fn set_animations(enabled: bool) {
    global::<Animations>().set(Animations(enabled));
}

fn animated() -> bool {
    animations_enabled() && !reduce_motion()
}

/// Eases `s`'s colour, opacity and border changes (or every animated
/// property) over `ms`, unless animations are off or the system asks for
/// reduced motion.
pub fn transition_style(s: StyleRefinement, ms: f32, colors_only: bool) -> StyleRefinement {
    if !animated() {
        return s;
    }
    let s = if colors_only {
        s.transition_colors()
    } else {
        s.transition_all()
    };
    s.duration(ms).ease_out()
}

/// Shared transition helpers for interactive views.
pub trait MotionStyle: Styled + Sized {
    /// Every animated property eases when it changes.
    fn motion(self, ms: f32) -> Self {
        self.style_with(move |s| transition_style(s, ms, false))
    }

    /// Background, border, colour and opacity only, for cells whose width
    /// must follow a drag directly.
    fn motion_colors(self, ms: f32) -> Self {
        self.style_with(move |s| transition_style(s, ms, true))
    }
}

impl<T: Styled> MotionStyle for T {}

/* ------------------------------------------------------------ typography */

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FontWidth {
    Narrow,
    #[default]
    Standard,
    Wide,
}

impl FontWidth {
    pub const ALL: [FontWidth; 3] = [FontWidth::Narrow, FontWidth::Standard, FontWidth::Wide];

    pub fn slug(self) -> &'static str {
        match self {
            FontWidth::Narrow => "narrow",
            FontWidth::Standard => "standard",
            FontWidth::Wide => "wide",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FontWidth::Narrow => "Narrow",
            FontWidth::Standard => "Standard",
            FontWidth::Wide => "Wide",
        }
    }

    pub fn spacing(self) -> f32 {
        match self {
            FontWidth::Narrow => -0.4,
            FontWidth::Standard => 0.0,
            FontWidth::Wide => 0.6,
        }
    }

    pub fn from_slug(slug: &str) -> Option<FontWidth> {
        FontWidth::ALL.into_iter().find(|w| w.slug() == slug)
    }
}

/// Base body size in points the app was designed at.
pub const FONT_BASE: f32 = 13.0;
pub const FONT_MIN: f32 = 9.0;
pub const FONT_MAX: f32 = 28.0;

/// The weights Settings offers as the regular body weight.
pub const FONT_WEIGHTS: [u16; 4] = [300, 400, 500, 600];

pub fn font_weight_label(weight: u16) -> &'static str {
    match weight {
        300 => "Light (300)",
        400 => "Regular (400)",
        500 => "Medium (500)",
        _ => "Semibold (600)",
    }
}

pub fn is_font_weight(value: u16) -> bool {
    FONT_WEIGHTS.contains(&value)
}

pub fn clamp_font_size(value: f32) -> f32 {
    if value.is_finite() {
        value.round().clamp(FONT_MIN, FONT_MAX)
    } else {
        FONT_BASE
    }
}

#[derive(Clone, PartialEq, Default)]
struct FontFamilySetting(String);

#[derive(Clone, Copy, PartialEq)]
struct FontSizeSetting(f32);

impl Default for FontSizeSetting {
    fn default() -> Self {
        Self(FONT_BASE)
    }
}

#[derive(Clone, Copy, PartialEq)]
struct FontWeightSetting(u16);

impl Default for FontWeightSetting {
    fn default() -> Self {
        Self(400)
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
struct FontWidthSetting(FontWidth);

/// `""` follows the app's own Segoe UI Variable; otherwise a system family.
pub fn font_family() -> String {
    global::<FontFamilySetting>().get().0
}

pub fn set_font_family(family: &str) {
    global::<FontFamilySetting>().set(FontFamilySetting(family.trim().to_owned()));
}

/// The base body size in points (FONT_MIN..FONT_MAX); every text scales with it.
pub fn font_size() -> f32 {
    global::<FontSizeSetting>().get().0
}

pub fn set_font_size(size: f32) {
    global::<FontSizeSetting>().set(FontSizeSetting(clamp_font_size(size)));
}

/// The regular body weight; headings and emphasis keep their own weights.
pub fn font_weight() -> u16 {
    global::<FontWeightSetting>().get().0
}

pub fn set_font_weight(weight: u16) {
    global::<FontWeightSetting>().set(FontWeightSetting(if is_font_weight(weight) {
        weight
    } else {
        400
    }));
}

/// Letter spacing: narrow, standard or wide.
pub fn font_width() -> FontWidth {
    global::<FontWidthSetting>().get().0
}

pub fn set_font_width(width: FontWidth) {
    global::<FontWidthSetting>().set(FontWidthSetting(width));
}

/// The regular body weight the user chose.
pub fn body_weight() -> FontWeight {
    FontWeight(font_weight())
}

/// A designed point size scaled by the user's font-size setting.
pub fn fs(size: f32) -> f32 {
    ((size * font_size() / FONT_BASE) * 10.0).round() / 10.0
}

/// The family every text draws in: the chosen system family, or `None` for
/// the app's own Segoe UI Variable.
pub fn ui_font() -> Option<String> {
    let family = font_family();
    if family.is_empty() {
        None
    } else {
        Some(family)
    }
}

/// The family the app mark draws in, following the chosen interface font.
pub fn display_font() -> String {
    let family = font_family();
    if family.is_empty() {
        FONT_DISPLAY.to_owned()
    } else {
        family
    }
}

/// Letter spacing in points for the current font-width setting.
pub fn tracking() -> f32 {
    font_width().spacing()
}

pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";
pub const FONT_ICON: &str = "Segoe Fluent Icons";

/// Mixes `color` into `base` by `amount` (0..1) in sRGB, for selection,
/// heat and the accent's foreground. `nsh_core::Hsla::mix` weights `self`,
/// not `other`, so it is not used here.
pub fn wash(base: Hsla, color: Hsla, amount: f32) -> Hsla {
    let amount = amount.clamp(0.0, 1.0);
    let a: Rgba = base.into();
    let b: Rgba = color.into();
    let lerp = |x: f32, y: f32| (x + (y - x) * amount).clamp(0.0, 1.0);
    Rgba {
        r: lerp(a.r, b.r),
        g: lerp(a.g, b.g),
        b: lerp(a.b, b.b),
        a: a.a,
    }
    .into()
}

fn palette(option: ThemeColorOption, dark: bool) -> Palette {
    let base = if dark { dark_palette() } else { light() };
    let accent = col(if dark { option.dark } else { option.light });
    let accent_text = if dark {
        wash(col(0x000000), accent, 0.12)
    } else {
        col(0xFFFFFF)
    };
    Palette {
        dark,
        accent,
        accent_text,
        rail_active: accent,
        selected: wash(base.page, accent, if dark { 0.22 } else { 0.1 }),
        heat: wash(base.page, accent, if dark { 0.3 } else { 0.18 }),
        ..base
    }
}

/// The palette the current appearance and accent draw with (reactive).
pub fn ui() -> Palette {
    let option = THEME_COLORS
        .iter()
        .find(|option| option.id == theme_color().get())
        .copied()
        .unwrap_or(THEME_COLORS[0]);
    palette(option, dark())
}

/* ----------------------------------------------------------- text helpers */

/// How a text's weight follows the user's body-weight setting, or a fixed weight.
#[derive(Clone)]
pub enum Weight {
    Body,
    Fixed(u16),
    Dynamic(Rc<dyn Fn() -> u16>),
}

/// Applies the app's typography to a style refinement: scaled size,
/// tracking, chosen family, weight and palette color.
pub fn apply_text_style(
    s: StyleRefinement,
    size: f32,
    weight: &Weight,
    color: impl Fn(&Palette) -> Hsla,
) -> StyleRefinement {
    let mut s = s
        .text_size(px(fs(size)))
        .letter_spacing(px(tracking()))
        .text_color(color(&ui()));
    if let Some(family) = ui_font() {
        s = s.font_family(SharedString::from(family));
    }
    let weight = match weight {
        Weight::Body => body_weight().0,
        Weight::Fixed(w) => *w,
        Weight::Dynamic(f) => f(),
    };
    s.font_weight(FontWeight(weight))
}

/// The app's base text: scaled size, tracking, chosen family, body weight
/// and the palette color the closure names. Everything in it is reactive.
pub fn ui_text(
    content: impl IntoReactive<SharedString>,
    size: f32,
    weight: Weight,
    color: impl Fn(&Palette) -> Hsla + 'static,
) -> Text {
    text(content).style_with(move |s| apply_text_style(s, size, &weight, &color))
}

/// Truncation for table cells and detail values: one line, ellipsis, can
/// shrink inside its column.
pub trait Ellipsis: Sized {
    fn ellipsis(self) -> Self;
}

impl Ellipsis for Text {
    fn ellipsis(self) -> Self {
        self.number_of_lines(1)
            .text_overflow(EllipsizeMode::Tail)
            .flex_shrink(1.0)
            .min_w(px(0.0))
    }
}
