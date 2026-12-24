// The heater: AWS decides, so there is no button for the plug here. Only home mode can be switched
let J=null,bad=0,logs=[],items=null,U={},booting=0,subtab='conf',tot=1;
// What the previews of the LED pictures show
const S={plugs:[],m:{liv:{temp:22,hum:50},bath:{temp:20,hum:0}},clk:0,age:1e9,lost:0};
const LOST_S=60,OLD_S=300,AWS_S=180,DDNS_S=900;
const H=()=>J.heater||{},dev=m=>J.devices.find(d=>d.mac==m),len=s=>s<120?L.sec(s):L.mins(Math.round(s/60));
// Seconds without AWS (since the start, if there was none yet)
const quiet=()=>H().awsAge??J.uptime;
const roomc=()=>{const h=H(),d=h.meter&&dev(h.meter),ok=d?.temp!=null&&d.age<=OLD_S,g=ok&&h.target!=null?d.temp-h.target:null;
return`<article class="card"><div><p class="sub">${L.room}</p><p class="big">${ok?`${d.temp.toFixed(1)}<small>℃</small>`:'–'}</p>${ok?`<p class="sub">${L.hum(d.hum)}</p>`:`<p class="warn">${h.meter?L.nometer:L.nometer2}</p>${d?`<p class="sub">${L.seen(L.past(len(d.age)))}</p>`:''}`}</div>
<div class="foot row">${h.target!=null?`<b class="sp">${L.target(h.target.toFixed(1))}</b>`:''}${g!=null?`<span class="sub">${Math.abs(g)<.05?L.just:g<0?L.below((-g).toFixed(1)):L.above(g.toFixed(1))}</span>`:''}</div></article>`};
const reason=p=>{const h=H(),o=h.order,done=o&&h.done==o.id;if(p.doing=='stopping')return L.gooff;if(p.doing=='starting'||p.doing&&!p.on)return L.goon;
if(p.on)return p.left==null?L.other:o?.on&&o.onFor?L.left(len(p.left)):quiet()>AWS_S?L.alone(len(p.left)):o?.on?L.ordered:L.left(len(p.left));
return!o?L.wait:o.on?done?o.onFor?L.over:L.tooff:L.soon:h.mode=='Idle'?L.idle:L.pid};
const plugc=()=>{const h=H(),p=h.plug&&dev(h.plug),far=!p||p.age>LOST_S,busy=p?.doing&&(p.doing!='on'||!p.on),on=p?.on&&!busy&&!far,l=p?.last,o=h.order,tot=o?.on&&o.onFor;
return`<article class="card${on?' on':''}"><div class="row"><svg viewBox="0 0 48 48" aria-hidden="true"><rect class="g" x="8" y="13" width="32" height="24" rx="5"/><path d="M16 19v12M24 19v12M32 19v12M13 37v4M35 37v4"/></svg><div class="sp"><h3>${L.heater}</h3><div class="state">${far?L.lost:busy?L.going:p.on?L.on:L.off}</div></div>${on?`<span class="sub">${p.watts.toFixed(1)} W</span>`:''}</div>
${on&&tot&&p.left!=null?`<div class="bar"><i style="width:${Math.min(100,100*p.left/tot)}%"></i></div>`:''}<div><p>${!h.plug?L.noplug:p?reason(p):''}</p>${h.duty!=null&&h.mode=='PID'?`<p class="sub">${L.duty(Math.round(h.duty*100))}</p>`:''}${l&&!busy?`<p class="sub">${ago(l[2])} ${L.what[l[0]]||''}・${L.why[l[1]]}</p>`:''}</div></article>`};
const homec=()=>{const h=H();return`<article class="card"><label class="sw"><h3>${L.home}</h3><input type="checkbox" id="hm"${h.home?' checked':''}${h.home==null||h.homeBusy?' disabled':''}></label><p class="sub">${L.homen}</p>${h.homeBusy?`<p>${L.homeb}</p>`:h.home==null?`<p>${L.homew}</p>`:h.homeError?`<p class="warn">${L.homee}</p>`:''}</article>`};
const log=()=>logs.length?logs.map(e=>`<li><time>${ago(e.ago)}</time><div class="sp"><b>${e.mac==H().plug?L.heater:'…'+esc(e.mac.slice(-4))}</b><small>${L.why[e.why]}</small></div><b>${L.what[e.what]||''}</b></li>`).join(''):`<li>${L.nolog}</li>`;
// What needs a person, the most urgent first
const alerts=()=>{if(bad>1)return[L.offline];if(!J)return[];const h=H(),p=h.plug&&dev(h.plug),a=[];
if(J.heldUnreadable)a.push(L.unread);if(J.holds.some(m=>{const d=dev(m);return!d||d.age>LOST_S&&d.doing=='stopping'}))a.push(L.holdlost);
if(!h.meter||!h.plug||h.error=='config')a.push(L.noset);else{if(p&&!p.ctl)a.push(L.noctl);if(quiet()>AWS_S)a.push(L.noaws(len(quiet()),L.err[h.error]))}
if(h.ddnsOk===false&&h.ddnsAge>DDNS_S)a.push(L.noddns(len(h.ddnsAge)));return a};
// Settings. U holds what was typed and not saved yet
const it=k=>items?.find(i=>i.key==k),val=k=>U[k]??(it(k)&&lost(it(k))?it(k).default:it(k)?.value??'');
const field=k=>{const i=it(k),[t,n]=L.set[k];if(!i)return'';let f;
if(i.pick){const v=val(k),ds=J.devices.filter(d=>i.pick=='plug'?d.ctl:d.temp!=null).sort((a,b)=>a.mac<b.mac?-1:1);f=`<select id="i-${k}" data-k="${k}"><option value="">${i.value?L.reset:L.pick}</option>${ds.map(d=>`<option value="${d.mac}"${d.mac==v?' selected':''}>${esc(d.name||(lang=='ja'?d.model+' …':'…')+d.mac.slice(-4))}（${d.temp!=null?d.temp.toFixed(1)+'℃':d.on?L.on:L.off}）</option>`).join('')}${v&&!ds.some(d=>d.mac==v)?`<option value="${esc(v)}" selected>…${esc(v.slice(-4))}（${L.lost}）</option>`:''}</select>`}
else f=`<input id="i-${k}" data-k="${k}" maxlength="${i.max}" autocapitalize="none" autocomplete="off" spellcheck="false" value="${esc(val(k))}"${i.secret?` type="password" placeholder="${i.set?L.saved:L.none}"`:''}>`;
return`<label>${t}${k=='host'?`<span class="pre">http://${f}.local</span>`:f}${n?`<p class="sub">${n}</p>`:''}</label>`};
// After a save that was cut short the stored address is empty and nothing is sent. The field shows the default then, and entering the token brings it back
const lost=i=>i.key=='url'&&i.default&&!i.value;
const changed=()=>items.filter(i=>U[i.key]!=null&&(i.secret?U[i.key]!=='':U[i.key]!==i.value)||lost(i)&&U.token);
const unit=()=>{const n=val('night'),[a,b]=!n||n=='off'?[]:n.split('-'),h=H();
return`<div class="fm u"><div><div><b>${L.lng}</b>${seg('lang',[['ja','日本語'],['en','English']],lang)}</div><div><b>${L.look}</b>${seg('look',['','light','dark'].map((k,i)=>[k,L.looks[i]]),theme)}</div>
<div class="box" style="margin:0;padding:16px;display:grid;gap:16px"><h3>${L.link}</h3>${['url','token','meter','plug','ddns','ddns_token'].map(field).join('')}<h3>${L.me}</h3>${field('host')}
<label class="sw">${L.night}<input type="checkbox" id="cn"${a?' checked':''}></label>${a?`<div class="f"><label>${L.from}<input type="time" id="na" value="${a}"></label><label>${L.to}<input type="time" id="nb" value="${b}"></label></div>`:''}<p class="sub" style="margin-top:-8px">${L.nightn}</p>
${val('screen')?`<label>${L.scr}<select id="cr" data-k="screen">${[...new Set(['1','5','10','30','off',val('screen')])].map(x=>`<option value="${x}"${x==val('screen')?' selected':''}>${x=='off'?L.scro:L.mins(+x)}</option>`).join('')}</select></label><p class="sub" style="margin-top:-8px">${L.scrn}</p>`:''}
<div><button class="main" id="cs" style="width:100%"${items&&!booting?'':' disabled'}>${booting?L.booting:L.boot}</button><p class="sub">${L.bootn}</p></div></div></div>
<div><div><h2 style="margin-top:12px">${L.net}</h2><dl><dt>${L.addr}</dt><dd>${esc(location.host)}</dd><dt>${L.up}</dt><dd>${L.upv(J.uptime)}</dd><dt>${L.aws}</dt><dd>${h.awsAge==null?L.never:L.past(len(h.awsAge))}<br>${L.opsv(h.ok||0,h.failed||0)}</dd><dt>${L.ddns}</dt><dd>${h.ddnsOk==null?L.unused:h.ddnsAge<J.uptime-2?L.past(len(h.ddnsAge)):L.never}</dd><dt>${L.ops}</dt><dd>${L.opsv(J.ok,J.failed)}</dd><dt>${L.mem}</dt><dd>${L.memv(J.heap>>10,J.heapMin>>10)}</dd></dl></div></div></div>`};
// "4 dots" and the health, as heater::state draws them
const tone={o:[1,.35,0],g:[.1,.95,.2],y:[1,.7,.05],r:[1,.08,.05],b:[.05,.35,1],w:[.2,.2,.2]};
const health=()=>{const h=H(),p=h.plug&&dev(h.plug),d=h.meter&&dev(h.meter);return!p?.ctl||quiet()>1800?tone.r:d?.temp==null||d.age>OLD_S?tone.y:tone.g};
const mine={dots(x,y,t){const h=H(),d=h.meter&&dev(h.meter),g=d?.temp!=null&&d.age<=OLD_S&&h.target!=null?d.temp-h.target:null;
if(!y&&!x)return h.home?tone.o:null;if(!y&&x==4)return t%3<1?health():null;if(y==2&&x==2)return g==null?null:g<=-.5?tone.b:g>=.5?tone.r:tone.g;return y==4&&h.mode!='Idle'&&h.duty>x/5+1e-4?h.plug&&dev(h.plug)?.on?tone.o:tone.w:null}};
const lights=()=>leds()+(J.art=='dots'?`<h2>${L.leds}</h2><ul class="lg">${L.led.map(([c,t])=>`<li><i style="background:${c}"></i><span>${t}</span></li>`).join('')}</ul>`:'');
const tabof=()=>{const h=location.hash.slice(1);return JA.tabs[h]?h:'home'};
const draw=force=>{L=lang=='ja'?JA:EN;document.documentElement.lang=lang;const k=tabof();
put('nav',Object.keys(L.tabs).map(n=>`<a href="#${n}"${n==k?' aria-current="page"':''}><svg viewBox="0 0 24 24" aria-hidden="true">${NI[n]}</svg>${L.tabs[n]}</a>`).join(''),1);
for(const e of document.querySelectorAll('[data-tab]'))e.hidden=e.dataset.tab!=k;
const a=booting?[]:alerts();put('alert',a.map(t=>`<p>${esc(t)}</p>`).join(''),1);$('alert').hidden=!a.length;if(!J)return;
$('host').textContent=J.host?J.host+'.local':'…';$('clock').textContent=clock();document.title=J.host;
if(k=='home')put('cards',roomc()+plugc()+homec(),force);if(k=='log')put('log',log(),force);if(k!='setup')return;
const p=H().plug&&dev(H().plug),d=H().meter&&dev(H().meter);tot=p?.on&&p.left!=null?Math.max(tot,p.left):1;S.lost=!!H().meter&&!(d?.age<=120);S.plugs=p?[{st:p.on?'on':'idle',left:p.left||1,tot,keep:p.left==null,w:p.watts}]:[];
if(d?.temp!=null)S.m.liv={temp:d.temp,hum:d.hum};S.m.bath={temp:H().target??10,hum:100*(H().duty||0)};S.clk=J.time?J.time.slice(11,13)*3600+J.time.slice(14)*60:43200;
put('sub',Object.keys(L.subs).map(x=>`<button data-sub="${x}" id="t-${x}" aria-pressed="${x==subtab}">${L.subs[x]}</button>`).join(''),1);
$('unit').hidden=subtab!='conf';$('leds').hidden=subtab!='leds';if(subtab=='leds'){put('leds',lights(),force);previews(mine)}else put('unit',unit(),force)};
let turn=0;const load=async()=>{const me=++turn;try{const g=async p=>(await fetch(p)).json(),j=await g('/api/status');if(tabof()=='log')logs=(await g('/api/log')).log;if(tabof()=='setup'&&!items)items=(await g('/api/settings')).items;if(me!=turn)return;J=j;bad=0}catch{bad++}if(me==turn)draw()};
// Next look only after the answer to the last one. Not while the page is out of sight
let due;const loop=async()=>{clearTimeout(due);if(!document.hidden&&!booting)try{await load()}catch(e){console.error(e)}clearTimeout(due);due=setTimeout(loop,J&&(H().homeBusy||J.devices.some(d=>d.doing&&d.doing!='on'))?1000:3000)};
document.addEventListener('visibilitychange',()=>document.hidden||loop());
document.addEventListener('input',async e=>{const t=e.target;if(t.dataset.k)U[t.dataset.k]=t.value;if(t.id=='na'||t.id=='nb')U.night=$('na').value+'-'+$('nb').value;if(t.id=='cn'){U.night=t.checked?'22:00-07:00':'off';draw(1)}
if(t.id=='hm'){t.disabled=true;await send('/api/home',`value=${+t.checked}`);delete drawn.cards;loop()}});
const reboot=async()=>{const b=changed().map(i=>`${i.key}=${val(i.key)}`).join('\n');if(!b)return toast(L.nochg);const h=U.host&&U.host!=it('host').value?U.host:'';if(!await send('/api/settings',b))return;booting=1;draw(1);
setTimeout(()=>{if(h&&location.hostname.endsWith('.local'))location.host=h+'.local';else{booting=0;items=null;U={};loop()}},20000)};
document.addEventListener('click',e=>{const b=e.target.closest('button');if(!b)return;const d=b.dataset;
if(d.lang){keep('lang',lang=d.lang);draw(1)}else if(d.look!=null){keep('look',theme=d.look);look();draw(1)}else if(d.sub){subtab=d.sub;draw(1);load()}else if(d.led)send('/api/art','art='+d.led).then(load);else if(b.id=='cs')reboot()});
addEventListener('hashchange',()=>{draw(1);scrollTo(0,0);load()});draw();loop();
