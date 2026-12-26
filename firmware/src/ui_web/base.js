// Shared by the pages: helpers, appearance, tabs, and the request to the device
const $=i=>document.getElementById(i),esc=s=>String(s).replace(/[&<>"']/g,c=>`&#${c.charCodeAt()};`);
const two=n=>String(n|0).padStart(2,'0'),hm=s=>two(s/3600%24)+':'+two(s/60%60);
const keep=(k,v)=>{try{if(v===undefined)return localStorage.getItem(k);localStorage.setItem(k,v)}catch{return null}};
let lang=keep('lang')||(/^ja/.test(navigator.language)?'ja':'en'),theme=keep('look')||'';
const look=()=>{theme?document.documentElement.dataset.theme=theme:delete document.documentElement.dataset.theme};look();
// As a popover it is seen above an open dialog, too
let toastAt;const toast=t=>{const e=$('toast');e.textContent=t;e.hidden=!t;if(t&&e.showPopover){e.popover='manual';e.hidePopover();e.showPopover()}clearTimeout(toastAt);toastAt=setTimeout(()=>e.hidden=true,5000)};
// Draws a part only when it changed, never under a finger or a field in use
let down=0;addEventListener('pointerdown',()=>down=1,true);for(const e of['pointerup','pointercancel'])addEventListener(e,()=>setTimeout(()=>down=0,60),true);
const drawn={},put=(id,html,force)=>{const e=$(id),a=document.activeElement;if(drawn[id]===html)return;
if(!force&&(down||e.contains(a)&&/^(INPUT|SELECT)$/.test(a.tagName)&&a.type!='checkbox'))return;
const f=e.contains(a)&&a.id;drawn[id]=html;e.innerHTML=html;if(f)$(f)?.focus()};
// Gives what the device answered, or false after saying why not
const send=async(path,body,ms)=>{try{const r=await fetch(path,{method:'POST',headers:{'X-SBL':'1'},body,signal:ms?AbortSignal.timeout?.(ms):undefined});if(r.ok)return await r.text()||true;toast(say(await r.text()))}catch{toast(L.offline)}return false};
// Now, or s seconds from now, by the device's clock; when something was, s seconds ago
const clock=(s=0)=>{const t=J.time?.slice(11).split(':');return t?hm((((t[0]*60+ +t[1])*60+s)%86400+86400)%86400):''};
const ago=s=>{if(!J.time)return'';const t=J.time.slice(11).split(':'),n=(t[0]*60+ +t[1])*60;return(s>n?L.yest+' ':'')+clock(-s)};
// A choice of a few buttons; the pictures of the tabs
const seg=(k,a,v)=>`<div class="seg${/dsp|pet/.test(k)?' many':''}" style="margin:4px 0 0">${a.map(([x,t])=>`<button data-${k}="${x}" id="${k}-${x}" aria-pressed="${x==v}">${t}</button>`).join('')}</div>`;
const NI={home:'<path d="M4 11l8-7 8 7v9H4zM10 20v-6h4v6"/>',rules:'<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',log:'<circle cx="12" cy="12" r="8.5"/><path d="M12 7v5l3 2"/>',setup:'<circle cx="12" cy="12" r="3.2"/><circle cx="12" cy="12" r="7"/><path d="M12 2.5V5M12 19v2.5M2.5 12H5M19 12h2.5M5.3 5.3L7 7M17 17l1.7 1.7M18.7 5.3L17 7M7 17l-1.7 1.7"/>'};
