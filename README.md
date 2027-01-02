# m5-switchbot-kit

**English** ｜ [日本語](README.ja.md)

**Automations for SwitchBot devices on one small M5Stack device, without a cloud and without a PC.** It reads SwitchBot
thermometers and sensors over Bluetooth, operates Plug Minis and Bots, and is set up on a web page in your home network.

![The web page: devices, automations, and editing one](docs/images/page-en.png)

This is an unofficial project. It has no connection to SwitchBot or M5Stack.

## What it can do

- **Automations without programming.** For example "when the living room is above 28 °C, turn the fan on for 10 minutes", "turn
  the light on while somebody moves and it is dark", or "press the Bot at 7:00 on weekdays".
- **Safe defaults.** A timed ON is always turned OFF again, even after a power cut. A plug does not switch back and forth near a
  limit. When a person switches a plug by hand, that has priority.
- **It works without the internet.** The automations go on even without Wi-Fi. Only the time of day comes from the
  internet. After power is lost, automations with a day or time wait until the device gets the time again.
  You can choose your own time server, or set the clock from the web page.
- **Small pictures** show what is going on, on the LEDs (ATOM Matrix) or the color display (ATOMS3R). The display has scenes
  that follow the season: a room, one that looks like an old video game, a fish tank, the window of a train, rabbits on a hill, and an anime girl.
  You can also [show pictures of your own](docs/pictures.md).

  ![Three ATOMS3R with the room, the game and the anime girl](docs/images/atoms3r.png)

  ![The room, the rabbits, the fish tank and the train in spring, summer, autumn and winter](docs/images/seasons.gif)

- **The web page** is in English and Japanese, and made for phones.

> **Please read before you use it**
>
> - Do not use it for things that are dangerous when they run unattended, such as electric heaters with a glowing element.
> - Do not use it for security or safety. The Bluetooth messages of the sensors carry no proof of who sent them, so somebody nearby can send false values.
> - There is no password. Everybody on your home network can operate the device. Do not make it reachable from the internet.
> - It comes without any warranty. See [LICENSE](LICENSE).

## What you need

| | |
|---|---|
| The device | M5Stack **ATOM Matrix** (25 LEDs), or **ATOMS3R** (color display). Do you have another ESP32 board? [See below](#other-esp32-boards) |
| To read | SwitchBot Meter, Meter Plus, Outdoor Meter, Contact Sensor |
| To operate | SwitchBot Plug Mini (Japan and US versions), Bot in press mode |
| To install | Chrome or Edge on a computer, and a USB cable that carries data. There is nothing to build |

The limits: 3 plugs, 1 Bot, 4 automations ([where they are set](docs/architecture.md#limits)).
The time zone is Japan until you choose yours under **Settings** → **This device**. It follows daylight saving time.

## Start

1. Open the [install page](https://harusame64.github.io/m5-switchbot-kit/en/install.html) and write it from your browser. You can also
   [download a file and write it yourself](docs/install.md), or
   [build it yourself](docs/customizing.md#build-and-flash).
2. The device opens a Wi-Fi network whose name ends in the model, such as `m5-switchbot-kit-matrix`, and shows its password on the LEDs or the display. Join it with your
   phone and enter your home Wi-Fi.
3. Go back to your home Wi-Fi with your phone. Open <http://switchbot.local/>, add your plug, and create an automation. Try it with a lamp first.
   From the second device on, the name changes by itself to `switchbot-2.local`, `switchbot-3.local` and so on. Keep the first
   device on while you set up the next one. Not sure which one it is? Shake the device back and forth three times to see its IP
   address, and open that in the browser. (Once you have chosen what it operates, those come first and the address comes last.) A
   board without LEDs and display writes its name to the USB serial output.

On the device itself:

| Do this | What happens |
|---|---|
| Press the button | Operates your first device: switches a plug ON or OFF, or makes a Bot press. While another one shows after a shake, operates that one |
| Lift it | ATOM Matrix: shows the state of the plug for 10 seconds. ATOMS3R: turns the display back on if it went off |
| Shake it back and forth three times | Chooses what the button operates. Each time it goes on to the next plug or Bot, and at the end it shows the IP address. Once more goes back to the usual picture |
| Hold the button for a second | Shows the address of the web page |
| Hold the button for 6 seconds | Starts the Wi-Fi setup again, for a new router or another place. Let go earlier to cancel. The old Wi-Fi is kept until the new one works, and your settings stay. As with any restart, what the device turned on may go off for now. Holding the button while you connect the power does the same |

If you use more than one device, **let only one of them operate each plug**. The name of a device
(`http://name.local/`) can be changed in its settings.

### Fixed IP address

You only need this if you open the page by its IP address, for example because `switchbot.local` does not work on your phone. There are two ways:

- **On the router** (safer): look for "DHCP reservation" or "static DHCP" in its settings, and enter the MAC address of the device. You can find
  the MAC address under **Settings** → **This device**.
- **On the device**: turn on **Fixed IP address** under **Settings** → **This device**. The current address is filled in, and you can simply save it. To be sure
  that no other device ever gets it, change the last number to one outside the range that your router gives out ("DHCP range").

The device still asks the router first. If the address is in use by another device or does not belong to your network, for example after you
changed your router, it works with the address from the router, and the page tells you. Where `.local` names work, you can still open the page by its name.

## Other ESP32 boards

There is a build for common boards with the original ESP32 and 4 MB of flash (`SBL_BOARD=devkit`). It uses only the BOOT button
(GPIO0), and everything else happens on the web page. We do not own such a board: we have only run this build on an ATOM Matrix.
**If you try it, please tell us in an issue whether it worked, and on which board.**

Without LEDs, the password for the first setup is shown only on the serial port:
[how to read it](docs/install.md#2-write-it), [how to start the setup again](docs/customizing.md#boards-without-leds).

Other chips need changes: [another board](docs/customizing.md#another-board). The ESP32-S2 cannot be used, because it has no Bluetooth.

## Change it

- [Architecture](docs/architecture.md): how the software is built
- [Pictures of your own](docs/pictures.md): show photos or drawings on the ATOMS3R (no programming)
- [Customizing](docs/customizing.md): how to change it, or write an app of your own

This repository contains two firmware apps. The one described here is called the **KIT**. The other one, the **heater**
(`firmware/src/heater`), is an example of a device that does what a server says. The server is not part of this repository.

## License

[MIT](LICENSE). The file `firmware/src/bmi270/init.bin` is from Bosch Sensortec and has [its own license](firmware/src/bmi270/LICENSE)
(BSD-3-Clause).
The firmware contains more software of others: [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

The anime character on the display was made with an AI image generator ([details](screen/art/README.md)).

SwitchBot and M5Stack are trademarks of their owners.
