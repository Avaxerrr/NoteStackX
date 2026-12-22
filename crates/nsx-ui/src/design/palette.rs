//! Independent window surfaces and interactive colors. Index 0 keeps
//! the original NoteStackX theme for profiles created before this option.
use super::{Palette, rgb};

// Preview, light surfaces, dark surfaces. Each set lists title, panel,
// paper, hover, rule, border, primary text and secondary text.
pub(crate) const BASES: [(u32, [u32; 8], [u32; 8]); 6] = [
    (
        0x7159dd,
        [
            0xebeef8, 0xf7f8fc, 0xffffff, 0xedeff7, 0xe1e4ef, 0xc5cada, 0x202437, 0x555d75,
        ],
        [
            0x14151d, 0x1b1d28, 0x222430, 0x323445, 0x393b4c, 0x55576d, 0xf2f2fc, 0xb4b7ce,
        ],
    ),
    (
        0x286aac,
        [
            0xdcebf9, 0xeff6fd, 0xfafdff, 0xe3effb, 0xd6e6f5, 0xb8cfe2, 0x12293e, 0x455d72,
        ],
        [
            0x0d1926, 0x132334, 0x192d40, 0x25374b, 0x30465c, 0x49627d, 0xeaf6ff, 0xb4ccdf,
        ],
    ),
    (
        0x197063,
        [
            0xd9efe9, 0xedf8f5, 0xfafffd, 0xdff1ec, 0xd2e7e0, 0xb4cfc6, 0x153531, 0x425f5a,
        ],
        [
            0x0e1b1b, 0x142726, 0x1a302e, 0x253c39, 0x324945, 0x4e6965, 0xecfffa, 0xbad2cd,
        ],
    ),
    (
        0xad456c,
        [
            0xf8e3eb, 0xfdf3f6, 0xfffbfc, 0xfae8ef, 0xf0dae2, 0xdec2ce, 0x382330, 0x6c5262,
        ],
        [
            0x201319, 0x2b1b23, 0x34232c, 0x44303a, 0x513944, 0x725060, 0xfff0f5, 0xd5b9c6,
        ],
    ),
    (
        0x995c24,
        [
            0xf5e7d6, 0xfbf6ee, 0xfffdf8, 0xf8eddd, 0xede1d2, 0xd9c9b6, 0x382b1d, 0x665943,
        ],
        [
            0x1e1812, 0x282019, 0x322922, 0x41362c, 0x4e4134, 0x69594b, 0xfff7ec, 0xd4c3b2,
        ],
    ),
    (
        0x545861,
        [
            0xe6e7e9, 0xf5f5f6, 0xffffff, 0xececee, 0xe0e0e2, 0xc6c7cb, 0x232427, 0x58595e,
        ],
        [
            0x171719, 0x202022, 0x28282a, 0x373739, 0x424246, 0x616166, 0xf5f5f6, 0xc0c0c4,
        ],
    ),
];

// Light text and button, dark text and button, light and dark selection.
pub(crate) const ACCENTS: [[u32; 6]; 5] = [
    [0x553bc3, 0x6044d7, 0xc2b2ff, 0x7860e4, 0xede9ff, 0x3a335a],
    [0x175cae, 0x155fc1, 0x93c6ff, 0x2b75d7, 0xe1eeff, 0x253e63],
    [0x006953, 0x00745e, 0x66e1c6, 0x11856f, 0xd9f6ed, 0x14483f],
    [0xa52f5a, 0xb83064, 0xffa4c4, 0xcb4377, 0xffe6ef, 0x522c42],
    [0x8b4a00, 0x995000, 0xffbf79, 0xad6414, 0xffefd4, 0x503823],
];

pub(crate) fn app_palette(dark: bool, base: u8, accent: u8) -> Palette {
    let &(_, light, night) = BASES.get(base as usize).unwrap_or(&BASES[0]);
    let [title, bg, paper, hover, line, edge, ink, dim] =
        (if dark { night } else { light }).map(rgb);
    let [text, fill, highlight, dark_fill, tint, deep] =
        ACCENTS.get(accent as usize).copied().unwrap_or(ACCENTS[0]);
    Palette {
        title,
        bg,
        paper,
        hover,
        line,
        edge,
        ink,
        dim,
        accent: rgb(if dark { highlight } else { text }),
        solid: rgb(if dark { dark_fill } else { fill }),
        tint: rgb(if dark { deep } else { tint }),
        good: rgb(if dark { 0x67deca } else { 0x087061 }),
        danger: rgb(if dark { 0xff98ad } else { 0xb52547 }),
    }
}
