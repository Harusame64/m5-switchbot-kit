# switchbot-local

**English** ｜ [日本語](README.ja.md)

**Automations for SwitchBot devices on one small M5Stack device, without a cloud and without a PC.** It reads SwitchBot
thermometers and sensors over Bluetooth, operates Plug Minis and Bots, and is set up on a web page in your home network.

![The web page: devices, automations, and editing one](docs/images/page-en.png)

This is an unofficial project. It has no connection to SwitchBot or M5Stack.

> **Please read before you use it**
>
> - Do not use it for things that are dangerous when they run unattended, such as electric heaters with a glowing element.
> - Do not use it for security or safety. BLE advertisements are not signed, so somebody nearby can send false values.
> - There is no password. Everybody on your home network can operate the device. Do not make it reachable from the internet.
> - It comes without any warranty. See [LICENSE](LICENSE).

## What it can do

- **Automations without programming.** For example "when the living room is above 28 °C, turn the fan on for 10 minutes", "turn
  the light on while somebody moves and it is dark", or "press the Bot at 7:00 on weekdays".
- **It is careful.** A timed ON is always turned OFF again, also after a power cut. It does not switch back and forth near a
  limit. What a person switched by hand has priority.
- **It works without the internet.** The automations go on even without Wi-Fi. Only the time of day comes from the network.
- **Small pictures** on the LEDs or the display show what is going on. The display has scenes that follow the season:

  ![The room and the game in spring, summer, autumn and winter](docs/images/seasons.gif)

- **The web page** is in English and Japanese, and made for phones.

## What you need

| | |
|---|---|
| The device | M5Stack **ATOM Matrix**, or **ATOMS3R** (with a display). You have another ESP32 board? [See below](#other-esp32-boards) |
| To read | SwitchBot Meter, Meter Plus, Outdoor Meter, Contact Sensor |
| To operate | SwitchBot Plug Mini (Japan and US versions), Bot in press mode |
| For building | Linux, or Windows with WSL. macOS is not tested yet. There are no finished files to download yet |

The limits: 3 plugs, 1 Bot, 4 automations. The time zone is fixed to Japan for now
([how to change it](docs/customizing.md#small-changes-to-the-kit)).

## Start

1. [Build and flash](docs/customizing.md#build-and-flash) the firmware.
2. The device opens a Wi-Fi network called `switchbot-local`. Join it with your phone and enter your home Wi-Fi.
3. Open <http://switchbot.local/>, add your plug, and create an automation. Try it with a lamp first.

On the device itself:

| Do this | What happens |
|---|---|
| Press the button | Switches your first plug ON or OFF |
| Lift it | Shows the state of the plug for 10 seconds |
| Shake it back and forth three times | Goes to the next plug or Bot. Press the button to operate it |
| Hold the button for a second | Shows the address of the web page |

## Other ESP32 boards

There is a build for common boards with the original ESP32 and 4 MB of flash (`SBL_BOARD=devkit`). It uses only the BOOT button
(GPIO0), and everything else happens on the web page. We do not own such a board: we have only run this build on an ATOM Matrix.
**If you try it, please tell us in an issue whether it worked, and on which board.**

Without LEDs, the password for the first setup is shown only on the serial port:
[how to read it](docs/customizing.md#boards-without-leds).

Other chips need changes: [another board](docs/customizing.md#another-board). The ESP32-S2 cannot be used, because it has no Bluetooth.

## Change it

- [Architecture](docs/architecture.md): how the software is built
- [Customizing](docs/customizing.md): how to change it, or write an app of your own

There are two apps in this repository. The **KIT** is the one described here. The **heater** (`firmware/src/heater`) is an example of
a device that does what a server says. The server is not part of this repository.

## License

[MIT](LICENSE). The file `firmware/src/bmi270/init.bin` is from Bosch Sensortec and has [its own license](firmware/src/bmi270/LICENSE)
(BSD-3-Clause).
The firmware contains more software of others: [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

SwitchBot and M5Stack are trademarks of their owners.
