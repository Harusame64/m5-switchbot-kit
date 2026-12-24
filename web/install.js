// The page that installs the kit. What is seen is ours, in two languages; the writing is done by ESP Web Tools, whose own
// window stays empty. For that we use names that are private to it (_manifest, _startInstall, _confirmInstall, _installState):
// tools/install-page.sh pins its version. Look at them when it changes
import './esp-web-tools/install-dialog-ChRWE6GU.js';

const $ = id => document.getElementById(id), box = $('d'), wait = ms => new Promise(r => setTimeout(r, ms));
const T = {
  ja: {
    title: 'm5-switchbot-kit を書き込む', cannot: 'このブラウザでは書き込めません。パソコンの Chrome か Edge で開いてください。',
    pick: n => `${n} に書き込みます`, steps: n => ['下の「機器の一覧を開く」を押す', `開いた窓で <b>${n}</b> を選び、「接続」を押す`], open: '機器の一覧を開く', stop: 'やめる',
    pickNote: '名前が違っても、1つだけならそれが本体です。「ペア設定済み」と出ていても構いません。まだ何も書き込みません。',
    none: '本体が選ばれませんでした', noneText: '一覧に本体が出なかったときは、次を確かめてください。', noneList: ['データ通信のできる USB ケーブルですか（充電専用では出ません）', 'Mac では、アクセサリの接続を許可しましたか'], again: 'もう一度選ぶ', all: 'すべての機器から選ぶ',
    allNote: 'どれか分からないときは、ケーブルを抜くと一覧から消える名前が本体です。',
    busy: '本体に接続できません', busyText: 'ほかのタブやソフトが本体を使っています。閉じてから、やり直してください。',
    look: '本体を確かめています', lookText: '本体を一度再起動して、名前を読んでいます。書き込みはまだ始まりません。',
    right: 'この本体で合っていますか？', now: 'いま入っているソフト', kit: 'SwitchBot 用のソフト（名前は読めませんでした）', other: '別のソフト、または空です', silent: '本体から返事がありませんでした',
    will: '書き込むもの', keeps: '設定と画像は、そのまま残ります。', erase: 'すべて消してから書き込む', eraseNote: '設定も画像も消えます。',
    write: 'この本体に書き込む', wrong: '本体の種類が違います', wrongText: (is, want) => `つながっているのは ${is}、選んだボタンは ${want} です。ページに戻って、本体に合うボタンを押してください。`,
    prepare: '準備しています', erasing: '消しています', writing: '書き込んでいます', writingText: '長くて2分ほどです。ケーブルを抜かず、このページも閉じないでください。', by: '書き込み: esptool-js（Espressif 公式）／ESP Web Tools（ESPHome）',
    starting: '本体を起動しています', done: '書き込みました', runs: '本体が動き出しました。', address: '画面を開く', wifi: '初めての場合は、次に Wi-Fi につなぎます。', wifiLink: 'Wi-Fi のつなぎ方',
    replug: '本体が動き出したか、確かめられませんでした。動いていなければ、USB ケーブルを一度抜いて、つなぎ直してください。',
    failed: '書き込めませんでした', failedText: 'USB ケーブルをつなぎ直して、もう一度試してください。', board: 'このボードには対応していません。', load: 'ファイルを読み込めませんでした。インターネットの接続を確かめてください。', init: '本体を書き込める状態にできませんでした。ケーブルをつなぎ直してください。ATOMS3R では、側面のボタンを約2秒、緑のランプがつくまで押してから、やり直してください。',
    close: '閉じる',
  },
  en: {
    title: 'Install m5-switchbot-kit', cannot: 'This browser cannot do it. Please use Chrome or Edge on a computer.',
    pick: n => `Write to an ${n}`, steps: n => ['Press “Open the list of devices” below', `In the window that opens, pick <b>${n}</b> and press “Connect”`], open: 'Open the list of devices', stop: 'Cancel',
    pickNote: 'If there is only one, it is your device, also with another name or when it says “Paired”. Nothing is written yet.',
    none: 'No device was picked', noneText: 'If your device was not in the list, check these:', noneList: ['Does the USB cable carry data? Many only charge', 'On a Mac, did you allow the accessory to connect?'], again: 'Pick again', all: 'Pick from all devices',
    allNote: 'Not sure? The name that disappears when you unplug the cable is your device.',
    busy: 'Cannot connect to the device', busyText: 'Another tab or program is using it. Close it and try again.',
    look: 'Looking at the device', lookText: 'It restarts once, so that we can read its name. Nothing is written yet.',
    right: 'Is this the right device?', now: 'What it runs now', kit: 'Software for SwitchBot (could not read the name)', other: 'Other software, or nothing', silent: 'The device did not answer',
    will: 'What will be written', keeps: 'Your settings and pictures stay.', erase: 'Erase everything first', eraseNote: 'Your settings and pictures will be lost.',
    write: 'Write to this device', wrong: 'This is another kind of device', wrongText: (is, want) => `It is an ${is}, but the button was for the ${want}. Go back and press the button of your device.`,
    prepare: 'Getting ready', erasing: 'Erasing', writing: 'Writing', writingText: 'This takes up to 2 minutes. Leave the cable in and this page open.', by: 'Written by esptool-js (Espressif, official) in ESP Web Tools (ESPHome)',
    starting: 'Starting the device', done: 'It is written', runs: 'The device has started.', address: 'Open its page', wifi: 'The first time, connect it to the Wi-Fi next.', wifiLink: 'How to connect it',
    replug: 'We could not see whether the device started. If it did not, unplug it and plug it in again.',
    failed: 'It could not be written', failedText: 'Unplug the cable, plug it in again and retry.', board: 'This board is not supported.', load: 'Could not load the files. Check your internet connection.', init: 'The device does not accept a program now. Unplug the cable and plug it in again. With the ATOMS3R, hold the button on its side for about 2 seconds, until the green light comes on, and retry.',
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
let L;
const say = l => { document.documentElement.lang = l; L = T[l]; document.title = L.title; $('cannot').textContent = L.cannot };
say(/^ja/.test(navigator.language) ? 'ja' : 'en');
$('other').onclick = () => say(document.documentElement.lang == 'ja' ? 'en' : 'ja');

const esc = s => String(s).replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);
// Shows a step and gives the name of the button that was pressed. `stop` is also what the Esc key means; without it Esc does nothing
let answer;
const show = (title, html, buttons = {}) => {
  box.innerHTML = `<h2 id="dh">${title}</h2>${html}<div class="foot">${Object.entries(buttons).map(([k, t], i, all) => `<button data-k="${k}"${i < all.length - 1 ? ' class="line"' : ''}>${t}</button>`).join('')}</div>`;
  if (!box.open) box.showModal();
  return new Promise(r => answer = k => { if (k in buttons) r(k) });
};
box.addEventListener('click', e => { const k = e.target.closest('button')?.dataset.k; if (k) answer(k) });
box.addEventListener('cancel', e => { e.preventDefault(); answer('stop') });
// Chrome closes a dialog at the second Esc without asking
box.addEventListener('close', () => { if (writing) box.showModal(); else answer?.('stop') });
let writing = false;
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
  const is = { any: false, chip: '', kit: false, name: '', on: '', address: '' }, start = Date.now(), text = new TextDecoder();
  const reader = port.readable.getReader(), end = setInterval(() => { if (Date.now() - start > most || enough(is, Date.now() - start)) reader.cancel().catch(() => {}) }, 100);
  let rest = '';
  try {
    await restart(port);
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      const lines = (rest + text.decode(value, { stream: true })).split('\n');
      rest = lines.pop().slice(-500);
      for (const l of lines) {
        is.any = true;
        if (/ESP-ROM:esp32s3/.test(l)) is.chip = 's3';
        else if (/^ets [A-Z][a-z]{2} +\d+ \d{4}/.test(l)) is.chip = 'esp32';
        if (/ sbl_/.test(l)) is.kit = true;
        let m = l.match(/this is ([a-z0-9-]+\.local) on ([a-z0-9-]+)/);
        if (m) [, is.name, is.on] = m;
        // Versions from before that line say it only when they are in the Wi-Fi
        m = l.match(/claiming http:\/\/([a-z0-9-]+\.local)\//);
        if (m) is.name = is.address = m[1];
      }
    }
  } catch (e) { console.warn('reading:', e) } finally { clearInterval(end); try { reader.releaseLock() } catch { } }
  return is;
};

const bar = (title, text, part) => {
  if (box.dataset.bar != title) { show(title, `<progress max="100"></progress><p class="name" id="pc"></p><p>${text}</p><p><small>${L.by}</small></p>`); box.dataset.bar = title }
  if (part != null) { box.querySelector('progress').value = part; $('pc').textContent = part + '%' }
};

// Writes with ESP Web Tools. Gives null, or what went wrong
const write = async (port, dev, erase) => {
  const w = document.createElement('ewt-install-dialog');
  w.render = () => null; // its window, in English and with more questions
  w.port = port; w.manifestPath = dev + '.json';
  document.body.append(w);
  try {
    bar(L.prepare, L.writingText);
    for (let i = 0; !w._manifest; i++) { if (w._error || i > 100) return { why: 'load', text: w._error || '' }; await wait(100) }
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
  } finally { w.remove(); document.body.style.overflow = ''; delete box.dataset.bar }
};

const pick = async dev => {
  const d = DEV[dev], li = a => a.map(t => `<li>${t}</li>`).join(''), pic = document.querySelector(`[data-dev="${dev}"]`).closest('.dev').querySelector('img,svg')?.outerHTML || '';
  let k = await show(`${pic}${L.pick(d.name)}`, `<ol>${li(L.steps(d.shown))}</ol><p><small>${L.pickNote}</small></p>`, { stop: L.stop, open: L.open });
  while (k != 'stop') {
    try { return await navigator.serial.requestPort(k == 'all' ? {} : { filters: d.usb.map(usbVendorId => ({ usbVendorId })) }) } catch (e) { if (e.name != 'NotFoundError') throw e }
    k = await show(L.none, `<p>${L.noneText}</p><ul>${li(L.noneList)}</ul><p>${L.allNote}</p>`, { stop: L.stop, all: L.all, again: L.again });
  }
};

const install = async dev => {
  const want = DEV[dev], port = await pick(dev);
  if (!port) return;
  try { await port.open({ baudRate: 115200, bufferSize: 8192 }) } catch (e) { console.warn(e); await show(L.busy, `<p>${L.busyText}</p>`, { stop: L.close }); return }
  try {
    show(L.look, `<progress></progress><p>${L.lookText}</p>`);
    // Our program says its name at once, older versions after about 10 s, others never
    const is = await listen(port, 16000, (is, ms) => is.name || is.chip && is.chip != want.chip || !is.kit && ms > 4000);
    const chip = is.chip && is.chip != want.chip;
    if (chip || is.on && is.on != dev) {
      const real = DEV[is.on]?.name || (is.chip == 's3' ? 'ESP32-S3' : 'ESP32');
      await show(L.wrong, `<p>${L.wrongText(real, want.name)}</p>`, { stop: L.close });
      return;
    }
    const k = await show(L.right, `<div class="box"><p>${L.now}</p><p class="name">${is.name ? esc(is.name) : is.kit ? L.kit : is.any ? L.other : L.silent}</p></div><div class="box"><p>${L.will}</p><p class="name">m5-switchbot-kit</p><p>${want.name}</p></div><p id="kp">${L.keeps}</p><label><input type="checkbox" id="er">${L.erase}</label>`, { stop: L.stop, go: L.write });
    if (k != 'go') return;
    const erase = $('er').checked;
    writing = true;
    const bad = await write(port, dev, erase);
    if (bad) {
      writing = false;
      await show(L.failed, `<p>${L[bad.why]}</p><p><small>${esc(bad.text)}</small></p>`, { stop: L.close });
      return;
    }
    show(L.starting, '<progress></progress>');
    const now = await listen(port, 16000, (is, ms) => is.address || !is.kit && ms > 8000);
    writing = false;
    await show(L.done, `<p>${now.kit ? L.runs : L.replug}</p>${now.address ? `<p><a href="http://${now.address}/" target="_blank" rel="noopener">${L.address}: ${now.address}</a></p>` : `<p>${L.wifi}<br><a href="${README[document.documentElement.lang]}" target="_blank" rel="noopener">${L.wifiLink}</a></p>`}`, { stop: L.close });
  } finally { writing = false; await port.close().catch(() => {}) }
};
box.addEventListener('change', e => { if (e.target.id == 'er') { $('kp').textContent = e.target.checked ? L.eraseNote : L.keeps; $('kp').classList.toggle('bad', e.target.checked) } });

const can = 'serial' in navigator && !/Android/.test(navigator.userAgent);
$('cannot').hidden = can;
for (const b of document.querySelectorAll('[data-dev]')) {
  b.disabled = !can;
  b.onclick = () => install(b.dataset.dev).catch(async e => { console.error(e); writing = false; await show(L.failed, `<p>${L.failedText}</p><p><small>${esc(e.message || e)}</small></p>`, { stop: L.close }) }).finally(() => box.close());
}
