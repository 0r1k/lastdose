//! The pixel art of Ray the owl, the badge medal and the big timer digits.
//! Sprites are grids of palette letters; the ui module turns every two rows
//! into one terminal row of half blocks.

/// The mascot's name.
pub const NAME: &str = "Ray";

/// A grid of palette letters; `.` is transparent.
pub type Sprite = Vec<Vec<u8>>;

pub type Rgb = (u8, u8, u8);

/// Maps a sprite letter to its color.
pub type Palette = fn(u8) -> Option<Rgb>;

const fn hex(c: u32) -> Option<Rgb> {
    Some(((c >> 16) as u8, (c >> 8) as u8, c as u8))
}

/// Colors Ray.
pub fn owl_palette(letter: u8) -> Option<Rgb> {
    match letter {
        b'D' => hex(0x4A2E16), // outline, ear tufts
        b'B' => hex(0x8B5E34), // feathers
        b'b' => hex(0x704A28), // wings
        b'W' => hex(0xF2DEB3), // facial disc
        b'Y' => hex(0xF5C242), // iris
        b'P' => hex(0x191412), // pupil
        b'S' => hex(0xFFFFFF), // eye shine
        b'K' => hex(0xE8892B), // beak and feet
        b'L' => hex(0xDEBE8C), // belly
        b'l' => hex(0xAA7D4B), // belly spots
        b'T' => hex(0x6B4423), // branch
        b't' => hex(0x50321A), // branch shadow
        b'G' => hex(0x6A9955), // leaf
        _ => None,
    }
}

/// Ray on the branch without eyes; eyes and wings are drawn on top.
const OWL: [&str; 22] = [
    "....................",
    "....D..........D....",
    "....DD........DD....",
    "....DBDBBBBBBDBD....",
    "...DBBBBBBBBBBBBD...",
    "..DBWWWWWBBWWWWWBD..",
    "..DWWWWWWWWWWWWWWD..",
    "..DWWWWWWWWWWWWWWD..",
    "..DWWWWWWWWWWWWWWD..",
    "..DWWWWWWKKWWWWWWD..",
    "..DBWWWWWKKWWWWWBD..",
    "..DBBBBBBBKBBBBBBD..",
    "..DbBLLLLLLLLLLBbD..",
    "..DbLLlLLlLLlLLLbD..",
    "..DbLLLLLLLLLLLLbD..",
    "..DbLlLLlLLlLLlLbD..",
    "..DbBLLLLLLLLLLBbD..",
    "...DbBLLLLLLLLBbD...",
    "....DDBBBBBBBBDD....",
    ".......KK..KK.......",
    "TTTTTTTTTTTTTTGGTTTT",
    "tttttttttttttttGtttt",
];

/// How many top rows are the bird (the rest is the branch).
const OWL_ROWS: usize = 20;

#[derive(Clone, Copy, PartialEq)]
enum Eyes {
    /// Looking left (-1), ahead (0) or right (1).
    Open(i8),
    Shut,
    Happy,
}

#[derive(Clone, Copy)]
enum Wings {
    Folded,
    Out,
    Up,
}

#[derive(Clone, Copy)]
struct Pose {
    eyes: Eyes,
    wings: Wings,
    hop: bool,
}

const fn pose(eyes: Eyes, wings: Wings, hop: bool) -> Pose {
    Pose { eyes, wings, hop }
}

const IDLE: Pose = pose(Eyes::Open(0), Wings::Folded, false);
const BLINK: Pose = pose(Eyes::Shut, Wings::Folded, false);
const LEFT: Pose = pose(Eyes::Open(-1), Wings::Folded, false);
const RIGHT: Pose = pose(Eyes::Open(1), Wings::Folded, false);
const FLAP_OUT: Pose = pose(Eyes::Happy, Wings::Out, false);
const FLAP_UP: Pose = pose(Eyes::Happy, Wings::Up, false);
const HOP: Pose = pose(Eyes::Happy, Wings::Up, true);
const HOP_OUT: Pose = pose(Eyes::Happy, Wings::Out, true);
const GLAD: Pose = pose(Eyes::Happy, Wings::Folded, false);

/// Poses with the number of frames each one lasts.
type Animation = [(Pose, usize)];

/// Ray looks around, blinks and stretches the wings now and then.
const IDLE_LOOP: &Animation = &[
    (IDLE, 12),
    (BLINK, 1),
    (IDLE, 8),
    (LEFT, 6),
    (IDLE, 2),
    (RIGHT, 6),
    (IDLE, 5),
    (BLINK, 1),
    (IDLE, 2),
    (BLINK, 1),
    (IDLE, 4),
    (FLAP_OUT, 2),
    (FLAP_UP, 2),
    (FLAP_OUT, 2),
    (GLAD, 4),
];

/// Ray takes off from the branch, flaps and lands.
const PARTY_LOOP: &Animation = &[
    (FLAP_OUT, 2),
    (HOP, 2),
    (HOP_OUT, 2),
    (HOP, 2),
    (HOP_OUT, 2),
    (FLAP_UP, 2),
    (GLAD, 3),
    (FLAP_OUT, 2),
    (FLAP_UP, 2),
    (GLAD, 3),
];

fn frame_of(animation: &Animation, frame: usize) -> Pose {
    let total: usize = animation.iter().map(|(_, n)| n).sum();
    let mut left = frame % total;
    for &(pose, n) in animation {
        if left < n {
            return pose;
        }
        left -= n;
    }
    unreachable!("left is below the total")
}

fn draw(p: Pose) -> Sprite {
    let mut s: Sprite = OWL.iter().map(|r| r.as_bytes().to_vec()).collect();
    const IRIS: [&[u8; 5]; 4] = [b" YYY ", b"YYYYY", b"YYYYY", b" YYY "];
    for ex in [4, 11] {
        for dy in 0..4 {
            for dx in 0..5 {
                let closed = match p.eyes {
                    Eyes::Open(_) => false,
                    Eyes::Shut => dy == 2 && (1..4).contains(&dx),
                    Eyes::Happy => matches!((dy, dx), (1, 2) | (2, 1) | (2, 3)),
                };
                let iris = matches!(p.eyes, Eyes::Open(_)) && IRIS[dy][dx] == b'Y';
                s[6 + dy][ex + dx] = if closed {
                    b'D'
                } else if iris {
                    b'Y'
                } else {
                    b'W'
                };
            }
        }
        if let Eyes::Open(look) = p.eyes {
            let x = (ex + 2).saturating_add_signed(look.into());
            for y in [7, 8] {
                s[y][x..x + 2].fill(b'P');
            }
            s[7][x] = b'S';
        }
    }
    let wing: &[(usize, usize)] = match p.wings {
        Wings::Folded => &[],
        Wings::Out => &[(1, 12), (2, 12), (0, 13), (1, 13), (2, 13), (0, 14), (1, 14), (1, 15)],
        Wings::Up => &[(0, 7), (0, 8), (1, 8), (1, 9), (2, 9), (1, 10), (2, 10), (2, 11)],
    };
    for &(x, y) in wing {
        s[y][x] = b'b';
        s[y][19 - x] = b'b';
    }
    if p.hop {
        // Lift the bird one row off the branch; the feet dangle.
        s.remove(0);
        s[OWL_ROWS - 2] = b".......K....K.......".to_vec();
        s.insert(OWL_ROWS - 1, vec![b'.'; 20]);
    }
    s
}

/// A frame of the idle animation.
pub fn owl(frame: usize) -> Sprite {
    draw(frame_of(IDLE_LOOP, frame))
}

/// A frame of the celebration animation.
pub fn party(frame: usize) -> Sprite {
    draw(frame_of(PARTY_LOOP, frame))
}

/// Ray with closed eyes.
pub fn sleeping() -> Sprite {
    draw(BLINK)
}

/// The badge medal: `M` metal, `m` rim, `S` star, `R`/`r` ribbon.
pub fn medal() -> Sprite {
    [
        "..RRR......rrr..",
        "...RRR....rrr...",
        "....RRR..rrr....",
        ".....RRRrrr.....",
        "......RRrr......",
        ".....mmmmmm.....",
        "...mmMMMMMMmm...",
        "..mMMMMMMMMMMm..",
        "..mMMMMSMMMMMm..",
        ".mMMMMSSSMMMMMm.",
        ".mMMSSSSSSSMMMm.",
        ".mMMMMSSSSMMMMm.",
        ".mMMMSSMSSMMMMm.",
        "..mMMSMMMSMMMm..",
        "..mMMMMMMMMMMm..",
        "...mmMMMMMMmm...",
        ".....mmmmmm.....",
    ]
    .iter()
    .map(|r| r.as_bytes().to_vec())
    .collect()
}

/// Colors the medal in the given metal color.
pub fn medal_color(letter: u8, metal: Rgb) -> Option<Rgb> {
    let dark = |c: u8| (f64::from(c) * 0.65) as u8;
    match letter {
        b'M' => Some(metal),
        b'm' => Some((dark(metal.0), dark(metal.1), dark(metal.2))),
        b'S' => hex(0xFFF8E1),
        b'R' => hex(0xC83C3C),
        b'r' => hex(0x3C5AB4),
        _ => None,
    }
}

/// The grey medal of a badge not earned yet.
pub fn locked_medal_palette(letter: u8) -> Option<Rgb> {
    match letter {
        b'M' => hex(0x4B5058),
        b'm' => hex(0x383C42),
        b'S' => hex(0x5E646C),
        b'R' => hex(0x3E4248),
        b'r' => hex(0x33373C),
        _ => None,
    }
}

/// 3x5 pixel digits; each row holds three bits, the left pixel first.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// Renders the digits of `s` as three rows of half blocks. Each pixel is
/// `scale` columns wide.
pub fn big_digits(s: &str, scale: usize) -> [String; 3] {
    std::array::from_fn(|row| {
        let digits = s.chars().filter_map(|c| c.to_digit(10)).map(|d| {
            let bits = DIGITS[d as usize];
            let (top, bottom) = (bits[row * 2], bits.get(row * 2 + 1).copied().unwrap_or(0));
            [4, 2, 1]
                .map(|bit| match (top & bit != 0, bottom & bit != 0) {
                    (true, true) => "█",
                    (true, false) => "▀",
                    (false, true) => "▄",
                    (false, false) => " ",
                })
                .map(|c| c.repeat(scale))
                .concat()
        });
        digits.collect::<Vec<_>>().join(" ")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, s: &Sprite, pal: impl Fn(u8) -> Option<Rgb>) {
        for row in s {
            assert_eq!(row.len(), s[0].len(), "{name}");
            assert!(row.iter().all(|c| *c == b'.' || pal(*c).is_some()), "{name}: letter without color");
        }
    }

    /// Every frame must have the same size so the animation does not jump.
    #[test]
    fn owl_frames_are_stable() {
        for f in 0..100 {
            for (name, s) in [("idle", owl(f)), ("party", party(f)), ("sleep", sleeping())] {
                check(name, &s, owl_palette);
                assert_eq!(s.len(), OWL.len(), "{name} {f}");
            }
        }
    }

    #[test]
    fn medal_has_colors() {
        check("medal", &medal(), |c| medal_color(c, (0, 0, 0)));
        check("locked medal", &medal(), locked_medal_palette);
    }

    #[test]
    fn digits_have_one_width() {
        for row in big_digits("1234567890", 2) {
            assert_eq!(row.chars().count(), 10 * 3 * 2 + 9);
        }
    }
}
