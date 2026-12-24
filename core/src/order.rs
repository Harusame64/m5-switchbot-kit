//! The order of the user's pictures: a list of the places in which they are stored. Adding, moving and removing only change the list

/// The first of `many` places that no picture is in
pub fn free(have: &[u8], many: u8) -> Option<u8> {
    (0..many).find(|place| !have.contains(place))
}

/// `text` names pictures by where they are in `have` now ("2,0,1"; empty for none). Gives the places in that order to `keep`.
/// None if one is not there, or named twice: then nothing may be changed
pub fn arranged(text: &str, have: &[u8], mut keep: impl FnMut(u8)) -> Option<()> {
    let mut seen = 0u64;
    for name in text.split(',').filter(|_| !text.is_empty()) {
        let i: usize = name.parse().ok()?;
        have.get(i).filter(|_| i < 64 && seen >> i & 1 == 0)?;
        seen |= 1 << i;
    }
    text.split(',').filter_map(|n| have.get(n.parse::<usize>().ok()?)).for_each(|place| keep(*place));
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to(text: &str, have: &[u8]) -> Option<Vec<u8>> {
        let mut all = Vec::new();
        arranged(text, have, |p| all.push(p)).map(|()| all)
    }

    #[test]
    fn moving_and_removing() {
        let have = [4, 0, 7];
        assert_eq!(to("0,1,2", &have), Some(vec![4, 0, 7]));
        assert_eq!(to("2,0", &have), Some(vec![7, 4]));
        assert_eq!(to("", &have), Some(vec![]));
        for bad in ["3", "0,0", "0,", ",", "a", "-1", " 1", "0;1", "99999999999999999999"] {
            assert_eq!(to(bad, &have), None, "{bad}");
        }
        assert_eq!(to("0", &[]), None);
    }

    #[test]
    fn free_places() {
        assert_eq!(free(&[], 3), Some(0));
        assert_eq!(free(&[0, 2], 3), Some(1));
        assert_eq!(free(&[2, 0, 1], 3), None);
    }
}
