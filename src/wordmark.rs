//! The shapes of the app's name, for the flat one in the top bar and the one in the opening: letters
//! in whole pixels, and a shark's fin for every A.

pub const NAME: &str = "PANTHALASSA";

/// How high every letter is, in its pixels.
pub const HEIGHT: f32 = 7.0;
/// The space between two letters.
const GAP: f32 = 0.8;
const FIN_W: f32 = 6.4;

/// The fin: x to the right and y up from its lower left corner, in the letters' pixels. The first
/// point sees all others.
pub const FIN: [(f32, f32); 7] = [
    (0.0, 0.0),
    (6.4, 0.0),
    (4.9, 2.2),
    (4.4, 4.6),
    (4.6, 7.0),
    (1.6, 5.2),
    (0.3, 2.6),
];

/// The pixels of a letter of the name but A, from the top.
pub const fn letter(ch: char) -> [&'static str; 7] {
    match ch {
        'P' => ["xxxx.", "xxxxx", "xx.xx", "xxxxx", "xxxx.", "xx...", "xx..."],
        'N' => [
            "xx..xx", "xxx.xx", "xxxxxx", "xxxxxx", "xx.xxx", "xx..xx", "xx..xx",
        ],
        'T' => [
            "xxxxxx", "xxxxxx", "..xx..", "..xx..", "..xx..", "..xx..", "..xx..",
        ],
        'H' => ["xx.xx", "xx.xx", "xxxxx", "xxxxx", "xx.xx", "xx.xx", "xx.xx"],
        'L' => ["xx...", "xx...", "xx...", "xx...", "xx...", "xxxxx", "xxxxx"],
        _ => [".xxxx", "xxxxx", "xx...", "xxxxx", "...xx", "xxxxx", "xxxx."],
    }
}

/// How wide a letter is, in its pixels.
pub fn width(ch: char) -> f32 {
    match ch {
        'A' => FIN_W,
        ch => letter(ch)[0].len() as f32,
    }
}

/// How wide the whole name is.
pub fn whole() -> f32 {
    NAME.chars().map(|ch| width(ch) + GAP).sum::<f32>() - GAP
}

/// Every letter with its left edge.
pub fn places() -> impl Iterator<Item = (char, f32)> {
    NAME.chars().scan(0.0, |x, ch| {
        let left = *x;
        *x += width(ch) + GAP;
        Some((ch, left))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It is drawn as triangles from its first point, which would fill the curve of its back if that
    /// point didn't see all of it.
    #[test]
    fn the_fins_first_point_sees_all_others() {
        let (x, y) = FIN[0];
        for pair in FIN[1..].windows(2) {
            let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
            let turn = (ax - x) * (by - y) - (ay - y) * (bx - x);
            assert!(turn > 0.0, "{pair:?}");
        }
    }

    #[test]
    fn every_letter_is_seven_rows_of_one_width() {
        for ch in NAME.chars().filter(|&c| c != 'A') {
            let rows = letter(ch);
            assert!(rows.iter().all(|row| row.len() == rows[0].len()), "{ch}");
            assert!(
                rows.iter().all(|row| row.chars().all(|c| "x.".contains(c))),
                "{ch}"
            );
        }
        let (last, left) = places().last().unwrap();
        assert!((left + width(last) - whole()).abs() < 1e-3);
    }
}
