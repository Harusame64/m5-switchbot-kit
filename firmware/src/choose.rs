//! Which plugs and Bots may be operated: those permitted at build time and, if the app lets people choose, chosen on
//! the page. Turning a plug OFF needs only the first, so that taking one out never leaves it ON.
use std::fmt::Write as _;
use std::sync::{Mutex, PoisonError};

use log::warn;
use sbl_core::adv::Kind;
use sbl_core::choice::{Choice, Chosen};
use sbl_core::history::{What, Why};
use sbl_core::press::Key;
use sbl_core::{parse_mac, Mac};

use crate::control::{self, Store};
use crate::web::{hex, Reply};
use crate::{switch, App};

/// None if the app does not let people choose. Taken last and only for a moment, so it may be used anywhere
static CHOICE: Mutex<Option<Choice>> = Mutex::new(None);

/// The Bot whose password we know. The same rules as for CHOICE
static KEY: Mutex<Option<(Mac, Key)>> = Mutex::new(None);

pub(crate) fn key(bot: Mac) -> Option<Key> {
    KEY.lock().unwrap_or_else(PoisonError::into_inner).filter(|k| k.0 == bot).map(|k| k.1)
}

fn save_key(store: &Store, new: Option<(Mac, Key)>) -> Reply {
    store.save_bot_key(new).map_err(|e| {
        warn!("cannot store the Bot's password: {e}");
        "保存できませんでした"
    })?;
    *KEY.lock().unwrap_or_else(PoisonError::into_inner) = new;
    Ok(())
}

/// `mac=<mac>&pass=<password>`; an empty password forgets it
pub(crate) fn set_key(store: &Store, body: &str) -> Reply {
    let parse = || {
        let (mac, pass) = body.strip_prefix("mac=")?.split_once("&pass=")?;
        Some((parse_mac(mac)?, pass))
    };
    let (mac, pass) = parse().ok_or("入力内容が正しくありません")?;
    if !bot_allowed(mac) {
        return Err("先に登録してください");
    }
    if pass.is_empty() {
        return save_key(store, None);
    }
    let key = Key::new(pass).ok_or("パスワードは半角英数字と記号で20文字以内にしてください")?;
    save_key(store, Some((mac, key)))
}

fn get() -> Option<Choice> {
    *CHOICE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn is_chosen(mac: Mac) -> bool {
    get().is_some_and(|c| c.contains(mac))
}

/// Whether this plug may be turned ON
pub fn allowed(plug: Mac) -> bool {
    switch::permitted(plug) && get().is_none_or(|c| c.iter().any(|c| c.mac == plug && !c.bot))
}

/// Whether this Bot may be pressed
pub fn bot_allowed(bot: Mac) -> bool {
    switch::bot_permitted(bot) && get().is_none_or(|c| c.iter().any(|c| c.mac == bot && c.bot))
}

/// What is chosen and still permitted, in order. Nothing if the app does not let people choose
pub fn chosen() -> impl Iterator<Item = Chosen> {
    let all: Vec<Chosen> = get().iter().flat_map(Choice::iter).collect();
    all.into_iter().filter(|c| if c.bot { switch::bot_permitted(c.mac) } else { switch::permitted(c.mac) })
}

pub(crate) fn load(app: &App, store: &Store) {
    *KEY.lock().unwrap_or_else(PoisonError::into_inner) = store.bot_key();
    let Some(first) = app.choose else { return };
    let choice = match store.choice() {
        Ok(Some(c)) => c,
        Ok(None) => {
            // The first start with this firmware: what could be operated so far
            let mut c = Choice::NONE;
            let plugs = first().into_iter().filter(|&p| switch::permitted(p)).chain(switch::named_plugs());
            plugs.for_each(|mac| {
                c.add(Chosen { mac, bot: false });
            });
            switch::named_bots().for_each(|mac| {
                c.add(Chosen { mac, bot: true });
            });
            if let Err(e) = store.save_choice(&c) {
                warn!("cannot store what may be operated: {e}");
            }
            c
        }
        Err(e) => {
            warn!("cannot read what may be operated; nothing is until chosen again: {e:#}");
            Choice::NONE
        }
    };
    *CHOICE.lock().unwrap_or_else(PoisonError::into_inner) = Some(choice);
}

/// `mac=<mac>&use=on|off|first`
pub(crate) fn set(store: &Store, body: &str) -> Reply {
    /// One change at a time, or one of two could be lost
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let parse = || {
        let (mac, how) = body.strip_prefix("mac=")?.split_once("&use=")?;
        Some((parse_mac(mac)?, how))
    };
    let (mac, how) = parse().ok_or("入力内容が正しくありません")?;
    let mut new = get().ok_or("この機種では選べません")?;
    match how {
        "on" => {
            let d = control::with(|c| c.devices.get(mac).copied()).flatten().ok_or("その機器の電波が届きません")?;
            let bot = match d.model.kind() {
                Kind::PlugMini if switch::permitted(mac) => false,
                Kind::Bot if switch::bot_permitted(mac) => match d.bot {
                    Some(b) if !b.switch_mode => true, // its password can be told later
                    _ => return Err("「押すモード」のボットのみ操作できます"),
                },
                _ => return Err("この機器は操作できません"),
            };
            if !new.add(Chosen { mac, bot }) {
                return Err(if bot { "登録できるボットは1台までです" } else { "登録できるプラグは3台までです" });
            }
        }
        "off" => new.remove(mac),
        "first" if new.first(mac) => {}
        "first" => return Err("先に登録してください"),
        _ => return Err("入力内容が正しくありません"),
    }
    store.save_choice(&new).map_err(|e| {
        warn!("cannot store what may be operated: {e}");
        "保存できませんでした"
    })?;
    *CHOICE.lock().unwrap_or_else(PoisonError::into_inner) = Some(new);
    if how == "off" {
        if key(mac).is_some() {
            save_key(store, None)?;
        }
        // If we turned it on, we turn it off
        control::with(|c| {
            c.presser.cancel(mac);
            if c.pulses.holds().contains(mac) && c.pulses.off(mac, crate::uptime_s()) {
                c.history.because(mac, What::Off, Why::Removed);
            }
        });
        control::wake();
    }
    Ok(())
}

pub(crate) fn status(out: &mut String) -> std::fmt::Result {
    if get().is_none() {
        return Ok(());
    }
    out.push_str(r#","chosen":["#);
    for (i, c) in chosen().enumerate() {
        out.push_str(if i > 0 { r#",{"mac":""# } else { r#"{"mac":""# });
        hex(out, c.mac)?;
        write!(out, r#"","bot":{}}}"#, c.bot)?;
    }
    out.push(']');
    Ok(())
}
