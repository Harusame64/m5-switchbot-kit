# Security / 脆弱性の報告

**English.** Please do not open a public issue for a security problem. Use
[Report a vulnerability](https://github.com/Harusame64/m5-switchbot-kit/security/advisories/new) instead; only the author
can read it. This is the project of one person, so there is no promise of an answer within a certain time. Only the latest
release is maintained.

Known, and not a vulnerability:

- The settings page has no password and no encryption. Everybody in the same Wi-Fi can operate the devices.
- The Bluetooth messages of the sensors carry no proof of who sent them.
- The settings, with the password of the Wi-Fi, are stored on the device without encryption.

A page that looks like ours but is not at <https://harusame64.github.io/m5-switchbot-kit/> is a fake. Please tell us in an issue.

**日本語。** 脆弱性は公開の Issues に書かず、
[Report a vulnerability](https://github.com/Harusame64/m5-switchbot-kit/security/advisories/new) から知らせてください。
制作者だけが読めます。個人のプロジェクトなので、回答の期限はお約束できません。直すのは最新版だけです。
設定画面にパスワードがないこと、センサーの値を偽造できること、本体の設定が暗号化されていないことは、分かったうえでの仕様です。
正規のアドレス（上記）以外のそっくりなページを見つけたら、Issues で教えてください。
