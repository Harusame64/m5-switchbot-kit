//! In what order changed settings are stored, so that a token never meets the address of another server: not when the power
//! fails in between, and not when putting back the old values fails.
//! This needs a store that writes the new value before it erases the old one (see `nvs_set_str` of the firmware).

/// What matters here of a setting
#[derive(Debug, Clone, Copy)]
pub struct Item<'a> {
    pub key: &'a str,
    pub secret: bool,
    /// This is an address, and that is the key of its token
    pub guards: Option<&'a str>,
    /// There is a value for when nothing is stored
    pub default: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<'a> {
    Store(&'a str, &'a str),
    /// Back to the default
    Remove(&'a str),
}

impl<'a> Step<'a> {
    pub fn key(self) -> &'a str {
        match self {
            Self::Store(k, _) | Self::Remove(k) => k,
        }
    }
}

/// Whether this leaves nowhere to send to
pub fn nowhere(item: &Item, value: &str) -> bool {
    item.guards.is_some() && value.is_empty() && !item.default
}

/// Gives `each` the steps for the lines sent, in order. An empty value goes back to the default, but an empty secret keeps the old one.
/// Without an address its token goes too, also one just entered: a new address needs it entered again anyway.
///
/// Where an address and its token both change, the address is made empty first (stored as such: removed, the default would
/// apply) and gets its new value last. In between nothing is sent.
pub fn steps<'a>(lines: &[(Item<'a>, &'a str)], mut each: impl FnMut(Step<'a>)) {
    let step = |key, value: &'a str| if value.is_empty() { Step::Remove(key) } else { Step::Store(key, value) };
    let gone = |key: &str| lines.iter().any(|(i, v)| i.guards == Some(key) && nowhere(i, v));
    for (i, v) in lines {
        if nowhere(i, v) {
            each(Step::Remove(i.key));
            i.guards.map(Step::Remove).into_iter().for_each(&mut each);
        } else if i.guards.is_some_and(|k| lines.iter().any(|(s, v)| s.key == k && !v.is_empty())) {
            each(Step::Store(i.key, ""));
        }
    }
    let plain = lines.iter().filter(|(i, v)| i.guards.is_none() && !(i.secret && (v.is_empty() || gone(i.key))));
    let addresses = lines.iter().filter(|(i, v)| i.guards.is_some() && !nowhere(i, v));
    plain.chain(addresses).for_each(|(i, v)| each(step(i.key, v)));
}

/// Puts the old values back after a step failed. `done`: the keys and what they held before, the last one first, and with the
/// one that failed (its new value may be there all the same). `pair`: whether a key is an address or a token. `put` stores
/// one, and says whether that worked. Once anything could not be put back, addresses and tokens stay as they are then:
/// going on could join the old one of these with the new one of those. True if all are back
pub fn undo<'k, V>(done: impl Iterator<Item = (&'k str, V)>, pair: impl Fn(&str) -> bool, mut put: impl FnMut(&'k str, V) -> bool) -> bool {
    let mut failed = false;
    for (key, before) in done {
        if !(failed && pair(key)) {
            failed |= !put(key, before);
        }
    }
    !failed
}

#[cfg(test)]
mod tests {
    use super::Step::*;
    use super::*;

    fn steps<'a>(lines: &[(Item<'a>, &'a str)]) -> Vec<Step<'a>> {
        let mut out = Vec::new();
        super::steps(lines, |s| out.push(s));
        out
    }

    const URL: Item = Item { key: "url", secret: false, guards: Some("token"), default: false };
    const HOME: Item = Item { default: true, ..URL };
    const TOKEN: Item = Item { key: "token", secret: true, guards: None, default: false };
    const NAME: Item = Item { key: "host", secret: false, guards: None, default: true };

    #[test]
    fn address_and_token_together() {
        for url in [URL, HOME] {
            let want = [Store("url", ""), Store("host", "a"), Store("token", "T"), Store("url", "B")];
            assert_eq!(steps(&[(url, "B"), (NAME, "a"), (TOKEN, "T")]), want);
        }
        // Back to the address of the build
        assert_eq!(steps(&[(HOME, ""), (TOKEN, "T")]), [Store("url", ""), Store("token", "T"), Remove("url")]);
    }

    #[test]
    fn no_address_no_token() {
        for lines in [&[(URL, "")][..], &[(URL, ""), (TOKEN, "")], &[(TOKEN, "T"), (URL, "")]] {
            assert_eq!(steps(lines), [Remove("url"), Remove("token")]);
        }
    }

    #[test]
    fn others() {
        assert_eq!(steps(&[(NAME, ""), (TOKEN, "")]), [Remove("host")]);
        assert_eq!(steps(&[(TOKEN, "T")]), [Store("token", "T")]);
        assert_eq!(steps(&[(URL, "A"), (TOKEN, "")]), [Store("url", "A")]); // the same address, sent along
    }

    /// Wherever the power fails or a write fails, and however putting back then fails. A write that fails may have changed
    /// nothing or stored the new value. D and TD: the ones of the build
    #[test]
    fn a_token_never_meets_another_address() {
        type Now = [Option<String>; 3];
        let at = |k: &str| ["url", "token", "host"].iter().position(|x| *x == k).unwrap();
        let text = |s: &str| Some(s.to_string());
        let own = [text("A"), text("TA"), text("a")];
        let unset = [None, None, None];
        let mut tried = 0;
        for (url, value, token, old) in [
            (URL, "B", "TB", &own),
            (URL, "B", "TB", &unset),
            (URL, "", "TB", &own),
            (HOME, "B", "TB", &own),
            (HOME, "B", "TB", &unset),
            (HOME, "", "TD", &own),
        ] {
            let or = |v: &Option<String>, d: &str| v.clone().or(url.default.then(|| d.into())).filter(|v| !v.is_empty());
            let good = |now: &Now| match (or(&now[0], "D"), or(&now[1], "TD")) {
                (Some(to), Some(t)) => t == format!("T{to}"),
                _ => true,
            };
            assert!(good(old));
            let all = steps(&[(url, value), (NAME, "b"), (TOKEN, token)]);
            for stop in 0..all.len() {
                for stored in [false, true] {
                    let mut now: Now = old.clone();
                    let mut before = Vec::new();
                    for (n, s) in all[..=stop].iter().enumerate() {
                        let k = at(s.key());
                        before.push((s.key(), now[k].clone()));
                        if n < stop || stored {
                            now[k] = match s {
                                Store(_, v) => text(v),
                                Remove(_) => None,
                            };
                        }
                        assert!(good(&now), "{all:?} stopped at {stop} ({stored}): {now:?}");
                    }
                    // Each of the writes that put back: works, or fails in one of the two ways
                    for ways in 0..3u32.pow(before.len() as u32) {
                        let (mut now, mut left) = (now.clone(), ways);
                        let back = before.iter().rev().map(|(k, v)| (*k, v.clone()));
                        let restored = undo(back, |k| k != "host", |k, v| {
                            let way = left % 3;
                            left /= 3;
                            if way != 1 {
                                now[at(k)] = v;
                            }
                            assert!(good(&now), "{all:?} undone from {stop} ({stored}): {now:?}");
                            way == 0
                        });
                        assert!(!restored || now == *old);
                        assert!(restored || ways > 0);
                        tried += 1;
                    }
                }
            }
        }
        assert!(tried > 1000, "{tried}");
    }
}
