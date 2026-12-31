//! The looks until the first evolution: smaller, with a big head and a bud of what the evolved look has.

use super::{Arm, Art};

const ARM: Arm = Arm {
    frames: [
        &["..GG.", ".GGG.", "GGG..", "GG..."], //
        &[".....", "...GG", "GGGG.", "GG..."],
    ],
    left: 12,
    shoulder: 2,
};

/// What all of them share, whatever else they take from the evolved look.
const SMALL: Art = Art {
    turn: 1,
    arm: &ARM,
    letters: (11, 5),
    shadow: (3.0, 15.0),
    ..super::SPROUT
};

pub const GLINT: Art = Art {
    top: &[
        ".......LT.......", //
        ".......TT.......",
    ],
    body: &[
        "......GGGG......",
        ".....CCGGGG.....",
        "....GCGGGGGG....",
        "...GGooGGooGG...",
        "...GGKKGGKKGG...",
        "...PPGGKKGGPP...",
        "...GGGGGGGGGG...",
        "..TTTTTTTTTTTT..",
        "....DD....DD....",
    ],
    nap: &[
        ".......TT.......",
        ".....GGGGGG.....",
        "....CCGGGGGG....",
        "...GKKKGGKKKG...",
        "...PPGGKKGGPP...",
        "..TTTTTTTTTTTT..",
    ],
    fold: 2,
    turn: SMALL.turn,
    arm: SMALL.arm,
    letters: SMALL.letters,
    shadow: SMALL.shadow,
    ..super::GLINT
};

pub const SPROUT: Art = Art {
    top: &[
        "........TT......",
        ".......TTTT.....",
        ".......T..T.....",
        ".......T........",
    ],
    body: &[
        "......GGGG......",
        "....GGGGGGGG....",
        "...GGGGGGGGGG...",
        "...GGooGGooGG...",
        "...GGKKGGKKGG...",
        "...PPGGKKGGPP...",
        "...BGBGGGGBGB...",
        "....BBBBBBBB....",
        "......BBBB......",
    ],
    nap: &[
        ".....TTT........",
        "....T..T........",
        ".....GGGGGG.....",
        "...GGGGGGGGGG...",
        "...GKKKGGKKKG...",
        "...PPGGKKGGPP...",
        "...BBGBGGBGBB...",
        "....BBBBBBBB....",
    ],
    fold: 2,
    more: &[(b'B', [168.0, 122.0, 78.0])],
    ..SMALL
};

pub const RIPPLE: Art = Art {
    top: &["........G.......", ".......GGG......"],
    body: &[
        "......GGGG......",
        ".....CGGGGG.....",
        "....GCGGGGGG....",
        "...GGooGGooGG...",
        "...GGKKGGKKGG...",
        "...PPGGKKGGPP...",
        "...GGCCCCCCGG...",
        "....DDDDDDDD....",
    ],
    nap: &[
        ".......TT.......",
        ".....GGGGGG.....",
        "...GCGGGGGGGG...",
        "...GKKKGGKKKG...",
        "..GPPGGKKGGPPG..",
        "...DDDDDDDDDD...",
    ],
    fold: 2,
    turn: SMALL.turn,
    arm: SMALL.arm,
    letters: SMALL.letters,
    shadow: SMALL.shadow,
    ..super::RIPPLE
};

pub const EMBER: Art = Art {
    top: &["........T.......", ".......TT.......", "......TLLT......"],
    body: &[
        ".....GGGGGG.....",
        "....GGGGGGGG....",
        "...GGooGGooGG...",
        "...GGKKGGKKGG...",
        "...PPGGKKGGPP...",
        "...GGCCCCCCGG...",
        "....DD....DD....",
    ],
    nap: &[
        ".......T........",
        "......TLT.......",
        "....GGGGGGGG....",
        "...GKKKGGKKKG...",
        "...PPGGKKGGPP...",
        "...GGCCCCCCGG...",
    ],
    fold: 1,
    turn: SMALL.turn,
    arm: SMALL.arm,
    letters: SMALL.letters,
    shadow: SMALL.shadow,
    ..super::EMBER
};

pub const PEBBLE: Art = Art {
    top: &["......TLLT......"],
    body: &[
        "....GGGGGGG.....",
        "...GGGGGGGGG....",
        "...GGooGGooGG...",
        "..GGGKKGGKKGGG..",
        "..GPPGGKKGGPPG..",
        "..GGGCCCCCCGGG..",
        "...DDD....DDD...",
    ],
    nap: &[
        "......TLLT......",
        "....GGGGGGGG....",
        "..GGKKKGGKKKGG..",
        "..GPPGGKKGGPPG..",
        "..GGGCCCCCCGGG..",
    ],
    fold: 1,
    turn: SMALL.turn,
    arm: SMALL.arm,
    letters: SMALL.letters,
    shadow: SMALL.shadow,
    ..super::PEBBLE
};

pub const DRAGON: Art = Art {
    top: &["....T......T....", "....TT....TT...."],
    body: &[
        "....GGGGGGGG....",
        "...DGGGGGGGGD...",
        "...DGooGGooGD...",
        "...DGKKGGKKGD...",
        "...DPPCKKCPPD...",
        "D....CCCCCC.....",
        "DG..GGCCCCGG....",
        ".GGGGGLLLLGG....",
        "....GG....GG....",
    ],
    nap: &[
        "....T......T....",
        "....TT....TT....",
        "...DGGGGGGGGD...",
        "...DKKKGGKKKD...",
        "D..DPPCKKCPPD...",
        "DGGGGGCCCCGGG...",
    ],
    fold: 1,
    turn: SMALL.turn,
    arm: SMALL.arm,
    letters: SMALL.letters,
    shadow: SMALL.shadow,
    ..super::DRAGON
};
