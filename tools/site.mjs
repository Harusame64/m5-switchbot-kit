// Makes the pages of the site: web/{ja,en}/*.html with the same head, menu and foot around them. Called by tools/install-page.sh
//   node tools/site.mjs <folder>
// The first line of a page is <!-- title | description -->. Stops if a link leads nowhere or something comes from another site
import fs from 'node:fs';
import path from 'node:path';

const out = process.argv[2];
if (!out) throw new Error('to which folder?');
const web = new URL('../web/', import.meta.url);
const SITE = 'https://harusame64.github.io/m5-switchbot-kit/', REPO = 'https://github.com/Harusame64/m5-switchbot-kit';
const PAGES = ['index', 'install', 'official', 'terms', 'privacy', 'licenses'];
const WORDS = {
  ja: { skip: '本文へ', other: 'English', install: '書き込む', official: '正規の配布元', terms: '利用条件・免責事項', privacy: 'プライバシーポリシー', licenses: 'ライセンス', menu: 'メニュー', about: 'このサイトについて', by: '個人開発の非公式プロジェクトです。M5Stack 社、SwitchBot 社とは関係ありません。M5Stack、SwitchBot は各社の商標です。' },
  en: { skip: 'To the text', other: '日本語', install: 'Install', official: 'Official source', terms: 'Terms of use', privacy: 'Privacy policy', licenses: 'Licenses', menu: 'Menu', about: 'About this site', by: 'This is an unofficial personal project, not affiliated with M5Stack or SwitchBot. M5Stack and SwitchBot are trademarks of their owners.' },
};
// GitHub Pages sends no headers of ours, so this is in the page. Scripts and data come from this site only
const CSP = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'";
const file = (page) => (page == 'index' ? '' : `${page}.html`);
const head = (lang, title, about, page, up) => `<!doctype html><html lang="${lang}"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${CSP}">
<meta name="viewport" content="width=device-width,initial-scale=1"><meta name="referrer" content="no-referrer"><title>${title}</title><meta name="description" content="${about}">
<link rel="icon" href="${up}atom-matrix.svg"><link rel="stylesheet" href="${up}site.css">
${['ja', 'en'].map((l) => `<link rel="alternate" hreflang="${l}" href="${SITE}${l}/${file(page)}">`).join('\n')}
<link rel="alternate" hreflang="x-default" href="${SITE}${page == 'index' ? '' : `en/${file(page)}`}">`;

for (const lang of ['ja', 'en']) {
  const W = WORDS[lang], other = lang == 'ja' ? 'en' : 'ja';
  fs.mkdirSync(path.join(out, lang), { recursive: true });
  for (const page of PAGES) {
    const text = fs.readFileSync(new URL(`${lang}/${page}.html`, web), 'utf8').replaceAll('\r\n', '\n');
    const [, title, about] = text.match(/^<!-- (.*?) \| (.*?) -->\n/);
    if (/["<>&]/.test(title + about)) throw new Error(`${lang}/${page}: no quotes or < > & in the first line`);
    const link = (p) => `<a href="${file(p) || './'}"${p == page ? ' aria-current="page"' : ''}>${W[p]}</a>`;
    fs.writeFileSync(path.join(out, lang, `${page}.html`), `${head(lang, `${title} | m5-switchbot-kit`, about, page, '../')}
<link rel="canonical" href="${SITE}${lang}/${file(page)}">
<meta property="og:type" content="website"><meta property="og:site_name" content="m5-switchbot-kit"><meta property="og:title" content="${title}"><meta property="og:description" content="${about}"><meta property="og:url" content="${SITE}${lang}/${file(page)}"><meta property="og:image" content="${SITE}photo.png">
${page == 'install' ? '<script type="module" src="../install.js"></script>' : ''}</head><body>
<a class="skip" href="#main">${W.skip}</a>
<header><nav class="bar" aria-label="${W.menu}"><a class="home" href="./"><img src="../atom-matrix.svg" width="30" height="30" alt="">m5-switchbot-kit</a>${link('install')}${link('official')}<a href="${REPO}">GitHub</a><a href="../${other}/${file(page)}" lang="${other}" hreflang="${other}">${W.other}</a></nav></header>
<main id="main">
${text.slice(text.indexOf('\n') + 1).trim()}
</main>
<footer><nav aria-label="${W.about}">${['official', 'terms', 'privacy', 'licenses'].map(link).join('')}</nav><p>${W.by}</p><p>© 2026 Harusame64</p></footer>
${page == 'install' ? '<dialog id="d" aria-labelledby="dh"></dialog>' : ''}</body></html>
`);
  }
}
// The first page only leads to the one in the language of the browser
fs.writeFileSync(path.join(out, 'index.html'), `${head('en', 'm5-switchbot-kit', 'Runs automations for SwitchBot plugs and Bots on one small M5Stack device.', 'index', '')}
<script src="language.js"></script></head><body><main><h1>m5-switchbot-kit</h1><p><a class="go" href="ja/" lang="ja" hreflang="ja">日本語</a> <a class="go" href="en/">English</a></p></main><footer><p lang="ja">${WORDS.ja.by}</p><p>${WORDS.en.by}</p></footer></body></html>
`);
fs.writeFileSync(path.join(out, 'language.js'), "location.replace(/^ja/.test(navigator.language) ? 'ja/' : 'en/');\n");
for (const name of ['install.js', 'site.css', 'atoms3r.png', 'atom-matrix.svg', 'led-1.svg', 'led-2.svg', 'led-3.svg', 'scenes.png', 'scene-fan.png', 'scene-lamp.png', 'scene-train.png', 'scene-hill.png', 'INSTALL-PAGE-LICENSES.txt']) fs.copyFileSync(new URL(name, web), path.join(out, name));
for (const [from, to] of [['docs/images/atoms3r.png', 'photo.png'], ['docs/images/page-ja.png', 'page-ja.png'], ['docs/images/page-en.png', 'page-en.png'], ['LICENSE', 'LICENSE'], ['THIRD-PARTY-LICENSES.txt', 'THIRD-PARTY-LICENSES.txt']]) fs.copyFileSync(new URL(`../${from}`, web), path.join(out, to));

let bad = 0;
for (const page of ['index.html', ...['ja', 'en'].flatMap((l) => PAGES.map((p) => `${l}/${p}.html`))]) {
  const text = fs.readFileSync(path.join(out, page), 'utf8');
  const say = (what) => { bad++; console.error(`BAD  ${page}: ${what}`) };
  if (/ style=|<style| on[a-z]+=|<script(?! (type="module" )?src=)/.test(text)) say('the Content-Security-Policy does not allow this');
  if (/<(script|img)[^>]* src="https?:|<link rel="(stylesheet|icon)" href="https?:/.test(text)) say('something comes from another site');
  for (const [, to] of text.matchAll(/(?:href|src)="([^"#:]+)(?:#[^"]*)?"/g)) {
    // Made by tools/install-page.sh after this
    if (to.endsWith('SHA256SUMS')) continue;
    const at = path.join(out, path.dirname(page), to);
    if (!fs.existsSync(to.endsWith('/') ? path.join(at, 'index.html') : at)) say(`no ${to}`);
  }
}
if (bad) process.exit(1);
console.log(`the pages are in ${out}`);
