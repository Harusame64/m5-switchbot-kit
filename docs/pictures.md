# Pictures of your own (ATOMS3R)

The display can show your photos or drawings: one set while the plug is ON, another while it is OFF. No programming is needed.

## On the web page

1. Open the page of the device, for example <http://switchbot.local/>. Go to **Settings**, then **LEDs**.
2. Under **Screen**, choose **My pictures**.
3. Press **Add pictures** for ON or for OFF. Each can have up to 32, and one of the two is enough.
4. Choose the part to show: drag to move it, and use two fingers or the **Zoom** slider to change the size. Then press **Send**.
   With more than one picture, press **Next**, or **Send the rest as they are**.

The page shows the pictures that are stored, with their numbers. The display shows them in this order. Tap one to move it with
**Earlier** or **Later**, or to remove it. New pictures are added at the end.

While one set is empty, the other is used for both. Pictures for ON are then shown darker while the plug is OFF.

- The display has 128 x 128 dots. The page resizes the part you choose. Simple pictures with strong
  colors look best.
- The page also adjusts the colors, because this display shows light colors almost white. You can turn that off.
- If you send more than one, they take turns. The speed **Movie** changes them about 8 times a second, for a small animation.
- The pictures stay on the device. They are not sent to the internet. There is no password: anyone in your home network can
  see and change them.
- A picture that you remove is no longer shown, but somebody with the device and a cable could still read it. To erase all of them for good, use
  **Erase Flash** as described in [install.md](install.md#1-download-one-file).

## Animated GIFs, and pictures from a program

The web page takes only the first frame of a GIF. The tool
[send-pictures.py](../tools/send-pictures.py) in this repository sends all of them. If there are more than 32, it takes 32, evenly spread. They replace those on the
device. It needs Python:

```sh
pip install pillow
python tools/send-pictures.py http://switchbot.local cat.gif                            # for both ON and OFF
python tools/send-pictures.py http://switchbot.local --on fire.gif --off sleeping.png
```

With 5 or more frames or pictures it chooses the speed **Movie**. For fewer, add `--pace movie`.

Your own program can send pictures, too, such as a chart or a calendar:

```sh
curl -H 'X-SBL: 1' --data-binary @picture.raw 'http://switchbot.local/api/picture?on=1&i=0'
curl -H 'X-SBL: 1' -d 'look=mine' http://switchbot.local/api/art
```

`picture.raw` has 128 x 128 dots, line by line from the top left. Each dot has two bytes, the high one first: 5 bits of red, 6 of
green and 5 of blue. `on=1` is for while the plug is ON, `on=0` for OFF. `i` counts from 0:
the number of a stored picture replaces that one, and the next free number adds one. To remove all for ON first, send
`pics=on:` to `/api/art`. `pics=on:2,0` keeps only the third and the first, in this order.

The flash memory of the device wears out after about 100,000 changes in one place. Once an hour is fine for years, once a second
is not.

## A scene of your own

Do you want something that moves with the temperature or the season, like the room or the fish tank? That takes a little Rust. See
[customizing.md](customizing.md).
