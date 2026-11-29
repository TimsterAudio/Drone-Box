//! Colours and type from the Drone Box panel (see docs/DESIGN.md).

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Panel themes. Saved by name: add new ones at the end, and never rename one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PanelKind {
    #[default]
    Black,
    Silver,
    Walnut,
    Midnight,
    Ember,
    Ivory,
    Bronze,
}

impl PanelKind {
    pub const ALL: [PanelKind; 7] = [
        PanelKind::Black,
        PanelKind::Silver,
        PanelKind::Walnut,
        PanelKind::Midnight,
        PanelKind::Ember,
        PanelKind::Ivory,
        PanelKind::Bronze,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PanelKind::Black => "Black",
            PanelKind::Silver => "Silver",
            PanelKind::Walnut => "Walnut",
            PanelKind::Midnight => "Midnight",
            PanelKind::Ember => "Ember",
            PanelKind::Ivory => "Ivory",
            PanelKind::Bronze => "Bronze",
        }
    }

    /// A few words for the display when the theme is picked.
    pub fn blurb(self) -> &'static str {
        match self {
            PanelKind::Black => "Black panel",
            PanelKind::Silver => "Brushed silver",
            PanelKind::Walnut => "Wood and black",
            PanelKind::Midnight => "Blue-black",
            PanelKind::Ember => "Charcoal, orange",
            PanelKind::Ivory => "White, orange",
            PanelKind::Bronze => "Bronze, cream",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum KnobStyle {
    /// The knob top is tinted with its family colour.
    #[default]
    Colour,
    /// The knob stays black; the pointer and ticks take the colour.
    Pointer,
}

/// The panel's finish.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Plain,
    /// Fine vertical lines, like brushed metal.
    Brushed,
}

/// The five key colours, by role (see docs/DESIGN.md, "Key colours").
#[derive(Clone, Copy)]
pub struct Keys {
    /// Play / Stop.
    pub red: KeyColour,
    /// Mute, filter type.
    pub orange: KeyColour,
    /// Solo, LFO destination, Random.
    pub yellow: KeyColour,
    /// LFO wave, noise colour, Save, Export, Import.
    pub cream: KeyColour,
    /// Delete and the switches.
    pub grey: KeyColour,
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub kind: PanelKind,
    pub page: Color32,
    pub panel: Color32,
    pub legend: Color32,
    pub legend_dim: Color32,
    pub frame: Color32,
    pub tick: Color32,
    pub knobs: KnobStyle,
    pub finish: Finish,
    /// Wooden end cheeks, in this wood colour.
    pub cheeks: Option<Color32>,
    pub stripe: [Color32; 4],
    pub keys: Keys,
    /// The knurled skirt's two alternating colours.
    pub skirt: [Color32; 2],
    /// A plain knob cap: highlight, middle, shadow.
    pub cap: [Color32; 3],
    /// Knob pointers and fader lines when they carry no family colour.
    pub pointer: Color32,
    pub fam_pitch: Color32,
    pub fam_tone: Color32,
    pub fam_mod: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// A key colour from its face colour: lit top edge, darker bottom edge and shadow.
pub fn key_colour(face: Color32) -> KeyColour {
    KeyColour {
        face,
        hi: lerp_colour(face, Color32::WHITE, 0.22),
        lo: lerp_colour(face, Color32::BLACK, 0.16),
        shadow: lerp_colour(face, Color32::BLACK, 0.6),
    }
}

const JUPITER_KEYS: Keys = Keys {
    red: K_RED,
    orange: K_ORANGE,
    yellow: K_YELLOW,
    cream: K_CREAM,
    grey: K_GREY,
};
const BLACK_SKIRT: [Color32; 2] = [rgb(6, 6, 6), rgb(0x2c, 0x2c, 0x2c)];
const BLACK_CAP: [Color32; 3] = [rgb(0x5a, 0x5a, 0x5a), rgb(0x2a, 0x2a, 0x2a), rgb(0x13, 0x13, 0x13)];
const WHITE_LINE: Color32 = rgb(0xf4, 0xf0, 0xe6);

impl Theme {
    pub fn new(kind: PanelKind, knobs: KnobStyle) -> Self {
        // The Jupiter look (Black) is the base; the others change what makes them themselves.
        let base = Theme {
            kind,
            page: rgb(0x0a, 0x0a, 0x0a),
            panel: rgb(0x17, 0x17, 0x17),
            legend: rgb(0xec, 0xe8, 0xdd),
            legend_dim: rgb(0x8e, 0x8a, 0x81),
            frame: Color32::from_rgba_unmultiplied(0xec, 0xe8, 0xdd, 77),
            tick: rgb(0x7c, 0x78, 0x6f),
            knobs,
            finish: Finish::Plain,
            cheeks: None,
            stripe: STRIPE,
            keys: JUPITER_KEYS,
            skirt: BLACK_SKIRT,
            cap: BLACK_CAP,
            pointer: WHITE_LINE,
            fam_pitch: FAM_PITCH,
            fam_tone: FAM_TONE,
            fam_mod: FAM_MOD,
        };
        // Light panels: dark legends and frames.
        let light = |panel: Color32, page: Color32, legend: Color32| Theme {
            page,
            panel,
            legend,
            legend_dim: lerp_colour(legend, panel, 0.45),
            frame: Color32::from_rgba_unmultiplied(legend.r(), legend.g(), legend.b(), 107),
            tick: lerp_colour(legend, panel, 0.3),
            ..base
        };
        match kind {
            PanelKind::Black => base,
            PanelKind::Silver => Theme {
                finish: Finish::Brushed,
                ..light(rgb(0xd5, 0xd2, 0xca), rgb(0x8f, 0x8c, 0x86), rgb(0x1b, 0x1a, 0x18))
            },
            // A '70s monosynth: black panel between walnut cheeks, white legends, metal-skirted knobs and
            // orange, blue and white rockers.
            PanelKind::Walnut => Theme {
                page: rgb(0x0c, 0x0a, 0x08),
                panel: rgb(0x1a, 0x19, 0x18),
                legend: rgb(0xf2, 0xf0, 0xea),
                legend_dim: rgb(0x96, 0x93, 0x8c),
                cheeks: Some(rgb(0x5b, 0x37, 0x1f)),
                stripe: [
                    rgb(0x8d, 0x8d, 0x8a),
                    rgb(0xb4, 0xb3, 0xae),
                    rgb(0xd2, 0xd0, 0xca),
                    rgb(0xa2, 0xa1, 0x9c),
                ],
                keys: Keys {
                    red: key_colour(rgb(0xd2, 0x3f, 0x2c)),
                    orange: key_colour(rgb(0xe9, 0x74, 0x2a)),
                    yellow: key_colour(rgb(0x3a, 0x73, 0xb8)),
                    cream: key_colour(rgb(0xee, 0xec, 0xe4)),
                    grey: K_GREY,
                },
                skirt: [rgb(0x7c, 0x7c, 0x7a), rgb(0xb8, 0xb7, 0xb2)],
                ..base
            },
            // An '80s polysynth: blue-black panel, silver-blue legends, blue accents.
            PanelKind::Midnight => Theme {
                page: rgb(0x07, 0x08, 0x0c),
                panel: rgb(0x15, 0x18, 0x20),
                legend: rgb(0xdc, 0xe3, 0xee),
                legend_dim: rgb(0x85, 0x8f, 0xa0),
                frame: Color32::from_rgba_unmultiplied(0xa8, 0xbc, 0xdc, 80),
                tick: rgb(0x6d, 0x78, 0x8c),
                stripe: [
                    rgb(0x1d, 0x3c, 0x78),
                    rgb(0x2e, 0x5e, 0xab),
                    rgb(0x5d, 0x8f, 0xd2),
                    rgb(0xbf, 0xcd, 0xe2),
                ],
                keys: Keys {
                    red: K_RED,
                    orange: key_colour(rgb(0x3d, 0x72, 0xc0)),
                    yellow: key_colour(rgb(0x8f, 0xb4, 0xe6)),
                    cream: key_colour(rgb(0xdd, 0xe2, 0xea)),
                    grey: key_colour(rgb(0x3f, 0x44, 0x50)),
                },
                ..base
            },
            // Charcoal and orange, like a late-'70s Japanese poly or a patchable mono.
            PanelKind::Ember => Theme {
                page: rgb(0x0b, 0x0a, 0x09),
                panel: rgb(0x22, 0x21, 0x1f),
                legend: rgb(0xf1, 0xee, 0xe6),
                legend_dim: rgb(0x99, 0x94, 0x8b),
                frame: Color32::from_rgba_unmultiplied(0xf0, 0x86, 0x2e, 90),
                stripe: [
                    rgb(0xb8, 0x3c, 0x16),
                    rgb(0xe3, 0x67, 0x1c),
                    rgb(0xf2, 0x9b, 0x35),
                    rgb(0x3b, 0x39, 0x36),
                ],
                keys: Keys {
                    red: K_RED,
                    orange: key_colour(rgb(0xee, 0x73, 0x1f)),
                    yellow: key_colour(rgb(0xf4, 0xa6, 0x3c)),
                    cream: key_colour(rgb(0xe8, 0xe4, 0xdc)),
                    grey: K_GREY,
                },
                ..base
            },
            // A white duophonic panel with black legends and orange and black stripes.
            PanelKind::Ivory => Theme {
                stripe: [
                    rgb(0x1b, 0x1a, 0x18),
                    rgb(0xe2, 0x5f, 0x1c),
                    rgb(0xef, 0x9c, 0x2c),
                    rgb(0x1b, 0x1a, 0x18),
                ],
                keys: Keys {
                    red: K_RED,
                    orange: key_colour(rgb(0xe2, 0x5f, 0x1c)),
                    yellow: key_colour(rgb(0xef, 0x9c, 0x2c)),
                    cream: key_colour(rgb(0x2b, 0x2a, 0x27)),
                    grey: key_colour(rgb(0x9a, 0x97, 0x8f)),
                },
                ..light(rgb(0xec, 0xe8, 0xde), rgb(0x9c, 0x98, 0x8e), rgb(0x16, 0x15, 0x13))
            },
            // A warm brown-bronze flagship with cream legends and many-coloured levers.
            PanelKind::Bronze => Theme {
                page: rgb(0x0e, 0x0a, 0x07),
                panel: rgb(0x3a, 0x2c, 0x21),
                legend: rgb(0xef, 0xe3, 0xc9),
                legend_dim: rgb(0xb2, 0xa3, 0x86),
                frame: Color32::from_rgba_unmultiplied(0xef, 0xe3, 0xc9, 80),
                tick: rgb(0xa8, 0x95, 0x76),
                finish: Finish::Brushed,
                stripe: [
                    rgb(0x8c, 0x56, 0x28),
                    rgb(0xb8, 0x80, 0x3c),
                    rgb(0xd9, 0xb2, 0x68),
                    rgb(0xef, 0xe3, 0xc9),
                ],
                keys: Keys {
                    red: K_RED,
                    orange: key_colour(rgb(0x3e, 0x6f, 0xb0)),
                    yellow: key_colour(rgb(0xe9, 0xc0, 0x3a)),
                    cream: key_colour(rgb(0xf0, 0xe8, 0xd6)),
                    grey: key_colour(rgb(0x5a, 0x48, 0x3a)),
                },
                skirt: [rgb(0x12, 0x0e, 0x0b), rgb(0x3a, 0x30, 0x28)],
                ..base
            },
        }
    }
}

// Things that look the same on every panel, as on real hardware.
pub const LED: Color32 = rgb(0xff, 0x3a, 0x24);
pub const LED_OFF: Color32 = rgb(0x3a, 0x16, 0x11);
pub const LCD_BG: Color32 = rgb(0x11, 0x05, 0x04);
pub const LCD_INK: Color32 = rgb(0xff, 0x5b, 0x36);
pub const LCD_DIM: Color32 = rgb(0x4a, 0x17, 0x0e);
pub const LCD_GLOW: Color32 = Color32::from_rgba_premultiplied(140, 44, 22, 140);
pub const FOCUS: Color32 = rgb(0xec, 0x7b, 0x24);

/// Knob families: colour says what a control does.
pub const FAM_PITCH: Color32 = rgb(0x4f, 0x8c, 0xc9);
pub const FAM_TONE: Color32 = rgb(0x5a, 0xa8, 0x6f);
/// Modulation (LFO rate and depth: the fader lines).
pub const FAM_MOD: Color32 = rgb(0xd2, 0x4b, 0x33);

/// The red, orange, yellow and cream stripe.
pub const STRIPE: [Color32; 4] = [
    rgb(0xd8, 0x43, 0x2a),
    rgb(0xec, 0x7b, 0x24),
    rgb(0xef, 0xc2, 0x3b),
    rgb(0xe7, 0xe0, 0xc9),
];

/// Coloured hardware keys: (face, highlight, lowlight, shadow).
#[derive(Clone, Copy)]
pub struct KeyColour {
    pub face: Color32,
    pub hi: Color32,
    pub lo: Color32,
    pub shadow: Color32,
}

pub const K_RED: KeyColour = KeyColour {
    face: rgb(0xd8, 0x43, 0x2a),
    hi: rgb(0xea, 0x6a, 0x50),
    lo: rgb(0xb5, 0x36, 0x1f),
    shadow: rgb(0x5e, 0x1a, 0x0f),
};
pub const K_ORANGE: KeyColour = KeyColour {
    face: rgb(0xec, 0x7b, 0x24),
    hi: rgb(0xf8, 0x98, 0x4d),
    lo: rgb(0xc9, 0x63, 0x1a),
    shadow: rgb(0x6b, 0x34, 0x0b),
};
pub const K_YELLOW: KeyColour = KeyColour {
    face: rgb(0xef, 0xc2, 0x3b),
    hi: rgb(0xfa, 0xd9, 0x68),
    lo: rgb(0xcd, 0xa1, 0x29),
    shadow: rgb(0x6d, 0x53, 0x0f),
};
pub const K_CREAM: KeyColour = KeyColour {
    face: rgb(0xe4, 0xdc, 0xc4),
    hi: rgb(0xf5, 0xf0, 0xe0),
    lo: rgb(0xc6, 0xbe, 0xa3),
    shadow: rgb(0x5f, 0x5a, 0x48),
};
pub const K_GREY: KeyColour = KeyColour {
    face: rgb(0x48, 0x46, 0x3f),
    hi: rgb(0x63, 0x60, 0x58),
    lo: rgb(0x34, 0x32, 0x2d),
    shadow: rgb(0x0e, 0x0e, 0x0d),
};

pub const F_LEGEND: &str = "legend";
pub const F_LEGEND_BOLD: &str = "legend-bold";
pub const F_LOGO: &str = "logo";
pub const F_MONO: &str = "mono";
pub const F_MAKER: &str = "maker";
pub const F_MAKER_BOLD: &str = "maker-bold";

pub fn font(name: &str, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(name.into()))
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let faces: [(&str, &'static [u8]); 6] = [
        (
            F_LEGEND,
            include_bytes!("../../assets/fonts/BarlowSemiCondensed-SemiBold.ttf"),
        ),
        (
            F_LEGEND_BOLD,
            include_bytes!("../../assets/fonts/BarlowSemiCondensed-Bold.ttf"),
        ),
        (F_LOGO, include_bytes!("../../assets/fonts/Michroma-Regular.ttf")),
        (F_MONO, include_bytes!("../../assets/fonts/ShareTechMono-Regular.ttf")),
        (F_MAKER, include_bytes!("../../assets/fonts/SpaceGrotesk-Medium.ttf")),
        (F_MAKER_BOLD, include_bytes!("../../assets/fonts/SpaceGrotesk-Bold.ttf")),
    ];
    for (name, bytes) in faces {
        defs.font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
        let mut chain = vec![name.to_owned()];
        // Fall back to egui's fonts for symbols our faces lack.
        chain.extend(defs.families[&FontFamily::Proportional].iter().cloned());
        defs.families.insert(FontFamily::Name(name.into()), chain);
    }
    // Popup lists and other plain egui text use the legend face.
    defs.families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, F_LEGEND.to_owned());
    ctx.set_fonts(defs);
}

pub fn lerp_colour(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}
