# Customizing

To use the KIT, you need nothing from this page: [write it from your browser](https://harusame64.github.io/m5-switchbot-kit/). To show
[pictures of your own](pictures.md) on the ATOMS3R, you need no programming either.

This page is for people who want to change the program. Before you change something, read [architecture.md](architecture.md). It explains the words used here.

| I want to ... | Read |
|---|---|
| build the KIT myself, without changes | [Build and flash](#build-and-flash) |
| change a default value, a text or a color | [Small changes](#small-changes-to-the-kit) |
| add a new type of condition | [A new condition](#a-new-condition) |
| read another SwitchBot device | [Another device](#another-switchbot-device) |
| build something that the KIT cannot do | [An app of your own](#an-app-of-your-own) |
| use it from another program or a server | [Using it from outside](#using-it-from-outside) |
| run it on another board | [Another board](#another-board) |

## Build and flash

You need these tools:

| Tool | What it is for |
|---|---|
| Rust, and `espup` | Rust compiler for the ESP32. Run `cargo install espup`, then `espup install --targets esp32,esp32s3` |
| `ldproxy` | Linker helper (`cargo install ldproxy`) |
| What ESP-IDF needs | ESP-IDF is the development kit of the chip's maker. The build downloads it, with CMake and Ninja. **Linux:** the packages listed in Espressif's "Get Started" guide. **macOS:** the Xcode command line tools (`xcode-select --install`) and Python 3 |
| `espflash` | Writes the firmware to the device over USB (`cargo install espflash`) |

Have about 10 GB of free disk space (on Windows, inside WSL).

- **Linux:** this is where we build.
- **macOS:** the build works, but we have not flashed a device from there yet.
- **Windows:** install everything except `espflash` inside WSL (Linux for Windows). Build there, and flash from Windows. That is how
  we work.

**1. Say which plugs may be operated.** Create the file `local.env` in the top folder of the repository. Git ignores it.

```sh
SBL_PLUGS=any
SBL_BOTS=any
```

`any` permits every plug in range, including your neighbours'. The KIT still operates only the plugs that you add on its web
page. It is safer to list only your own devices by their Bluetooth addresses (MAC). You find these in the SwitchBot app, or later in
`http://switchbot.local/api/status`:

```sh
SBL_PLUGS=001122334455,66778899aabb
```

If `SBL_PLUGS` is missing, no plug can be operated. If the file is missing, the build stops.

**2. Build.** The first build takes much longer, because it also builds ESP-IDF.

| Device | On Linux and macOS | From Windows |
|---|---|---|
| ATOM Matrix | `./build.sh` | `wsl bash ./build.sh` |
| ATOMS3R | `SBL_BOARD=s3r ./build.sh` | `wsl env SBL_BOARD=s3r bash ./build.sh` |
| Another board with an ESP32 | `SBL_BOARD=devkit ./build.sh` | `wsl env SBL_BOARD=devkit bash ./build.sh` |

**3. Flash.** Connect the device over USB.

```sh
cd firmware
espflash flash --partition-table partitions.csv target/sbl-firmware.elf        # ATOM Matrix
espflash flash --partition-table partitions-s3r.csv --flash-size 8mb target/sbl-firmware-s3r.elf # ATOMS3R
espflash flash --partition-table partitions.csv target/sbl-firmware-devkit.elf # another board with an ESP32
```

Flashing keeps your settings, names and automations.

**4. Connect it to your Wi-Fi.** A new device opens its own Wi-Fi network, such as `m5-switchbot-kit-matrix`. It shows the password on its LEDs
or display. Join this network with your phone and enter your home Wi-Fi. Then open <http://switchbot.local/>.

### Boards without LEDs

A board built with `SBL_BOARD=devkit` cannot show the password of its Wi-Fi network. It writes the password to the serial port. Run
`espflash monitor` and restart the board (button EN or RST). Look for this line:

```
setup mode: join Wi-Fi 'm5-switchbot-kit-esp32' with password ... and open http://.../
```

To enter another Wi-Fi later, restart the board and then, within 4 seconds, hold the BOOT button for a second. Do not hold it
*during* the restart: the chip would then wait for a new program. Holding the button for 6 seconds, as on the ATOMs, does not
start the setup on these boards.

On many boards the USB chip also controls the line of the BOOT button. If you leave a serial monitor open, it may act like a press.

### Files to give away

`release.env` holds no private settings. Build with it for each device, and then pack the files:

```sh
SBL_ENV=release.env ./build.sh                    # and again with SBL_BOARD=s3r and SBL_BOARD=devkit
tools/release.sh                                  # on Windows in Git Bash, not in WSL
```

This makes two files per device in `dist/`: one for the first time, and one that ends in `-update` and keeps the settings
([how to write them](install.md)). It stops if it finds a folder name of your computer or a value of your `.env` files in them.

If you change the dependencies, make `THIRD-PARTY-LICENSES.txt` again with `tools/licenses.sh`.

## Check a change

```sh
cargo test --workspace        # seconds, no device needed
./build.sh clippy
./build.sh
```

Flash it, use it for a while, and then look at two values in `http://switchbot.local/api/status`:

- `heapMin`: the lowest amount of free memory since the start, in bytes. If free memory stays below 36,000 (`HEAP_FLOOR`),
  the device restarts itself.
- `stack`: the lowest amount of free stack of five threads, in bytes: main, BLE, HTTP server, `ui`, `app`. Less than about 500
  is too little. 0 means "not measured yet" or "no such thread".

**Test new automations with a lamp first, not with a heater.**

## Small changes to the KIT

| To change | Edit |
|---|---|
| Default margin of temperature and humidity; longest time ON without a break | `MARGIN_C`, `MARGIN_H`, `CAP_H` in `kit_core/src/row.rs` |
| How often an app may switch (all apps) | `MAX_PER_HOUR`, `GAP_S` in `core/src/limit.rs` |
| What a new automation contains at first | `edit` and `fresh` in `firmware/src/kit/rules.js` |
| Texts on the web page, Japanese and English | `firmware/src/kit/text.js` (about a server of your own: `server.js`) |
| Colors and layout of the web page | `firmware/src/ui_web/base.css` |
| What the button, lifting and shaking do | `firmware/src/kit/target.rs` |
| Which servers are asked for the time | `TIME_SERVERS` in `firmware/src/clock.rs`, and `web/*/privacy.html` (see [the clock](architecture.md#the-clock)) |
| Time zone before anybody chooses one | `DEFAULT_ZONE` in `firmware/src/settings.rs`, and `zones` in `firmware/src/kit/page.js` |

The *margin* (hysteresis) is a small buffer. It keeps a plug from switching ON and OFF again and again near a limit. With
"below 20 °C" and a margin of 0.5 °C, the condition begins below 20.0 °C and ends at 20.5 °C.

If you change a default value in Rust, change it in `rules.js`, too. Existing stored automations keep their
margin. For the other two defaults (longest time ON without a break, and switches per hour), existing automations use the new
default, unless a custom value was set.

**Careful with smaller limits.** If you lower `MAX_PER_HOUR` or the second number of `CAP_H` below a value that is already stored,
the device cannot read any stored automation. Then you must create them again. The ranges are also written in `rules.js`.

Error messages of the device are written in Japanese in the Rust code. The table `ANS` in `text.js` translates them to
English. If you add a message, add its translation there.

### A new LED picture

Each picture is a function in `core/src/art.rs`. It calculates the color of each LED from its position and the time. The easiest
way is to copy what an existing picture does, for example `Digit`:

1. Add it to `Art` with the next free number, then to `ALL`, `name` and `Painter::paint`. Do not change the existing
   numbers, because the number of the chosen picture is stored.
2. Add its preview to `firmware/src/ui_web/led.js`, and its name and description to `gallery.js`.

No color value may be above `MAX` (20 of 255). Otherwise the device gets hot when all LEDs are on.

### A new picture for the display

The scenes of the ATOMS3R (room, game, tank, train, rabbits, anime) are in `screen/src/look.rs`, `look/` and `anime.rs`.
They are drawn anew for every frame, from the time, the temperature and the state of the plug. You can see them without a device.
This writes a picture file for each scene to the folder `shots`:

```sh
mkdir shots
SBL_SHOTS=$PWD/shots cargo test --release -p sbl-screen
```

1. Add it to `Look` in `core/src/screen.rs`: with the next free number, in `ALL` and in `name`.
2. Draw it in `screen/src/look.rs`.
3. Add its name to the page: `firmware/src/kit/page.js` and `text.js`.

The time for one frame is `drawUs` in `/api/status`. Our scenes need about 40 ms.

## A new condition

Example: a condition "the plug uses more than 50 watts". Work through the files in this order, and run the tests after each step.

1. **`kit_core/src/row.rs`: what the condition says, and when it is true.**
   - Add a variant to `Cond`, for example `Power { plug: Mac, watts: u16, margin: u8 }`. Add a field for the
     measured power to `Reading`.
   - In `Row::uses`, add the plug, so that it always stays in the device list.
   - In `Cond::is_ok`, accept only sensible values, for example 1 to 1500 watts. Refuse the plug that the row itself
     operates.
   - In the function `test`, compare the measured power with the limit. Return `Some(true)` or `Some(false)`. Return `None`
     ("cannot tell") if the value is too old.
   - In the function `cond`, read the text that the web page sends, for example `power:001122334455:50`.
   - In `to_bytes` and `from_bytes`, store it under a new type number. Do not change the existing numbers. Each condition is
     stored in 11 bytes. Use only the first 10, because the last byte of the first condition holds something else (`STAY_REST`).
   - Power goes up and down all the time, so the plug could switch again and again. Use the margin for `Ask::Keep`, `Ask::Again`
     and `Ask::OverMargin`, and set `rest_needed` in `Row::new`, so that there is always a pause (cooldown) after OFF.
     Temperature does the same.
   - Add the new condition to the tests `form_and_bytes`, `bad_forms_are_refused` and `answers`.
2. **`kit_core/src/engine.rs`**: usually no change. If your condition can end or
   repeat an ON in a new way, add a test with `World`, the simulated house.
3. **`firmware/src/kit/condition.rs`**: in `decide`, copy the measured value into `Reading`. In `write_cond`, write the condition as
   JSON for the web page.
4. **`firmware/src/kit/rules.js`**: teach the web page about it.

   | Function | What it does |
   |---|---|
   | `tst` | Is the condition true now? Must give the same answer as `test` in Rust |
   | `val`, `num` | The measured value, and a value with its unit |
   | `cur` | Shows the current value |
   | `txt`, `hint` | Describe the condition in words, and what the row is waiting for |
   | `fresh` | Creates a new condition with its default values |
   | `ced` | Shows the input fields |
   | `paintForm` | Shows the form. Do not allow a pause of 0 here, because Rust refuses it |
   | `put1` | Creates the text that is sent to the device |

5. **`firmware/src/kit/text.js`**: add the texts in both languages.

If you later flash an older version of the firmware, it does not know your new type number. In that case, it cannot read any stored
automations, reports this on the web page, and does not run them.

## Another SwitchBot device

`core/src/adv.rs` decodes the BLE advertisements. The comment at the top of the file describes the bytes.

1. Add the code of the model to `Model`, and to its functions `from_code`, `kind` and `label`.
   Add a new `Kind` if no existing one fits. The compiler then shows you the other places that need it.
2. Decode its bytes into `Service`, and copy them to a new field of `Device` in `core/src/table.rs`. In `Table::observe`, also
   add the field to `value = ...`. Otherwise its age (`value_s`) is wrong. Return `None` for
   values that are not possible. Add a test with bytes that you recorded from the real device.
3. Add the values to `/api/status`, in the function `device_json` in `firmware/src/web.rs`.

This works only for devices that broadcast their values without encryption. Locks and other devices with encrypted commands are
not supported.

## An app of your own

The KIT is one app on the base. You can write another one and use it instead. An app is a `static APP: App`, a struct that is
filled with functions. [`firmware/examples/fan.rs`](../firmware/examples/fan.rs) is a complete example of about 120 lines: it
turns a fan ON while a room is too warm. It has settings and a small web page (`fan.html`).

```sh
./build.sh example fan                 # From Windows: wsl bash ./build.sh example fan
cd firmware
espflash flash --partition-table partitions.csv target/example-fan.elf
```

For the ATOMS3R, build with `SBL_BOARD=s3r` as above. The file is then `target/example-fan-s3r.elf`.

Open <http://switchbot.local/settings> (the fixed texts there are in Japanese), choose the thermometer and the plug, and set the
temperature. The plug must be permitted in `SBL_PLUGS`.

To start your own app, copy `fan.rs` and `fan.html` in `firmware/examples`. Change the file name in `include_bytes!("fan.html")`, and
build it with its new name.

| Field of `App` | What to put there |
|---|---|
| `init` | Runs once at the start. Read your stored values here. The stack is small, so put large buffers on the heap |
| `decide` | Your decision. Called about every 2 seconds. It must return at once, without waiting for anything |
| `keeps` | Returns `true` for the devices that your app needs, so that they always stay in the list |
| `status` | Adds your own fields to `/api/status`. Each one starts with a comma, for example `,"limit":280` |
| `page`, `scripts` | The web page, as plain HTML or as gzip made by `build.rs` |
| `routes`, `handlers` | Your own API paths, and how many there are. Use `sbl_base::change` for requests that change something |
| `settings` | The values that people can change at `/settings` |
| `choose` | `None`: every plug in `SBL_PLUGS` may be operated. `Some`: a plug must also be selected on your web page, with `/api/choose` |
| `task` | A separate thread for slow work, for example talking to a server. See below |
| `idle` | Draws the picture on the LEDs or the display |
| `button`, `moved` | What happens when someone presses the button, lifts or shakes the device. Without `button`, a press shows the address |

A `task` runs in an infinite loop. Call `watch_this_task` once before the loop, and call `feed` on every iteration. If `feed` is
not called for 60 seconds, the device assumes that the thread is frozen and restarts.

Advice for `decide`:

- **Check the age of each value.** `now - device.value_s` is the age in seconds. Do not act on old values.
- **Use short ONs and extend them**, instead of one long ON. If your code stops, the plug goes OFF by itself.
- **Use a margin** between ON and OFF, so that the plug does not switch again and again near the limit.
- **Respect people.** `plugs.ended_by_person(mac)` is `true` if someone ended the last timed ON by hand or with the SwitchBot app.
  For "turn off" on the web page or with the button, check `plugs.asked_off(mac)` while the plug is `Stopping`. A restart forgets
  both. `fan.rs` shows how to use them.
- **`plugs.start` may return `false`.** This is normal, for example when the state of the plug is not known yet. Try again the
  next time.

If your decision needs more than a few lines, put it into a crate of its own, like `kit_core`. Then you can test it on a PC.

To turn an example into a permanent program, add a `[[bin]]` section to `firmware/Cargo.toml`, as for `sbl-heater`, and add its name
to the last loop in `build.sh`.

**Never let two devices operate the same plug.** One would undo what the other does. Give each device its own `SBL_PLUGS`.

## Using it from outside

Perhaps you do not need to change the firmware at all.

- **From a program at home:** use the API in [architecture.md](architecture.md#the-web-page-and-its-api). Give every ON a time
  (`secs`), so that the plug goes OFF even if your program stops.
- **Send data to your own server:** the KIT can send its measurements and events once a minute. Enter the address and the token in
  the settings of the KIT. By default it accepts only certificates signed by Amazon Root CA 1, so the server is normally on AWS. For
  another server, set `SBL_HEATER_CA` in `local.env` to the full path of its root certificate (PEM file) and build again. The settings
  show the next message, and can send it at once. It is made in `kit_core/src/report.rs`:

  ```json
  {"v":1,"host":"switchbot","uptime_s":600,"seq":3,
   "devices":[{"mac":"001122334455","name":"Living","age_s":3,"rssi":-60,"battery":90,"temp":21.3,"hum":35}],
   "log":[{"mac":"66778899aabb","what":"on","why":"page","ago_s":13}]}
  ```

- **Let a server decide:** see the heater app in `firmware/src/heater` and `heater_core`. It turns the plug ON for 15 minutes and
  extends this time with each answer of the server. If the server is gone, the plug goes OFF.

## Another board

The differences between the ATOM Matrix and the ATOMS3R are in `firmware/src/board.rs` (pins) and `lcd.rs` (display). The compiler
chooses with `cfg(esp32)` and `cfg(esp32s3)`. `cfg(devkit)` stands for common boards with an ESP32: the BOOT
button and nothing else. For a new board, add its pins there and a case in `build.sh`. It may also need its own `sdkconfig` file
(options of ESP-IDF). The chip must have BLE. Chips with a RISC-V processor (such as the ESP32-C3) also need another compiler target in `build.sh`.
