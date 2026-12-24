# Install from your browser

[日本語](install.ja.md)

You need Chrome or Edge on a computer, and a USB cable that carries data. There is nothing to install on the computer.

## 1. Download one file

Open the [latest release](https://github.com/Harusame64/m5-switchbot-kit/releases/latest). Under **Assets**, download the file for your device:

| Device | First time | Update, keeps your settings |
|---|---|---|
| ATOMS3R (display) | `m5-switchbot-kit-atoms3r.bin` | `m5-switchbot-kit-atoms3r-update.bin` |
| ATOM Matrix (LEDs) | `m5-switchbot-kit-atom-matrix.bin` | `m5-switchbot-kit-atom-matrix-update.bin` |
| [Another board](../README.md#other-esp32-boards) with the first ESP32 | `m5-switchbot-kit-esp32-devkit.bin` | `m5-switchbot-kit-esp32-devkit-update.bin` |

The file for the first time erases the settings, too. [Pictures of your own](pictures.md) stay. To erase
everything, for example before you give the device away, press **Erase Flash** in step 2 before **Program**, and use the file for the first time.

## 2. Write it

1. Connect the device to the computer with the cable.
2. Open [esptool-js](https://espressif.github.io/esptool-js/), a tool by Espressif, the maker of the chip.
3. Press **Connect** and pick the device from the list that comes up. It has the name of a USB device.
4. **Change Flash Address: `0x0` for the first time, `0x10000` for an update.** At first it says `0x1000`, which is wrong for these files.
5. With the button to the right of it, choose the file you downloaded. Then press the **Program** button below. Leave everything else as it is.
6. When it is done, unplug the device and plug it in again.

After the first time, go on with [the Wi-Fi](../README.md#start). After an update you are done.

A board without LEDs or a display cannot show you the password of its Wi-Fi. Under **Console** in esptool-js, press **Start**, and
then the reset button of the board (EN or RST). The password is in the line that says `password`.

## If it does not work

- **The device is not in the list:** on a Mac, allow the accessory to connect when macOS asks. Otherwise try another cable. Many only charge.
- **ATOMS3R does not connect:** hold the reset button on its side for about 2 seconds, until the green light comes on. Then try again.
- **It stops while writing:** choose Baudrate 115200 before you press Connect.
- **Nothing happens after writing:** check the address. With a wrong one the device does not start. Write the file for the first time again, to `0x0`. This erases the settings.

## With the command line (not needed normally)

```sh
esptool write-flash 0x0 m5-switchbot-kit-atoms3r.bin
esptool write-flash 0x10000 m5-switchbot-kit-atoms3r-update.bin   # update
```
