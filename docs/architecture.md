# Architecture

m5-switchbot-kit is firmware for one small device: an M5Stack ATOM Matrix or ATOMS3R (ESP32 with Bluetooth and Wi-Fi).
It does three things at home, without a cloud and without a PC:

- It **reads** SwitchBot thermometers and door/motion sensors over Bluetooth Low Energy (BLE).
- It **operates** SwitchBot Plug Minis (on/off sockets) and Bots (small robots that press a switch).
- It **serves a web page** on your home network, where you set up what happens when.

The main app is called the **KIT**: automations that people set on the web page, without programming. For example,
"when the living room is above 28 °C, turn the fan on for 10 minutes".

This page explains how the software is built. To change it, read this page first and then
[customizing.md](customizing.md).

## The three layers

```
 apps        KIT (firmware/src/kit)      heater (firmware/src/heater)     yours
             automations set on a page   a server decides                 firmware/examples/fan.rs
             kit_core                    heater_core
 ----------------------------------- struct App ------------------------------------------
 base        sbl_base (firmware/src/*.rs)
             BLE, switching, Wi-Fi, web server, settings, clock, button, LEDs, display
 ------------------------------------------------------------------------------------------
 logic       core (sbl-core): advertisements, timed ONs, limits, history, pictures
             screen (sbl-screen): drawing for the 128x128 display
```

| Crate | Runs on | What is in it |
|---|---|---|
| `core` | PC and device | Everything the base decides. `no_std`, no allocation, no `unsafe` |
| `kit_core` | PC and device | What an automation says, when it acts, how it is stored |
| `heater_core` | PC and device | The messages and orders of the heater |
| `screen` | PC and device | Drawing for the display of the ATOMS3R |
| `firmware` | device only | The base (library `sbl_base`) and one binary per app |

A crate is a Rust package. `no_std` means "without the Rust standard library", as is common on small devices. "No
allocation" means that memory use is fixed and cannot grow.

The rule is: logic that needs no hardware goes into one of the first four crates, where `cargo test` checks it on a PC in
seconds. `firmware` only connects that logic to the hardware. All `unsafe` code is in `firmware/src/sys.rs`.

## What the base promises

The app decides what to do. The base makes sure that it is done safely. An app cannot switch these rules off:

- **A timed ON is always turned OFF again.** Before sending an ON command, the base stores which plug it must
  turn OFF later.
  After a restart or a power cut it turns them OFF first, and it keeps trying until the plug is confirmed OFF.
- There is one exception: the function `switch_on` turns a plug ON without a time limit. The base does not turn that plug
  OFF later. The app or a person must do it.
- **Only permitted plugs are operated.** A plug must be listed in `SBL_PLUGS` at build time. In apps that let people choose
  (`App::choose`), it must also be selected on the web page. The same rules apply to Bots (`SBL_BOTS`).
- **Automatic actions are limited.** For each plug or Bot, an app must wait 10 seconds after the last ON or press, and may
  turn it ON or press it at most 30 times an hour (`core/src/limit.rs`). These limits do not apply to OFF, or to a person who
  uses the button or the web page.
- **BLE and switching go on without Wi-Fi.** They start before Wi-Fi and do not wait for it.
- **It restarts itself** when free memory stays low, once a day at 3:00, and when a thread that is watched hangs (`core/src/restart.rs`, and the
  watchdog, a hardware timer that restarts the device).

## What happens, step by step

SwitchBot devices broadcast their state every few seconds in short BLE messages called *advertisements*. No connection is
needed to read them.

1. **Receive.** `control.rs` receives an advertisement. `core/src/adv.rs` decodes it. `core/src/table.rs` keeps the latest
   values of up to 16 devices. Devices in use always keep their place, even if many of your neighbours' devices are in range.
2. **Decide.** About every 2 seconds the base calls the app's function `decide(devices, plugs, now)`.
3. **Ask.** The app may call `plugs.start(mac, time, now)`. The base refuses this unless a recent advertisement says that the
   plug is OFF. So a plug that a person turned ON is left alone.
4. **Send.** The base stores "I must turn this plug OFF", then connects and sends the command (`switch.rs`).
5. **Confirm.** The plug's next advertisements show whether it worked. `core/src/history.rs` records what happened and why.

`core/src/pulse.rs` keeps the state of each plug:

| State | Meaning | Next |
|---|---|---|
| `Idle` | The base has nothing to do for this plug | `Starting`, when an ON is asked for |
| `Starting` | Sending ON | `On` when the plug answers. `Stopping` after 3 tries without an answer, to be safe |
| `On` | ON, and the time is running | `Stopping` when the time is up or an OFF is asked for. `Idle` if a person turned it OFF |
| `Stopping` | Sending OFF and checking the result | `Idle` when the plug is confirmed OFF, or when it answers OFF 3 times but still says ON: then a person is turning it ON again |

Times are in seconds since the device started. For the time of day, use `sbl_base::clock()`. It returns `None` until the
clock has been set, by a time server or on the web page. It runs in UTC. `core/src/zone.rs` turns that into local time, with
the time zone from the settings (Japan if none is chosen). The web page works out the rules for summer time from what the browser knows.

When summer time begins, what was set for the hour that is left out comes right after it. If a span or a time for turning OFF also
lies in that hour, it may be left out. When summer time ends, a set time does not come twice, but a span that begins in the repeated
hour begins twice: a Bot with such a span is pressed twice.

## The clock

The device asks a time server on the internet (SNTP, a simple form of NTP). `core/src/asking.rs` decides which server to ask and
when, `core/src/sntp.rs` makes the question and checks the answer, and `clock.rs` sends one packet for each question. We do not use
ESP-IDF's SNTP client, because it retries on its own and does not tell us when a server refuses.

Whom it asks is a setting (`ntp`, see `core/src/time_source.rs`): the servers in `TIME_SERVERS`, only the server that people named,
or nobody. If their server does not answer, no other is asked. While no server answers, or nobody is asked, the web page can set
the clock (`/api/clock`). A server that answers later wins.

| When | What happens |
|---|---|
| After a power cut | It asks as soon as Wi-Fi connects. If no server answers, it makes 6 quick tries in total, then slows down |
| After another server was chosen | It asks at once |
| After any other orderly restart (such as at 3:00) | The clock keeps running (if already set). It asks after 5 to 60 minutes, so devices do not all ask at once |
| After a crash or hang | The clock may be wrong, so it is cleared. It asks after 1 to 3 minutes |
| After an answer | It asks again after 12 hours. If that fails, it tries the other servers; if none answers, it waits an hour |
| When a server refuses (`DENY`, `RSTR` or `RATE`) | That server is skipped for 24 hours, or until the next restart |

While the clock is not set, conditions with a day or a time answer "cannot tell". A timed ON does not need the clock. If the clock
is less than 10 seconds off, it runs a little faster or slower until it is right, so it does not jump back over the start of an
automation.

`clock` in `/api/status` shows `from` (`auto`, `own` or `off`), and the `state`: `unknown`, `kept` (from before the restart), `confirmed`, or `unconfirmed` (the clock is
running, but no server answers). `asked` is how many times it has asked since boot, `failed` how many of the
last questions in a row had no answer, and `age` (present once an answer has arrived) is the seconds since the last answer.
`utc` (present while the clock is set) is the clock itself, in seconds since 1970. `byHand` says that it was set on the page, `settable` that it can be.

Before you put another server into `TIME_SERVERS` (in `firmware/src/clock.rs`), read its rules. `pool.ntp.org` does not allow
products to use it as their default, and `ntp.nict.jp` allows at most 20 requests an hour on average. Name the server in
`web/*/privacy.html`, too.

## Threads and locks

| Thread | What it does | Stack |
|---|---|---|
| main | Starts everything, then looks after Wi-Fi and the clock | 10 KB |
| `ble` | Repeats: receive for 2 seconds, call `App::decide`, send at most one command | 7 KB |
| HTTP server | The web page and `/api/...` | 7 KB |
| `ui` | Button, LEDs, display and motion sensor. Calls `App::idle`, `button` and `moved` | small |
| `app` | `App::task`, if the app has one | set by the app |

While the device waits for its first Wi-Fi settings, there is one more small thread, `dns`.

The device can connect to only one plug or Bot at a time. If several commands are waiting, the order is:

1. an OFF that is sent for the first time
2. an ON
3. an OFF that has failed before (after waiting for a few other commands, it moves to the front)
4. a press of a Bot

**Avoid deadlocks.** The base calls `decide` and `keeps` while it holds its internal lock (a mutex that protects shared data).
A function that needs the same lock would wait forever, and the device would hang.

| Inside `decide` and `keeps` | |
|---|---|
| OK | In `decide`: its arguments `devices` and `plugs` (`plugs.start`, `plugs.off`, `plugs.view`, ...). `keeps` gets only a MAC |
| OK | `uptime_s`, `clock`, `allowed`, `setting` |
| **Never** | `sbl_base::start`, `off`, `stop`, `view`, `device` and the other functions that read or change devices |

If your app has its own mutex and `decide` locks it, do not hold that mutex while you call a function of the "Never" row.
Otherwise two threads can take the two locks in opposite orders and wait for each other forever.

## The KIT

In the code, one automation is called a **row**. There is at most one row for each plug or Bot, and four in total.

| File | What |
|---|---|
| `kit_core/src/row.rs` | The content of a row: conditions, duration, limits. Also how it is sent by the web page and how it is stored |
| `kit_core/src/engine.rs` | Decides what to do for a row now. The tests at the end simulate a house, including power cuts |
| `kit_core/src/time.rs` | Days and hours |
| `kit_core/src/report.rs` | The message to a server of your own |
| `firmware/src/kit/main.rs` | The `App` of the KIT |
| `firmware/src/kit/condition.rs` | Storage, `/api/rule`, and the link between the engine and the base |
| `firmware/src/kit/target.rs` | What the button, lifting and shaking do |
| `firmware/src/kit/rules.js` | Web page: the automations and their editor |
| `firmware/src/kit/zone.js` | Web page: the time zone of the browser, as a rule for the device |
| `firmware/src/kit/page.js` | Web page: everything else |
| `firmware/src/kit/server.js` | Web page: sending to a server of your own, with its texts |
| `firmware/src/kit/text.js` | Web page: most texts, in Japanese and English |

If you change the engine, please keep these principles:

- **Manual control always takes priority.** After a person turns a plug OFF, the row does not turn it ON again until its
  conditions have been false at least once. Example: the row says "ON above 28 °C", the room has 30 °C, and a person turns the fan
  OFF. It stays OFF until the room has been cool once. After that the row works as before.
- **Conditions answer yes, no or "cannot tell".** If a sensor is not heard, the answer is "cannot tell", and
  nothing is turned ON.
- **What stays ON needs an end that can come.** If a set time should end it, it is not turned ON without a clock. If that time
  passed while the power was out, or there is no clock for an hour, it is turned OFF.
- **Store first, then send.** What must survive a restart is stored before the command is sent. But write only when
  something changed, because flash memory wears out.

## The web page and its API

> **Warning:** there is no password. Anyone on the home network can operate the device. Do not make it reachable from the
> internet.

The web page is one HTML file and a few scripts. `firmware/build.rs` joins the source files (`/*include file*/`),
compresses them, and gives each script a version number, so that browsers download a script again only after it changed.
Each compressed file must stay below 24 KB. While the device sends a file, other requests such as "turn off" must wait.

The web page reads `/api/status` every few seconds and shows what it finds there. Your own programs can use the same API:

| Path | Method | Body | Notes |
|---|---|---|---|
| `/api/status` | GET | | The whole state: devices, active timers, memory, and the fields of the app |
| `/api/log` | GET | | The last 20 events |
| `/api/on` | POST | `plug=<mac>&secs=<10-3600, or 0 for no limit>` | |
| `/api/off` | POST | `plug=<mac>`, or empty for all that the base has to turn OFF | |
| `/api/press` | POST | `bot=<mac>` | |
| `/api/name` | POST | `mac=<mac>&name=<text>` | An empty name removes it |
| `/api/choose` | POST | `mac=<mac>&use=on`, `off` or `first` | Only in apps that let people choose |
| `/api/clock` | POST | `utc=<seconds since 1970>` | Refused while a server tells the time. Not stored |
| `/api/settings` | GET, POST | one `key=value` per line | Saving restarts the device |
| `/api/art` | POST | `look=`, `season=`, `pet=`, `art=`, `pace=`, `number=` or `pics=` | What the LEDs and the display show |
| `/api/picture?on=1&i=0` | POST | 32,768 bytes, see [pictures.md](pictures.md) | ATOMS3R only |
| `/api/picture?on=1&i=0` | GET | | A small copy: 64 x 64 dots, each two bytes as above. `X-Fix: 1` if its colors were adjusted |
| `/api/message` | GET | | KIT only. The next message to a server of your own, also if none is set |
| `/api/try` | POST | | KIT only. Sends that message now, and answers `<boot> <number>`. It is done once `/api/status` has the same `boot` and at least this number in `cloud.tries`. `cloud.tryCode` is the HTTP status (0: no answer) |
| `/api/rule` | POST | see `Row::parse_form` | KIT only |

`<mac>` is the Bluetooth address of a device: 12 hex digits without separators. Every POST needs the header `X-SBL: 1`.
This prevents other web sites from sending requests through your browser.

```sh
curl http://switchbot.local/api/status
curl -H 'X-SBL: 1' -d 'plug=001122334455&secs=600' http://switchbot.local/api/on
```

## What is stored

Settings survive a restart in NVS, a small key-value store in flash memory. All keys are in the namespace `sbl`.

| Owner | Keys | Content |
|---|---|---|
| base | `names`, `choice`, `botkey`, `wifi` | Names of devices, what may be operated, the password of a Bot, Wi-Fi |
| base | `held` | The plugs that the base must turn OFF |
| base | `setup` | There only during a restart into the Wi-Fi setup |
| base | `s.` + name | The settings of the base and of the app |
| base | `art`, `look`, `season` | The pictures that were chosen, for the LEDs and for the display, and the season if it is fixed |
| KIT | `rows`, `runs`, `runszone` | The automations, their state, and the time zone that belongs to it (`rule` is from an old version) |

An app stores its own values with `Store::save_blob` and reads them with `Store::blob`. After an update, your code will read
bytes that an older version wrote. So check everything you read, and return `None` for what you do not understand.

## Limits

| What | Limit | Defined in |
|---|---|---|
| Plugs, Bots | 3, 1 | `core/src/choice.rs`, `firmware/src/control.rs` (`PLUGS`) |
| Automations | 4, each with 3 conditions for ON and 2 for OFF | `kit_core/src/row.rs` |
| Devices in the list | 16 | `firmware/src/control.rs` (`MAX_DEVICES`) |
| A timed ON | 10 seconds to 60 minutes, may be extended | `core/src/pulse.rs` |
| Firmware size | 1.9 MB, 3.8 MB on the ATOMS3R | `firmware/partitions.csv`, `partitions-s3r.csv` |
| Free memory (KIT, ATOM Matrix) | about 100 KB, and about 80 KB with several browsers | `/api/status` shows it |

Firmware is updated over USB. There is no update over Wi-Fi.
