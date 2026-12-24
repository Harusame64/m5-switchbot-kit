//! Shows digits one at a time on the 5x5 LEDs (scrolling was hard to read).

/// Each column is the low 5 bits (bit 0 is the top)
const DIGITS: [[u8; 3]; 10] = [
    [0x1F, 0x11, 0x1F], [0x12, 0x1F, 0x10], [0x1D, 0x15, 0x17], [0x15, 0x15, 0x1F], [0x07, 0x04, 0x1F],
    [0x17, 0x15, 0x1D], [0x1F, 0x15, 0x1D], [0x01, 0x01, 0x1F], [0x1F, 0x15, 0x1F], [0x17, 0x15, 0x1F],
];

/// The screen. Each column is the low 5 bits (bit 0 is the top), from the left column
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Frame {
    pub text: [u8; 5],
    /// Which character this is: 4 from the top in the left column, then 4 in the right column
    pub marks: [u8; 5],
}

/// Horizontal bar meaning "starts here"
const START: [u8; 5] = [0x04; 5];
const START_MS: u32 = 700;
const GAP_MS: u32 = 400; // blank in between, so that repeated digits can be told apart
const CHAR_MS: u32 = 1400; // 1000 was a little too fast
const MAX_MARKS: usize = 8;

/// The screen `ms` after the start. None once everything has been shown
pub fn frame(text: &str, ms: u32) -> Option<Frame> {
    let Some(ms) = ms.checked_sub(START_MS) else {
        return Some(Frame { text: START, ..Default::default() });
    };
    let each = GAP_MS + CHAR_MS;
    let i = (ms / each) as usize;
    let gap = ms % each < GAP_MS;
    // While blank, keep the count at the previous character
    let marks = if text.len() <= MAX_MARKS { marks(i + usize::from(!gap)) } else { [0; 5] };
    let Some(&c) = text.as_bytes().get(i) else {
        return (i == text.len() && gap).then_some(Frame { text: [0; 5], marks });
    };
    let text = match c {
        _ if gap => [0; 5],
        b'0'..=b'9' => {
            let [a, b, c] = DIGITS[usize::from(c - b'0')];
            [0, a, b, c, 0]
        }
        b'.' => [0, 0, 0x10, 0, 0],
        _ => [0; 5],
    };
    Some(Frame { text, marks })
}

fn marks(n: usize) -> [u8; 5] {
    let column = |n: usize| (1u8 << n.min(4)) - 1;
    [column(n), 0, 0, 0, column(n.saturating_sub(4))]
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: u32 = START_MS + GAP_MS;
    const EACH: u32 = GAP_MS + CHAR_MS;

    #[test]
    fn one_character_at_a_time() {
        let text = |ms| frame("11.", ms).map(|f| f.text);
        let one = Some([0, 0x12, 0x1F, 0x10, 0]);
        assert_eq!(text(0), Some(START));
        assert_eq!(text(START_MS), Some([0; 5]));
        assert_eq!(text(FIRST), one);
        assert_eq!(text(FIRST + CHAR_MS - 1), one);
        assert_eq!(text(FIRST + CHAR_MS), Some([0; 5])); // between identical digits
        assert_eq!(text(FIRST + EACH), one);
        assert_eq!(text(FIRST + 2 * EACH), Some([0, 0, 0x10, 0, 0]));
        assert_eq!(text(START_MS + 3 * EACH), Some([0; 5]));
        assert_eq!(text(FIRST + 3 * EACH), None);
        assert_eq!(frame("", u32::MAX), None);
    }

    #[test]
    fn marks_tell_the_position() {
        let count = |text: &str, ms| frame(text, ms).unwrap().marks.map(u8::count_ones).iter().sum::<u32>();
        for i in 0..8 {
            assert_eq!(count("12345678", FIRST + i * EACH), i + 1);
            assert_eq!(count("12345678", START_MS + i * EACH), i); // unchanged in between
        }
        assert_eq!(frame("12345678", FIRST + 4 * EACH).unwrap().marks, [0x0F, 0, 0, 0, 0x01]);
        assert_eq!(count("192.168.0.122", FIRST + 3 * EACH), 0); // not shown for addresses
        // Digits and dots do not overlap
        for ms in (0..FIRST + 8 * EACH).step_by(100) {
            let f = frame("12345678", ms).unwrap_or_default();
            assert!(f.text.iter().zip(f.marks).all(|(a, b)| a & b == 0));
        }
    }
}
