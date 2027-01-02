# Install from your browser

[日本語](install.ja.md)

You need Chrome or Edge on a computer (Safari and phones do not work), and a USB cable that carries data. There is nothing to install on the computer.

## 1. Download one file

Open the [latest release](https://github.com/Harusame64/m5-switchbot-kit/releases/latest). Under **Assets**, press the name of the file for your device to
download it. If you see no files there, press **Assets** to open the list.

| Device | First time | Update, keeps your settings |
|---|---|---|
| ATOMS3R (display) | `m5-switchbot-kit-atoms3r.bin` | `m5-switchbot-kit-atoms3r-update.bin` |
| ATOM Matrix (LEDs) | `m5-switchbot-kit-atom-matrix.bin` | `m5-switchbot-kit-atom-matrix-update.bin` |
| [Another board](../README.md#other-esp32-boards) with the first ESP32 | `m5-switchbot-kit-esp32-devkit.bin` | `m5-switchbot-kit-esp32-devkit-update.bin` |

## 2. Write it

Follow the numbers 1 to 4 in the pictures. **Leave all other buttons and settings alone**, also if they look different from the
pictures.

1. Connect the device to the computer with the cable. If a Mac asks whether the accessory may connect, allow it.
2. Open [esptool-js](https://espressif.github.io/esptool-js/) in a new tab. It is a tool by Espressif, the maker of the chip.
3. Press **Connect (1)**. A small window lists the devices. Pick yours and press **Connect** in that window. Not sure which one it
   is? Unplug the cable: the name that disappears is your device.

   <img src="images/install-connect.png" width="560" alt="esptool-js when it opens. 1: the Connect button">

4. The page now looks like this. If you do not see Flash Address, scroll up a little.

   **For the first time**

   <img src="images/install-write.png" width="560" alt="After connecting. 2: Flash Address is 0x0, 3: the button to choose a file, 4: the Program button. Crosses beside Erase Flash and Erase all">

   **For an update**, only 2 and 3 are different:

   <img src="images/install-update.png" width="560" alt="For an update. 2: Flash Address is 0x10000, 3: a file with a name that ends in update.bin">

   - Delete the `0x1000` in **Flash Address (2)** and enter this instead. It is safest to copy and paste it.
     - `0x0` for the first time
     - `0x10000` for an update (one more 0 than before)
   - Press **Choose File (3)** and pick the file you downloaded.
   - **Erase Flash** and **Erase all**, with a cross beside them, delete everything, also your settings and pictures. Do not use them.
   - Check 2 and 3 once more, then press **Program (4)**.

5. Wait 1 to 2 minutes. **Do not unplug the cable or close the page.** While it writes, there is a blue bar to the right of the
   file. When the bar is gone, scroll down to the black area at the bottom. **If it says `Hash of data verified.`, it worked.**

   <img src="images/install-done.png" width="560" alt="The black area says: Hash of data verified.">

6. The device restarts by itself. Only if nothing happens for a minute, unplug it and plug it in again. You can close the page.

After the first time, go on with [the Wi-Fi](../README.md#start). After an update you are done.

## If it does not work

- **The device is not in the list:** on a Mac, check that you allowed the accessory to connect. Otherwise try another cable. Many only charge.
- **ATOMS3R does not connect:** leave it plugged in and hold the reset button on its side for about 2 seconds, until the green light comes on. Let go, and
  start again from 1.
- **It stops while writing:** reload the page, choose **Baudrate** 115200, and start again from 1.
- **Nothing happens after writing:** with a wrong address or file the device does not start. Write the file for the first time again,
  to `0x0`. This erases the settings.

## Boards without LEDs or a display

They cannot show you the password of their Wi-Fi, so read it on the computer. Reload esptool-js, press **Start** under **Console** and
pick the device. Then press the reset button of the board (EN or RST). The password is in the line that says `password`.

## To erase everything

The file for the first time erases the settings, but [pictures of your own](pictures.md) stay, and so does the record of the last crash, which may contain
parts of the settings, such as the Wi-Fi password. To erase those, too, for example
before you give the device away, press **Erase Flash** before 2. When it is done, write the file for the first time.

## With the command line (not needed normally)

```sh
esptool write-flash 0x0 m5-switchbot-kit-atoms3r.bin
esptool write-flash 0x10000 m5-switchbot-kit-atoms3r-update.bin   # update
```
