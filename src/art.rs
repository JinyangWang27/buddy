//! How each species looks. One letter is one pixel, see `Art::color` for the keys.

use crate::companion::species::Species;

type Rgb = [f32; 3];

pub struct Art {
    /// What sits on the head and moves in the wind.
    pub top: [&'static str; 5],
    pub body: [&'static str; 11],
    /// Lying down with closed eyes, with what sits on the head.
    pub nap: [&'static str; 10],
    /// Columns the top leans per row in full wind.
    pub sway: f32,
    /// The row of the body that breathing out hides. It must be plain.
    pub fold: usize,
    skin: Rgb,
    belly: Rgb,
    feet: Rgb,
    top_main: Rgb,
    top_light: Rgb,
}

impl Art {
    pub fn color(&self, key: u8, peeking: bool) -> Option<Rgb> {
        const EYES: Rgb = [44.0, 62.0, 58.0];
        match key {
            b'G' => Some(self.skin),
            b'C' => Some(self.belly),
            b'D' => Some(self.feet),
            b'T' => Some(self.top_main),
            b'L' => Some(self.top_light),
            b'P' => Some([246.0, 168.0, 160.0]),
            b'K' => Some(EYES),
            b'o' => Some(if peeking { EYES } else { self.skin }),
            _ => None,
        }
    }
}

pub fn of(species: Species) -> &'static Art {
    match species {
        Species::Glint => &GLINT,
        Species::Sprout => &SPROUT,
        Species::Ripple => &RIPPLE,
        Species::Ember => &EMBER,
        Species::Pebble => &PEBBLE,
        Species::Dragon => &DRAGON,
    }
}

const GLINT: Art = Art {
    top: [
        "................",
        ".......TT.......",
        "......L..T......",
        "......T..T......",
        ".......TT.......",
    ],
    body: [
        ".....GGGGGG.....",
        "....GCCGGGGG....",
        "...GGCGGGGGGG...",
        "...GGGGGGGGGG...",
        "..GGooGGGGooGG..",
        "..GGKKGGGGKKGG..",
        "..PPGGKGGKGGPP..",
        "..GGGGGKKGGGGG..",
        ".GGGGGGGGGGGGGG.",
        "TTTTTTTTTTTTTTTT",
        "...DDD....DDD...",
    ],
    nap: [
        "................",
        "......TT........",
        ".....T..T.......",
        "......TT........",
        "....GGGGGGGG....",
        "...GCCGGGGGGG...",
        "..GGCGGGGGGGGG..",
        "..GKKKGGGGKKKG..",
        "..PPGGGKKGGGPP..",
        "TTTTTTTTTTTTTTTT",
    ],
    sway: 0.3,
    fold: 3,
    skin: [198.0, 208.0, 224.0],
    belly: [248.0, 252.0, 255.0],
    feet: [136.0, 148.0, 172.0],
    top_main: [226.0, 170.0, 48.0],
    top_light: [255.0, 236.0, 150.0],
};

const SPROUT: Art = Art {
    top: [
        "........TTTT....",
        "......T.TTT.....",
        ".......T........",
        ".......T........",
        ".......T........",
    ],
    body: [
        ".....GGGGGG.....",
        "...GGGGGGGGGG...",
        "..GGGGGGGGGGGG..",
        ".GGGGGGGGGGGGGG.",
        ".GGGooGGGGooGGG.",
        ".GGGKKGGGGKKGGG.",
        "GGPPGGKGGKGGPPGG",
        "GGGGGGGKKGGGGGGG",
        "GGGGCCCCCCCCGGGG",
        ".GGGCCCCCCCCGGG.",
        "..DDDD....DDDD..",
    ],
    nap: [
        "...TTTT.........",
        "..TTTTTT........",
        "......TT........",
        "....GGGGGGGG....",
        "..GGGGGGGGGGGG..",
        ".GGGGGGGGGGGGGG.",
        "GGGKKKGGGGKKKGGG",
        "GPPGGGGKKGGGGPPG",
        "GGGCCCCCCCCCCGGG",
        ".GGCCCCCCCCCCGG.",
    ],
    sway: 0.6,
    fold: 3,
    skin: [142.0, 208.0, 128.0],
    belly: [234.0, 244.0, 204.0],
    feet: [104.0, 172.0, 98.0],
    top_main: [70.0, 160.0, 80.0],
    top_light: [70.0, 160.0, 80.0],
};

const RIPPLE: Art = Art {
    top: [
        "........TTT.....",
        ".......TL..T....",
        ".......T..T.....",
        ".......TT.......",
        ".......TT.......",
    ],
    body: [
        "......GGGG......",
        ".....GGGGGG.....",
        "...GGGGGGGGGG...",
        "..GGGGGGGGGGGG..",
        ".GGGooGGGGooGGG.",
        ".GGGKKGGGGKKGGG.",
        "GGPPGGKGGKGGPPGG",
        "GGGGGGGKKGGGGGGG",
        "GGGGCCCCCCCCGGGG",
        ".GGGCCCCCCCCGGG.",
        "...DDDDDDDDDD...",
    ],
    nap: [
        "................",
        "......TTT.......",
        ".....TL..T......",
        ".....TT.........",
        "....GGGGGGGG....",
        "..GGGGGGGGGGGG..",
        ".GGKKKGGGGKKKGG.",
        "GPPGGGGKKGGGGPPG",
        "GGGCCCCCCCCCCGGG",
        "DDDDDDDDDDDDDDDD",
    ],
    sway: 0.4,
    fold: 3,
    skin: [122.0, 168.0, 246.0],
    belly: [214.0, 234.0, 255.0],
    feet: [84.0, 124.0, 214.0],
    top_main: [122.0, 168.0, 246.0],
    top_light: [230.0, 244.0, 255.0],
};

const EMBER: Art = Art {
    top: [
        "........T.......",
        ".......TT.......",
        "......TLTT......",
        ".....TTLLTT.....",
        ".....TLLLLT.....",
    ],
    body: [
        ".....GGGGGG.....",
        "....GGGGGGGG....",
        "...GGGGGGGGGG...",
        "..GGGGGGGGGGGG..",
        "..GGooGGGGooGG..",
        ".GGGKKGGGGKKGGG.",
        ".GPPGGKGGKGGPPG.",
        ".GGGGGGKKGGGGGG.",
        ".GGGCCCCCCCCGGG.",
        "..GGCCCCCCCCGG..",
        "...DDD....DDD...",
    ],
    nap: [
        "................",
        "................",
        ".......T........",
        "......TLT.......",
        ".....TLLLT......",
        "...GGGGGGGGGG...",
        "..GGGGGGGGGGGG..",
        ".GGKKKGGGGKKKGG.",
        "GPPGGGGKKGGGGPPG",
        ".GGCCCCCCCCCCGG.",
    ],
    sway: 0.4,
    fold: 3,
    skin: [240.0, 132.0, 78.0],
    belly: [255.0, 218.0, 150.0],
    feet: [186.0, 82.0, 56.0],
    top_main: [234.0, 84.0, 48.0],
    top_light: [255.0, 214.0, 92.0],
};

const PEBBLE: Art = Art {
    top: [
        "................",
        ".......LL.......",
        "......TTTT......",
        ".....LLLLL......",
        "....TTTTTTTT....",
    ],
    body: [
        "....GGGGGGG.....",
        "..GGGGGGGGGGG...",
        ".GGGGGGGGGGGGG..",
        ".GGGGGGGGGGGGGG.",
        ".GGGooGGGGooGGG.",
        "GGGGKKGGGGKKGGGG",
        "GGPPGGKGGKGGPPGG",
        "GGGGGGGKKGGGGGGG",
        "GGGGCCCCCCCCGGGG",
        "GGGGCCCCCCCCGGGG",
        ".DDDD......DDDD.",
    ],
    nap: [
        "................",
        "................",
        ".......LL.......",
        "....TTTTTTTT....",
        "...GGGGGGGGG....",
        ".GGGGGGGGGGGGGG.",
        "GGGKKKGGGGKKKGGG",
        "GPPGGGGKKGGGGPPG",
        "GGGCCCCCCCCCCGGG",
        "GGGGGGGGGGGGGGGG",
    ],
    sway: 0.2,
    fold: 3,
    skin: [178.0, 134.0, 100.0],
    belly: [226.0, 196.0, 160.0],
    feet: [128.0, 92.0, 70.0],
    top_main: [122.0, 116.0, 116.0],
    top_light: [196.0, 188.0, 180.0],
};

/// Its feet color is that of the mane and the tip of the tail, and the light one is the shade between its coils.
const DRAGON: Art = Art {
    top: [
        "......T......T..",
        "....T.T......T.T",
        "....TTT......TTT",
        "......TT....TT..",
        "......GGGGGGGG..",
    ],
    body: [
        "D...DGGGGGGGGGGD",
        "DD..DGooGGGGooGD",
        "DD..DGKKGGGGKKGD",
        ".GG.DPPCLCCLCPPD",
        ".GG.TTCCCKKCCCTT",
        "GG..T.GCCCCCCG.T",
        "GG..TLGCCCCCGL.T",
        "GGGGGGLGCCCCGLGG",
        "GGGGGGGLLLLLLGGG",
        ".GCCGCCGCCGCCGCG",
        "..LLLLLLLLLLLLL.",
    ],
    nap: [
        "................",
        "..T.T....T.T....",
        "..TTT....TTT....",
        "...TGGGGGGT.....",
        "..DGGGGGGGGD.DD.",
        "..DKKKGGKKKD.DD.",
        "..PPCLCCLCPP.GG.",
        ".TTCCCKKCCCTTGGG",
        "GGGGLLLLLLGGGGGG",
        "GCCGCCGCCGCCGCCG",
    ],
    sway: 0.28,
    fold: 5,
    skin: [70.0, 176.0, 132.0],
    belly: [244.0, 232.0, 190.0],
    feet: [214.0, 78.0, 52.0],
    top_main: [214.0, 150.0, 34.0],
    top_light: [34.0, 116.0, 92.0],
};

#[cfg(test)]
mod tests {
    use clap::ValueEnum;

    use super::*;

    #[test]
    fn every_picture_is_complete() {
        for species in Species::value_variants() {
            let art = of(*species);
            for row in art.top.iter().chain(&art.body).chain(&art.nap) {
                assert_eq!(row.len(), 16, "{species:?}: {row}");
                for key in row.bytes().filter(|&key| key != b'.') {
                    assert!(art.color(key, true).is_some(), "{species:?}: {row}");
                }
            }
        }
    }
}
