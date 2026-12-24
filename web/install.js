// The page that installs the kit. What is seen is ours, in two languages; the writing is done by ESP Web Tools, whose own
// window stays empty. For that we use names that are private to it (_manifest, _startInstall, _confirmInstall, _installState):
// tools/install-page.sh pins its version. Look at them when it changes
import './esp-web-tools/install-dialog-ChRWE6GU.js';

const $ = id => document.getElementById(id), box = $('d'), wait = ms => new Promise(r => setTimeout(r, ms));
const T = {
  ja: {
    cannot: 'このブラウザでは書き込めません。パソコンの Chrome か Edge で開いてください。',
    framed: '安全のため、ほかのサイトの中に表示されたときは書き込めません。https://harusame64.github.io/m5-switchbot-kit/ を直接開いてください。',
    pick: n => `${n} に書き込みます`, steps: n => ['下の「機器の一覧を開く」を押す', `出てきた一覧で <b>${n}</b> を選び、「接続」を押す`], open: '機器の一覧を開く', stop: 'やめる',
    pickNote: 'まだ何も書き込みません。一覧の名前が違っていても、1つだけならそれを選びます（「ペア設定済み」でも構いません）。合っているかは、次の画面で確かめます。',
    none: '本体が選ばれませんでした', noneText: '一覧に出なかったときは、次を確かめてください。', noneList: ['充電専用のケーブルでは出ません。データ通信のできるケーブルを使います', 'Mac では、アクセサリの接続を許可します'], again: 'もう一度', all: 'すべて表示',
    allNote: 'それでも出ないときは「すべて表示」を押します。一覧を出したままケーブルを抜き、消えた名前が本体です。つなぎ直して、それを選んでください。',
    busy: '本体に接続できません', busyText: 'ほかのタブやソフトが本体を使っています。閉じてから、やり直してください。',
    look: '本体を確かめています', lookText: '本体を一度再起動して、名前を読んでいます。まだ何も書き込みません。',
    right: 'この本体で合っていますか？', now: 'いま入っているソフト', kit: 'SwitchBot 用のソフト（名前は読めませんでした）', other: '新品、または別のソフト', silent: '読めませんでした（つないだ本体が1台だけなら、進めて大丈夫です）',
    will: '書き込むもの', keeps: '設定と画像は、そのまま残ります。', erase: 'すべて消してから書き込む', eraseNote: '設定も画像も消えます。', differs: n => `いまは ${n} 用のソフトが入っています。本体の種類をもう一度確かめてください。`,
    write: 'この本体に書き込む', wrong: '本体の種類が違います', wrongText: (is, want) => `つながっているのは ${is}、選んだのは ${want} です。ページに戻って選び直してください。`,
    prepare: '準備しています', erasing: '消しています', writing: '書き込んでいます', writingText: '長くて2分ほどです。ケーブルを抜かず、このページも閉じないでください。', by: '書き込み: esptool-js（Espressif 公式）／ESP Web Tools（ESPHome）',
    starting: '本体を起動しています', done: '書き込みました', runs: '本体が動き出しました。このページは閉じて大丈夫です。', address: '画面を開く', wifi: '初めての場合は、次に Wi-Fi につなぎます。', wifiLink: 'Wi-Fi のつなぎ方',
    next: '書き込みました。次は Wi-Fi につなぎます', nextSteps: (name, pass) => [pass ? `スマホの Wi-Fi の設定で <b>m5-switchbot-kit</b> を選び、パスワード <b>${pass}</b> を入れる` : '本体に表示されるパスワードを見る', ...(pass ? [] : ['スマホの Wi-Fi の設定で <b>m5-switchbot-kit</b> を選び、そのパスワードを入れる']), '出てきた画面で、家の Wi-Fi を入力する（出るまで少しかかることがあります）', `スマホを家の Wi-Fi に戻し、<b>http://${name}/</b> を開く${name == 'switchbot.local' ? '（2台目からは switchbot-2.local など）' : ''}`], nextNote: '終わるまで、このページを開いたままにしておくと安心です。',
    replug: '書き込みは終わりました。本体が動き出さないときは、USB ケーブルを一度抜いて、つなぎ直してください。',
    failed: '書き込めませんでした', failedText: 'USB ケーブルをつなぎ直して、もう一度試してください。', board: 'この本体には対応していません。', load: 'ファイルを読み込めませんでした。インターネットの接続を確かめてください。', init: '本体を書き込める状態にできませんでした。ケーブルをつなぎ直して、もう一度試してください。それでもだめなとき、ATOMS3R では、つないだまま側面のボタンを約2秒、緑のランプがつくまで押してから、やり直してください。',
    close: '閉じる',
  },
  en: {
    cannot: 'This browser is not supported. Open this page in Chrome or Edge on a computer.',
    framed: 'For your safety, this does not work inside the page of another site. Open https://harusame64.github.io/m5-switchbot-kit/ itself.',
    pick: n => `Install on ${n}`, steps: n => ['Press “Open the list of devices” below', `In the list, pick <b>${n}</b> and press “Connect”`], open: 'Open the list of devices', stop: 'Cancel',
    pickNote: 'Nothing is written yet. If there is only one item, pick it, even if the name is different or it says “Paired”. The next step checks that it is the right device.',
    none: 'No device was picked', noneText: 'If your device was not in the list, check these:', noneList: ['Cables that only charge do not work', 'On a Mac, did you allow the accessory to connect?'], again: 'Try again', all: 'Show all',
    allNote: 'Still missing? Press “Show all”. The name that disappears from the list when you unplug the cable is your device. Plug it in again and pick it.',
    busy: 'Cannot connect to the device', busyText: 'Another tab or program is using it. Close it and try again.',
    look: 'Checking the device', lookText: 'It restarts once, so that we can read its name. Nothing is written yet.',
    right: 'Is this the right device?', now: 'Installed now', kit: 'Software for SwitchBot (could not read the name)', other: 'New device, or other software', silent: 'Could not read it (safe to continue if only this device is plugged in)',
    will: 'To be installed', keeps: 'Your settings and pictures stay.', erase: 'Erase everything first', eraseNote: 'Your settings and pictures will be lost.', differs: n => `It now has the software for the ${n}. Please check again which device this is.`,
    write: 'Install on this device', wrong: 'This is another kind of device', wrongText: (is, want) => `The connected device is an ${is}, not an ${want}. Go back and choose again.`,
    prepare: 'Getting ready', erasing: 'Erasing', writing: 'Installing', writingText: 'This takes up to 2 minutes. Leave the cable in and this page open.', by: 'Written by esptool-js (Espressif, official) in ESP Web Tools (ESPHome)',
    starting: 'Starting the device', done: 'Installed', runs: 'The device has started. You can close this page.', address: 'Open its page', wifi: 'First time? Next, set up the Wi-Fi.', wifiLink: 'How to set it up',
    next: 'Installed. Next, set up the Wi-Fi', nextSteps: (name, pass) => [pass ? `In the Wi-Fi settings of your phone, pick <b>m5-switchbot-kit</b> and enter the password <b>${pass}</b>` : 'Look at the password that the device shows', ...(pass ? [] : ['In the Wi-Fi settings of your phone, pick <b>m5-switchbot-kit</b> and enter that password']), 'On the page that opens, enter your home Wi-Fi (it can take a moment to open)', `Go back to your home Wi-Fi with your phone and open <b>http://${name}/</b>${name == 'switchbot.local' ? ' (from the second device on: switchbot-2.local and so on)' : ''}`], nextNote: 'It is best to leave this page open until you are done.',
    replug: 'The installation is finished. If the device does not start, unplug the cable and plug it in again.',
    failed: 'The installation failed', failedText: 'Unplug the cable, plug it in again and retry.', board: 'This board is not supported.', load: 'Could not load the files. Check your internet connection.', init: 'The device is not ready to be written. Unplug the cable, plug it in again and retry. If that does not help with an ATOMS3R, leave it plugged in, hold the button on its side for about 2 seconds, until the green light comes on, and retry.',
    close: 'Close',
  },
};
// `usb`: the chips between USB and the processor, so that the list shows little else
const DEV = {
  atoms3r: { name: 'ATOMS3R', chip: 's3', shown: 'USB JTAG/serial debug unit', usb: [0x303a] },
  'atom-matrix': { name: 'ATOM Matrix', chip: 'esp32', shown: /Windows/.test(navigator.userAgent) ? 'USB Serial Port' : 'M5stack', usb: [0x0403, 0x1a86, 0x10c4] },
  'esp32-devkit': { name: 'ESP32', chip: 'esp32', shown: 'CP2102 USB to UART Bridge', usb: [0x10c4, 0x1a86, 0x0403, 0x067b] },
};
const README = { ja: 'https://github.com/Harusame64/m5-switchbot-kit/blob/main/README.ja.md#始め方', en: 'https://github.com/Harusame64/m5-switchbot-kit#start' };
// From the address: a translation by the browser changes the lang of the page
const lang = location.pathname.includes('/ja/') ? 'ja' : 'en', L = T[lang];

const esc = s => String(s).replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);
// Shows a step and gives the name of the button that was pressed. `stop` is also what the Esc key means; without it Esc does nothing
let answer, now = {};
const show = (title, html, buttons = {}) => {
  now = buttons;
  box.innerHTML = `<h2 id="dh">${title}</h2>${html}<div class="foot">${Object.entries(buttons).map(([k, t], i, all) => `<button data-k="${k}"${i < all.length - 1 ? ' class="line"' : ''}>${t}</button>`).join('')}</div>`;
  if (!box.open) box.showModal();
  return new Promise(r => answer = k => { if (k in buttons) r(k) });
};
box.addEventListener('click', e => { const k = e.target.closest('button')?.dataset.k; if (k) answer(k) });
box.addEventListener('cancel', e => { e.preventDefault(); answer('stop') });
// Chrome closes a dialog at the second Esc without asking
box.addEventListener('close', () => { if (job && !('stop' in now)) box.showModal(); else answer?.('stop') });
let job = false, writing = false;
addEventListener('beforeunload', e => { if (writing) e.preventDefault() });

// Restarts the chip into its program, with both lines released at the end. The driver of Windows for the USB of the S3 sends a
// change of RTS only together with one of DTR, therefore DTR again
const restart = async port => {
  for (const requestToSend of [true, false]) {
    await port.setSignals({ dataTerminalReady: false, requestToSend });
    await port.setSignals({ dataTerminalReady: false });
    await wait(150);
  }
};
// Restarts it and reads what it says, for at most `most` ms. `enough` is asked after each line
const listen = async (port, most, enough) => {
  const is = { any: false, chip: '', kit: false, name: '', on: '', address: '', setup: '' }, start = Date.now(), text = new TextDecoder();
  const over = () => Date.now() - start > most || enough(is, Date.now() - start);
  let reader, rest = '';
  const end = setInterval(() => { if (over()) reader?.cancel().catch(() => {}) }, 100);
  try {
    // An error on the line, as when a chip restarts, ends only this stream: then there is another one. Without a port there is none
    for (let first = true; port.readable && !over(); first = false) {
      reader = port.readable.getReader();
      try {
        if (first) await restart(port);
        for (;;) {
          const { value, done } = await reader.read();
          if (done) break;
          const lines = (rest + text.decode(value, { stream: true })).split('\n');
          rest = lines.pop().slice(-500);
          for (const l of lines) {
            is.any = true;
            if (/ESP-ROM:esp32s3/.test(l)) is.chip = 's3';
            else if (/ets [A-Z][a-z]{2} +\d+ \d{4}/.test(l)) is.chip = 'esp32';
            if (/ sbl_/.test(l)) is.kit = true;
            let m = l.match(/this is ([a-z0-9-]+\.local) on ([a-z0-9-]+)/);
            if (m) [, is.name, is.on] = m;
            // Versions from before that line say it only when they are in the Wi-Fi
            m = l.match(/claiming http:\/\/([a-z0-9-]+\.local)\//);
            if (m) is.name = is.address = m[1];
            // It has no Wi-Fi yet and opens its own. The password is new each time
            m = l.match(/setup mode: join Wi-Fi .* with password (\d{8}) /);
            if (m) is.setup = m[1];
          }
        }
      } catch (e) { console.warn('reading:', e); await wait(50) } finally { reader.releaseLock() }
    }
  } finally { clearInterval(end) }
  return is;
};

// 25 LEDs, as on the ATOM Matrix, in a row. Without a number one after the other lights up
const leds = `<div class="leds wait" role="progressbar" aria-labelledby="dh">${'<i></i>'.repeat(25)}</div>`;
const bar = (title, text, part) => {
  if (box.dataset.bar != title) { show(title, `${leds}<p class="name" id="pc"></p><p>${text}</p><p><small>${L.by}</small></p>`); box.dataset.bar = title }
  if (part != null) { const b = box.querySelector('.leds'); b.classList.remove('wait'); b.ariaValueNow = part; [...b.children].forEach((x, i) => x.classList.toggle('on', part >= (i + 1) * 4)); $('pc').textContent = part + '%' }
};

// Writes with ESP Web Tools. Gives null, or what went wrong
const write = async (port, dev, erase) => {
  const w = document.createElement('ewt-install-dialog');
  w.render = () => null; // its window, in English and with more questions
  w.port = port; w.manifestPath = new URL(dev + '.json', import.meta.url).href;
  // It does not wait for its own writing, so what goes wrong there, such as a cable pulled while erasing, comes only here
  const lost = e => {
    const state = w._installState?.state;
    if (/^(finished|error)$/.test(state)) return;
    e.preventDefault();
    const message = String(e.reason?.message || e.reason);
    // While preparing it loads the files, but the cable can be pulled then, too
    w._installState = { state: 'error', message, details: state == 'preparing' && /fetch|download|network/i.test(message) ? { error: 'failed_firmware_download' } : {} };
  };
  delete window.esploader; // the one of the time before
  addEventListener('unhandledrejection', lost);
  document.body.append(w);
  try {
    bar(L.prepare, L.writingText);
    for (let i = 0; !w._manifest; i++) {
      if (!port.readable) return { why: 'failedText', text: '' };
      if (w._error || i > 100) return { why: 'load', text: w._error || '' };
      await wait(100);
    }
    w._startInstall(erase);
    w._confirmInstall().catch(e => { w._installState = { state: 'error', message: String(e), details: {} } });
    for (;;) {
      const s = w._installState;
      if (s?.state == 'erasing') bar(L.erasing, L.writingText);
      if (s?.state == 'writing') bar(L.writing, L.writingText, s.details.percentage);
      if (s?.state == 'error') return { why: { failed_initialize: 'init', not_supported: 'board', fetch_manifest_failed: 'load', failed_firmware_download: 'load' }[s.details?.error] || 'failedText', text: s.message };
      if (s?.state == 'finished') { for (let i = 0; !port.readable && i < 30; i++) await wait(100); return null }
      await wait(150);
    }
  } finally {
    // After some errors it does not let go of the port, and trying again would fail. This can wait forever, so not longer than 2 s
    if (w._installState?.state == 'error') await Promise.race([window.esploader?.transport.disconnect().catch(() => {}), wait(2000)]);
    removeEventListener('unhandledrejection', lost); w.remove(); document.body.style.overflow = ''; delete box.dataset.bar;
  }
};

const pick = async dev => {
  const d = DEV[dev], li = a => a.map(t => `<li>${t}</li>`).join(''), pic = document.querySelector(`[data-dev="${dev}"]`).closest('.dev').querySelector('img')?.outerHTML || '';
  let k = await show(`${pic}${L.pick(d.name)}`, `<ol>${li(L.steps(d.shown))}</ol><p><small>${L.pickNote}</small></p>`, { stop: L.stop, open: L.open });
  while (k != 'stop') {
    try { return await navigator.serial.requestPort(k == 'all' ? {} : { filters: d.usb.map(usbVendorId => ({ usbVendorId })) }) } catch (e) { if (e.name != 'NotFoundError') throw e }
    k = await show(L.none, `<p>${L.noneText}</p><ul>${li(L.noneList)}</ul><p>${L.allNote}</p>`, { stop: L.stop, all: L.all, again: L.again });
  }
};

// The last try could not make the device ready. The person may have done it with the button, and a restart would undo that
let byHand;
const install = async dev => {
  const want = DEV[dev], port = await pick(dev);
  if (!port) return;
  try { await port.open({ baudRate: 115200, bufferSize: 8192 }) } catch (e) { console.warn(e); await show(L.busy, `<p>${L.busyText}</p>`, { stop: L.close }); return }
  try {
    show(L.look, `${leds}<p>${L.lookText}</p>`);
    // Our program says its name at once, older versions after about 10 s, others never
    const is = byHand == dev ? {} : await listen(port, 16000, (is, ms) => is.name || is.chip && is.chip != want.chip && ms > 3000 || !is.kit && ms > 4000);
    byHand = null;
    if (!port.readable) { await show(L.failed, `<p>${L.failedText}</p>`, { stop: L.close }); return }
    if (is.chip && is.chip != want.chip) {
      const real = DEV[is.on]?.name || (is.chip == 's3' ? 'ESP32-S3' : 'ESP32');
      await show(L.wrong, `<p>${L.wrongText(real, want.name)}</p>`, { stop: L.close });
      return;
    }
    const k = await show(L.right, `<div class="box"><p>${L.now}</p><p class="name">${is.name ? esc(is.name) : is.kit ? L.kit : is.any ? L.other : L.silent}</p></div><div class="box"><p>${L.will}</p><p class="name">m5-switchbot-kit</p><p>${want.name}</p></div>${is.on && is.on != dev ? `<p class="bad">${L.differs(DEV[is.on]?.name || esc(is.on))}</p>` : ''}<p id="kp">${L.keeps}</p><label><input type="checkbox" id="er">${L.erase}</label>`, { stop: L.stop, go: L.write });
    if (k != 'go') return;
    const erase = $('er').checked;
    writing = true;
    const bad = await write(port, dev, erase);
    if (bad) {
      if (bad.why == 'init') byHand = dev;
      writing = false;
      await show(L.failed, `<p>${L[bad.why]}</p><p><small>${esc(bad.text)}</small></p>`, { stop: L.close });
      return;
    }
    show(L.starting, leds);
    const now = await listen(port, 16000, (is, ms) => is.address || is.setup || !is.kit && ms > 8000);
    writing = false;
    // A board without LEDs and display cannot show the password itself
    if (now.setup) await show(L.next, `<ol>${L.nextSteps(now.name || 'switchbot.local', dev == 'esp32-devkit' && now.setup).map(t => `<li>${t}</li>`).join('')}</ol><p><small>${L.nextNote}</small></p>`, { stop: L.close });
    else await show(L.done, `<p>${now.kit ? L.runs : L.replug}</p>${now.address ? `<p><a href="http://${now.address}/" target="_blank" rel="noopener">${L.address}: ${now.address}</a></p>` : `<p>${L.wifi}<br><a href="${README[lang]}" target="_blank" rel="noopener">${L.wifiLink}</a></p>`}`, { stop: L.close });
  } finally { writing = false; await port.close().catch(() => {}) }
};
box.addEventListener('change', e => { if (e.target.id == 'er') { $('kp').textContent = e.target.checked ? L.eraseNote : L.keeps; $('kp').classList.toggle('bad', e.target.checked) } });

// Not inside the page of somebody else, who could put something over our buttons. GitHub Pages cannot send the header against that
const framed = self != top, can = !framed && 'serial' in navigator && !/Android/.test(navigator.userAgent);
$('cannot').textContent = framed ? L.framed : L.cannot;
$('cannot').hidden = can;
const agree = $('agree'), choose = () => { for (const b of document.querySelectorAll('[data-dev]')) b.disabled = !can || !agree.checked; $('first').hidden = !can || agree.checked };
agree.onchange = choose;
choose();
for (const b of document.querySelectorAll('[data-dev]')) {
  b.onclick = async () => {
    if (job || !agree.checked) return;
    job = true;
    try { await install(b.dataset.dev) } catch (e) { console.error(e); writing = false; await show(L.failed, `<p>${L.failedText}</p><p><small>${esc(e.message || e)}</small></p>`, { stop: L.close }) } finally { job = false; box.close() }
  };
}
