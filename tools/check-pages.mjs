// Checks the scripts of the pages as a browser gets them: put together, so that a name used twice is found, too.
//   node tools/check-pages.mjs
import fs from 'node:fs';
import vm from 'node:vm';

const src = new URL('../firmware/src/', import.meta.url);
const read = (name) => fs.readFileSync(new URL(name, src), 'utf8').replaceAll('\r\n', '\n');
// As `assemble` in firmware/build.rs
const assemble = (name) => read(name).replace(/\/\*include (.*?)\*\//g, (_, part) => read(part));

let bad = 0;
const check = (name, text) => {
  try {
    new vm.Script(text, { filename: name });
    console.log(`ok   ${name}`);
  } catch (e) {
    bad++;
    console.log(`BAD  ${name}: ${e.message}\n${e.stack.split('\n').slice(0, 2).join('\n').slice(0, 300)}`);
  }
};

// The scripts of one page share their names. As in `pages` in firmware/build.rs
const apps = { kit: ['kit/base.js', 'ui_web/led.js', 'kit/server.js', 'kit/app.js'], heater: ['ui_web/led.js', 'heater/app.js'] };
for (const [app, scripts] of Object.entries(apps)) check(`${app} (${scripts.join(', ')})`, scripts.map(assemble).join('\n'));

const pages = ['kit/page.html', 'heater/page.html', 'setup.html', 'settings.html', '../examples/fan.html'];
for (const page of pages) {
  const inside = [...assemble(page).matchAll(/<script>([\s\S]*?)<\/script>/g)].map((m) => m[1]);
  if (inside.length) check(page, inside.join('\n'));
}
process.exit(bad ? 1 : 0);
