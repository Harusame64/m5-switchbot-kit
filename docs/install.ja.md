# ブラウザから書き込む

[English](install.md)

必要なものは、パソコンの Chrome か Edge と、データ通信のできる USB ケーブルです。パソコンに何かをインストールする必要はありません。

## 1. ファイルを1つダウンロードする

[最新版の配布ページ](https://github.com/Harusame64/m5-switchbot-kit/releases/latest)を開き、**Assets** の中から、本体に合うファイルを1つダウンロードします。

| 本体 | 初めて書き込むとき | 更新（設定はそのまま） |
|---|---|---|
| ATOMS3R（液晶付き） | `m5-switchbot-kit-atoms3r.bin` | `m5-switchbot-kit-atoms3r-update.bin` |
| ATOM Matrix（LED 付き） | `m5-switchbot-kit-atom-matrix.bin` | `m5-switchbot-kit-atom-matrix-update.bin` |
| 初代 ESP32 の[ほかのボード](../README.ja.md#ほかの-esp32-ボード) | `m5-switchbot-kit-esp32-devkit.bin` | `m5-switchbot-kit-esp32-devkit-update.bin` |

「初めて書き込むとき」のファイルを使うと設定は消えますが、[自分で入れた画像](pictures.ja.md)は残ります。人に譲るときなど、画像も含めて完全に消したいときは、「初めて書き込むとき」のファイルを選び、手順2で **Program** の前に **Erase Flash** を押してください。

## 2. 書き込む

1. 本体を USB ケーブルでパソコンにつなぎます。
2. [esptool-js](https://espressif.github.io/esptool-js/) を開きます。M5Stack の中のチップを作っている Espressif の公式ツールです。
3. **Connect** を押し、出てきた一覧から本体（USB 機器の名前）を選びます。
4. **Flash Address を書き換えます。初めてなら `0x0`、更新なら `0x10000` です。** 最初に入っている `0x1000` のままでは動きません。
5. その右のボタンでダウンロードしたファイルを選び、下の **Program** ボタンを押します。ほかの項目はそのままで構いません。
6. 終わったら、USB ケーブルを一度抜いて、つなぎ直します。

初めての場合は、次に [Wi-Fi につなぐ手順](../README.ja.md#始め方)へ進みます。更新の場合は、これで終わりです。

LED も液晶もないボードでは、Wi-Fi のパスワードが画面に出ません。esptool-js の **Console** で **Start** を押し、ボードのリセットボタン（EN か RST）を押すと、`password` を含む行に表示されます。

## うまくいかないとき

- **一覧に本体が出てこない**: Mac で「アクセサリの接続を許可しますか？」と出たら、許可してください。それでも出ないときは、ケーブルを替えてみてください。充電専用のケーブルでは、パソコンに認識されません。
- **ATOMS3R につながらない**: 緑のランプがつくまで、側面のリセットボタンを約2秒押してから、もう一度試してください。
- **書き込みが途中で止まる**: **Connect** を押す前に、**Baudrate**（通信速度）を `115200` に変えてください。
- **書き込んだあと動かない**: **Flash Address** を確かめてください。値が違うと起動しません。`0x0` にして、「初めて書き込むとき」のファイルを書き込み直してください。この場合、設定は消えます。

## コマンドで書き込む場合（通常は不要です）

```sh
esptool write-flash 0x0 m5-switchbot-kit-atoms3r.bin
esptool write-flash 0x10000 m5-switchbot-kit-atoms3r-update.bin   # 更新
```
