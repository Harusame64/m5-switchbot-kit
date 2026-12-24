# Install from your browser

[日本語](install.ja.md)

You need Chrome or Edge on a computer, and a USB cable that carries data. There is nothing to install on the computer.

## 1. Download one file

Open the [latest release](https://github.com/Harusame64/m5-switchbot-kit/releases/latest). Under **Assets**, press the name of the file for your device to
download it. If you see no files there, press **Assets** to open the list.

| Device | First time | Update, keeps your settings |
|---|---|---|
| ATOMS3R (display) | `m5-switchbot-kit-atoms3r.bin` | `m5-switchbot-kit-atoms3r-update.bin` |
| ATOM Matrix (LEDs) | `m5-switchbot-kit-atom-matrix.bin` | `m5-switchbot-kit-atom-matrix-update.bin` |
| [Another board](../README.md#other-esp32-boards) with the first ESP32 | `m5-switchbot-kit-esp32-devkit.bin` | `m5-switchbot-kit-esp32-devkit-update.bin` |

The file for the first time erases the settings, too. [Pictures of your own](pictures.md) stay. To erase
everything, for example before you give the device away, press **Erase Flash** in step 2 before **Program**, and use the file for the first time.

## 2. Write it

Press only the places with a number in the pictures, in this order. **Leave all other buttons and settings alone.**

1. Connect the device to the computer with the cable. If a Mac asks whether the accessory may connect, allow it.
2. Open [esptool-js](https://espressif.github.io/esptool-js/), a tool by Espressif, the maker of the chip.
3. Press **Connect (1)**. A small window lists the devices. Pick yours, which has the name of a USB device, and press **Connect**
   in that window.

   <img src="images/install-connect.png" width="560" alt="esptool-js when it opens. 1: the Connect button">

4. The page now looks like this. If you do not see it, scroll up a little.

   <img src="images/install-write.png" width="560" alt="After connecting. 2: Flash Address, 3: the button to choose a file, 4: the Program button. Erase Flash is crossed out">

   - **Change Flash Address (2): `0x0` for the first time, `0x10000` for an update.** At first it says `0x1000`, which is wrong for
     these files.
   - With the button **(3)**, choose the file you downloaded.
   - Check 2 and 3 once more, then press **Program (4)**.
   - The red **Erase Flash** erases everything, also your settings and pictures. Do not press it unless you want that.

5. Wait 1 to 2 minutes. While it writes, there is a blue bar to the right of the file. When the bar is gone, look at the black area at
   the bottom of the page. **If it says `Hash of data verified.`, it worked.**

   <img src="images/install-done.png" width="560" alt="The black area says: Hash of data verified.">

6. Unplug the device and plug it in again.

After the first time, go on with [the Wi-Fi](../README.md#start). After an update you are done.

A board without LEDs or a display cannot show you the password of its Wi-Fi. Under **Console** in esptool-js, press **Start**, and
then the reset button of the board (EN or RST). The password is in the line that says `password`.

## If it does not work

- **The device is not in the list:** on a Mac, check that you allowed the accessory to connect. Otherwise try another cable. Many only charge.
- **ATOMS3R does not connect:** hold the reset button on its side for about 2 seconds, until the green light comes on. Then try again.
- **It stops while writing:** choose Baudrate 115200 before you press Connect.
- **Nothing happens after writing:** check the address. With a wrong one the device does not start. Write the file for the first time again, to `0x0`. This erases the settings.

## With the command line (not needed normally)

```sh
esptool write-flash 0x0 m5-switchbot-kit-atoms3r.bin
esptool write-flash 0x10000 m5-switchbot-kit-atoms3r-update.bin   # update
```
