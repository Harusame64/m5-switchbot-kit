//! DNS for setup mode. Answers every question with the M5's address (so phones open the setup page by themselves).

const HEADER: usize = 12;
pub const MAX: usize = 300;

/// Turns the question in the first `len` bytes of `buf` into an answer in place. Returns its length, or None if unanswerable
pub fn answer(buf: &mut [u8; MAX], len: usize, ip: [u8; 4]) -> Option<usize> {
    let q = buf.get(..len)?;
    // exactly one ordinary question
    if len < HEADER || q[2] & 0xF8 != 0 || q[4..6] != [0, 1] {
        return None;
    }
    let mut i = HEADER;
    loop {
        let n = usize::from(*q.get(i)?);
        i += 1 + n;
        match n {
            0 => break,
            1..=63 => {}
            _ => return None,
        }
    }
    let &[t0, t1, c0, c1] = q.get(i..i + 4)? else { return None };
    let end = i + 4;
    let is_a = [t0, t1, c0, c1] == [0, 1, 0, 1];
    buf[2] = 0x84 | (buf[2] & 1); // answer, authoritative, copy "recursion desired"
    buf[3] = 0;
    buf[6..HEADER].copy_from_slice(&[0, u8::from(is_a), 0, 0, 0, 0]);
    if !is_a {
        return Some(end); // "no such record" for IPv6 and others
    }
    // Name points at the question, A, IN, cache for only 60 seconds, 4 bytes
    let mut rr = [0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 0, 0, 0, 0];
    rr[12..].copy_from_slice(&ip);
    buf.get_mut(end..end + rr.len())?.copy_from_slice(&rr);
    Some(end + rr.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(name: &[u8], kind: u8) -> ([u8; MAX], usize) {
        let mut q = vec![0xAB, 0xCD, 1, 0, 0, 1, 0, 0, 0, 0, 0, 1]; // one additional record (EDNS) at the end
        q.extend(name);
        q.extend([0, kind, 0, 1]);
        q.extend([0, 0, 41, 4, 0, 0, 0, 0, 0, 0, 0]);
        let mut b = [0; MAX];
        b[..q.len()].copy_from_slice(&q);
        (b, q.len())
    }

    #[test]
    fn answers_a_only() {
        let name = b"\x05apple\x03com\0";
        let (mut b, n) = ask(name, 1);
        let n = answer(&mut b, n, [192, 168, 71, 1]).unwrap();
        assert_eq!(n, 12 + name.len() + 4 + 16);
        assert_eq!(b[..12], [0xAB, 0xCD, 0x85, 0, 0, 1, 0, 1, 0, 0, 0, 0]);
        assert_eq!(b[n - 4..n], [192, 168, 71, 1]);
        let (mut b, n) = ask(name, 28);
        assert_eq!(answer(&mut b, n, [1; 4]), Some(12 + name.len() + 4));
        assert_eq!(b[6..8], [0, 0]);
    }

    #[test]
    fn broken_questions_are_ignored() {
        let (b, n) = ask(b"\x05apple\x03com\0", 1);
        for cut in 0..n - 11 {
            assert_eq!(answer(&mut b.clone(), cut, [1; 4]), None, "{cut}");
        }
        let mut reply = b;
        reply[2] |= 0x80;
        assert_eq!(answer(&mut reply, n, [1; 4]), None);
        assert_eq!(answer(&mut [0xFF; MAX], MAX, [1; 4]), None);
        assert_eq!(answer(&mut [1; MAX], MAX, [1; 4]), None);
        assert_eq!(answer(&mut b.clone(), MAX + 1, [1; 4]), None);
    }
}
