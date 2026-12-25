// The automations: what they say, what they wait for, and the editor. A row is as in /api/status:
// {plug,en,any,mode:'for'|'while'|'stay'|'press' (plug is a Bot),on,rest,cap: hours,max: times an hour,win:[from,to,days],conds:[{t:'temp'|'hum',d,op,v,m: margin}|{t:'at',at:[],days}|
// {t:'moved'|'still'|'open'|'closed'|'dark'|'bright',d,v: minutes}],off: like conds,offAll,st,restLeft}. days: bit 0 is Sunday
const isP=r=>r.mode=='press',KIND={moved:'move',still:'move',open:'door',closed:'door',dark:'light',bright:'light'},lit=c=>KIND[c.t]=='light';
const mm=t=>t.slice(0,2)*60+ +t.slice(3),h5=m=>hm(m%1440*60),WK=[1,2,3,4,5,6,0],PRE={every:127,wd:62,we:65};
const timed=r=>r.en&&(r.win||[...r.conds,...r.off].some(c=>c.t=='at'));
const rowOf=m=>J.rows?.find(r=>r.plug==m),now=()=>J.time&&{m:mm(J.time.slice(11)),d:new Date(J.time.slice(0,10)+'T12:00Z').getUTCDay()};
const dtx=d=>{for(const k in PRE)if(PRE[k]==d)return L[k];return WK.filter(x=>d>>x&1).map(x=>lang=='ja'?L.days[x]:L.wday(x)).join(L.dot)};
const inWin=([a,b,d],{m,d:w})=>{a=mm(a);b=mm(b);const t=d>>w&1;return!!(a<b?t&&m>=a&&m<b:t&&m>=a||m<b&&d>>(w+6)%7&1)};
// Minutes until the next of these times
const nxt=(ts,days)=>{const n=now();let x=1e9;for(let i=0;i<8;i++)if(days>>(n.d+i)%7&1)for(const t of ts){const g=i*1440+mm(t)-n.m;if(g>0&&g<x)x=g}return x};
const nxw=(ts,days)=>{const n=now(),x=n.m+nxt(ts,days),i=x/1440|0,d=!i?L.today:i==1?L.tom:L.wday((n.d+i)%7);return lang=='ja'?`${d}${h5(x)}`:`${h5(x)} ${d}`};
const num=(c,v)=>c.t=='temp'?(v/10).toFixed(1)+'℃':v+'%',val=c=>{const d=dev(c.d);return d?.temp==null||d.age>120?null:c.t=='temp'?Math.round(d.temp*10):d.hum};
// As kit_core::row does it
const see=c=>{const d=dev(c.d),v=c.v*60;if(d?.open==null)return null;if(c.t=='moved'&&d.movedS<=v)return true;if(d.age>60)return null;
return{moved:false,still:d.movedS-d.age>=v,open:d.open&&d.doorS-d.age>=v,closed:!d.open&&d.doorS-d.age>=v,dark:!d.bright,bright:d.bright}[c.t]};
const up=(c,m)=>{const v=c.op=='>'?c.v-m:c.v+m;return c.t=='hum'?Math.max(0,Math.min(100,v)):v},tst=(c,on)=>{if(c.t=='at')return now()?false:null;if(KIND[c.t])return see(c);const v=val(c);const m=on?c.m:0;return v==null?null:c.op=='>'?v>up(c,m):v<up(c,m)};
// `on`: whether to keep it on. The margin counts for that, and light does not, as our own lamp changes it
const full=(r,on)=>{if(r.win){const n=now();if(!n)return null;if(!inWin(r.win,n))return false}if(!r.conds.length)return!!r.win;const a=r.conds.filter(c=>!on||!lit(c)).map(c=>tst(c,on)),y=!!r.any;return a.length? a.includes(y)?y:a.includes(null)?null:!y:null};
const txt=c=>c.t=='at'?L.c.at(dtx(c.days),[...c.at].sort().join(L.dot)):KIND[c.t]?L.c[c.t](N(c.d),c.v):L.c[c.t](N(c.d),c.op,num(c,c.v));
const cursee=(c,d)=>({move:L.motion(d.movedS),door:L.door[+d.open]+(c.v?L.dur(d.doorS):''),light:L.light[+d.bright]})[KIND[c.t]];
const noclk=()=>notime()?L.ck.none:L.noclock;
const cur=c=>c.t=='at'?now()?L.next(nxw(c.at,c.days)):noclk():KIND[c.t]?see(c)==null?L.lost:cursee(c,dev(c.d)):val(c)==null?L.lost:`${L.now} ${num(c,val(c))}`;
const span=([a,b,d])=>`${dtx(d)} ${a}〜${mm(b)<=mm(a)?L.nextd:''}${b}`;
const offs=r=>r.off.map(txt).join(L.or),offnow=r=>r.off.some(c=>c.t!='at'&&tst(c));
const say1=r=>[r.conds.length||r.win?onsay(r):'',r.off.length?L.sayoff(offs(r),r.offAll):''].filter(Boolean).join(L.stop);
const onsay=r=>L.say(r.win&&span(r.win),r.conds.map(txt).join(L[r.any?'or':'and']),isP(r)?L.doPress:!r.conds.length?L.doWin:r.mode=='for'?L.doFor(r.on):r.mode=='stay'?L[r.win?'doStayw':'doStay']:L.doWhile(r.on));
const hint=r=>{const a=r.conds.filter(c=>tst(c)===false).map(c=>c.t=='at'?L.h.at(nxw(c.at,c.days)):KIND[c.t]?L.h[c.t](N(c.d),c.v):L.h[c.t](N(c.d),c.op,num(c,Math.abs(c.v-val(c))+1)));return a.length?L[isP(r)?'waitsp':'waits'](a.join(L[r.any?'orh':'andh'])):L[isP(r)?'soonp':'soon']};
// Why a plug is as it is, or what it waits for
const reason=(m,d)=>{if(!d)return L.lostp;if(d.doing=='stopping')return L.gooff;if(d.doing=='starting'||d.doing&&!d.on)return L.goon;const r=rowOf(m),mine=r&&/^(on|capped)$/.test(r.st);
if(d.on)return r?.en&&r.off.length&&d.left==null&&(r.offAll||mine)?L.offby(offs(r)):mine&&(!r.conds.length||r.mode=='stay')&&r.win?L.until(r.win[1]):d.left==null?L.stays:r?.st=='capped'?L.capn(d.left):mine&&r.mode=='while'&&full(r,1)?L.keeps:L.left(d.left,clock(d.left));
return idle(r)};
// Not turned on while nobody can tell when it would end
const endless=r=>!now()&&r.mode=='stay'&&!r.win&&r.off.some(c=>c.t=='at');
const idle=r=>{if(!r)return L.norule;if(!r.en)return L.paused;if(r.st=='wait')return L.held;if(endless(r))return noclk();if(r.st=='waitoff')return L.heldoff;if(!r.conds.length&&!r.win)return L.offonly;if(offnow(r))return L.offwins;
const y=full(r);
if(r.win&&now()&&!inWin(r.win,now()))return L.outn(nxw([r.win[0]],r.win[2]));if(r.st=='rest')return L.rests(r.restLeft);if(r.st=='limited')return L.limited(r.max);if(y==null)return now()||!r.win&&!r.conds.some(c=>c.t=='at')?L[isP(r)?'nometerp':'nometer']:noclk();return r.st=='past'?y?L.past:L.near:y?L[isP(r)?'soonp':'soon']:hint(r)};
// Why a Bot cannot be pressed, or nothing
const nobot=d=>!d||d.age>60?'lost':d.mode!='press'?'sw':d.locked&&!d.hasKey?'locked':'';
const list=cs=>cs.map(c=>{const v=tst(c);return`<div class="c ${v?'y':v==null?'u':'n'}"><i></i><span>${esc(txt(c))}<small>${esc(cur(c))}</small></span></div>`}).join('');
const rcard=({mac:m,bot:B})=>{const r=rowOf(m),n=esc(N(m));if(!r)return`<article class="card"><h3>${n}</h3><p class="sub">${L.norule}</p><div class="foot"><button class="line" id="e${m}" data-edit="${m}">${L.add}</button></div></article>`;
const x=[r.conds.length&&r.rest?L[B?'rulerp':'ruler'](r.rest):'',r.conds.length&&r.mode=='while'?L.capr(r.cap):''].filter(Boolean).join(L.dot);
return`<article class="card"><label class="sw"><h3>${n}</h3><input type="checkbox" id="n${m}" data-use="${m}" aria-label="${n}: ${L.use}"${r.en?' checked':''}></label><p${r.en?'':' class="sub"'}>${esc(say1(r))}</p>${x?`<p class="sub">${x}</p>`:''}<div>${list(r.conds)}</div>${r.off.length?`<div><p class="sub">${L.whenoff}</p>${list(r.off)}</div>`:''}<p><b>${esc(B?L.b[nobot(dev(m))]||idle(r):reason(m,dev(m)))}</b></p>
<div class="foot">${r.en&&/^wait/.test(r.st)?`<button class="main" id="g${m}" data-again="${m}">${L.again}</button>`:''}<button class="line" id="e${m}" data-edit="${m}" aria-label="${n}: ${L.edit}">${L.edit}</button></div></article>`};
const rules=()=>(zoneOff()||wrong()?`<p class="warn" style="grid-column:1/-1">${zoneOff()||J.clock.state!='confirmed'?L.zoffr(clock()):L.ck.you}</p>`:'')+(J.chosen.length?[...plugs(),...bots()].map(rcard).join(''):`<article class="card"><p>${L.empty}</p></article>`)+`<p class="sub">${L.more}</p>`;
const put1=c=>c.t=='at'?`at:${c.at}/${c.days}`:lit(c)?`${c.t}:${c.d}`:KIND[c.t]?`${c.t}:${c.d}:${c.v}`:`${c.t}:${c.d}:${c.op}:${c.v}:${c.m}`;
const form=(m,r)=>{const n=r.conds.length,s=r.mode=='stay';return`plug=${m}&en=${+r.en}&any=${+r.any}&mode=${s&&!n?'for':r.mode}&on=${s?1:r.on}&rest=${n?r.rest:0}&cap=${r.cap}&max=${r.max}`+(r.win?`&win=${r.win[0]}-${r.win[1]}/${r.win[2]}`:'')+r.conds.map(c=>'&c='+put1(c)).join('')+r.off.map(c=>'&x='+put1(c)).join('')+(r.off.length&&r.offAll?'&xall=1':'')};
// Up to where a condition goes on to apply
const ends=(c,B)=>esc(L[B?'endsp':'ends'](c.op,num(c,up(c,c.m))));
// Editor. D: {m: plug, r: the row being edited, was, auto: its rest is still the usual one for its conditions, det: the details are open, open: the condition open (0.. for on, x0.. for off), isnew}
let D=null;const lst=i=>i[0]=='x'?[D.r.off,i[1]]:[D.r.conds,i],at1=i=>{const[a,n]=lst(i);return a[n]};
const meters=()=>J.devices.filter(d=>d.temp!=null).sort((a,b)=>!!b.name-!!a.name||b.rssi-a.rssi).map(d=>d.mac),copy=x=>JSON.parse(JSON.stringify(x));
const sensors=()=>J.devices.filter(d=>d.open!=null).sort((a,b)=>!!b.name-!!a.name||b.rssi-a.rssi).map(d=>d.mac),SEE={move:{t:'moved',v:3},door:{t:'open',v:0},light:{t:'dark',v:0}};
const fresh=t=>SEE[t]?{...SEE[t],d:sensors()[0]||''}:t=='at'?{t,at:['07:00'],days:62}:{t,d:meters()[0]||'',op:t=='temp'?'<':'>',v:t=='temp'?200:60,m:t=='temp'?5:3};
const sel=(id,k,l,o,v,w='')=>`<label class="${w}">${l}<select id="${id}-${k}" data-k="${k}">${o.map(([a,b])=>`<option value="${a}"${a==v?' selected':''}>${esc(b)}</option>`).join('')}</select></label>`;
const inp=(id,k,l,t,v,a,b,s=1)=>`<label>${l}<input id="${id}-${k}" data-k="${k}" type="${t}" value="${v}"${t=='number'?` min="${a}" max="${b}" step="${s}" inputmode="decimal"`:''} required></label>`;
const days=(id,d)=>`<div class="days w" role="group" aria-label="${L.wdl}">${WK.map(x=>`<button type="button" data-day="${x}" id="${id}-d${x}" aria-label="${L.wday(x)}" aria-pressed="${!!(d>>x&1)}">${L.days[x]}</button>`).join('')}</div><div class="pr w">${Object.keys(PRE).map(k=>`<button type="button" data-pre="${PRE[k]}" id="${id}-p${k}">${L[k]}</button>`).join('')}</div>`;
const ced=(c,i)=>{const id='c'+i;if(D.open!=i)return`<button type="button" class="it" data-open="${i}" id="${id}-it"><span>${esc(txt(c))}</span></button>`;const T=c.t=='temp',K=KIND[c.t]||c.t,from=(l,a)=>sel(id,'d',l,[...new Set([c.d,...a])].filter(Boolean).map(m=>[m,N(m)]),c.d,'w');
return`<div class="box" data-i="${i}"><div class="f">${sel(id,'t',L.kind,['temp','hum','at',...KIND[c.t]||sensors().length?['move','door',...(i+'')[0]=='x'?[]:['light']]:[]].map(k=>[k,L.kinds[k]]),K,'w')}${c.t=='at'?days(id,c.days)+`<div class="ts w">${c.at.map((t,j)=>`<div><input data-ti="${j}" id="${id}-a${j}" type="time" value="${t}" aria-label="${L.kinds.at}" required>${c.at.length>1?`<button type="button" data-tx="${j}" aria-label="${L.del} ${t}">✕</button>`:''}</div>`).join('')}${c.at.length<4?`<button type="button" data-addt="1" id="${id}-add">＋ ${L.addt}</button>`:''}</div>`:
KIND[c.t]?from(L.sensor,sensors())+sel(id,'s',L.is,Object.keys(KIND).filter(k=>KIND[k]==K).map(k=>[k,L.sees[k]]),c.t,lit(c)?'w':'')+(lit(c)?`<p class="sub w">${L[isP(D.r)?'lightp':'lightn']}</p>`:inp(id,'v',c.t=='moved'?L.within:L.lasts,'number',c.v,K=='door'?0:1,60)):
from(L.meter,meters())+inp(id,'v',`${L.val}（${T?'℃':'%'}）`,'number',T?c.v/10:c.v,...(T?[-20,50,.1]:[1,99]))+sel(id,'op',L.cmp,[['<',L.under],['>',L.over]],c.op)}</div><div class="foot" style="margin-top:12px"><button type="button" class="line" data-delc="${i}">${L.del}</button><button type="button" data-open="-1" class="main">${L.done}</button></div></div>`};
const pick=(k,o,v,no)=>`<div class="seg">${o.map(([a,b])=>`<button type="button" data-p="${k}" data-v="${a}" id="s-${a}" aria-pressed="${a==v}"${a==no?' disabled':''}>${b}</button>`).join('')}</div>`;
const paintForm=f=>{const r=D.r,B=isP(r),at=r.conds.some(c=>c.t=='at'),n=r.conds.length,nw=at||n>0&&(r.any&&n>1?r.conds.some(lit):r.conds.every(lit));if(nw&&r.mode=='while')r.mode='for';const cl=r.conds.filter(c=>c.op),low=/^(for|press)$/.test(r.mode)||cl.length?1:0;r.rest=D.auto?cl.length?10:low:Math.max(r.rest,low);const y=$('dlg').scrollTop,
bad=r.win?r.conds.filter(c=>c.t=='at').flatMap(c=>c.at.filter(t=>WK.some(d=>c.days>>d&1&&!inWin(r.win,{m:mm(t),d})))):[];
$('dlg').innerHTML=`<form id="rf" novalidate><div class="sh"><h2 id="dt" style="margin:0">${esc(L.title(N(D.m)))}</h2>
${B?`<p class="sub">${L.botn}</p>`:''}<div><h3>${L[B?'whenp':'when']}</h3>${n>1?pick('any',[[0,L.all],[1,L.any1]],+r.any):''}${r.conds.map(ced).join('')}${n?'':`<p class="sub" style="margin-bottom:8px">${B?L.pickp:r.win?L.nocond:r.off.length?L.offonly:L.pickc}</p>`}${n<3?`<button type="button" id="addc" data-new="">＋ ${L.addc}</button>`:''}${bad.length?`<p class="warn">${L.outw}${bad.join(L.dot)}</p>`:''}</div>
${B?'':n?`<div><h3>${L.mode}</h3>${pick('mode',[['for',L.m_for],['while',L.m_while],['stay',L.m_stay]],r.mode,nw&&'while')}${r.mode=='stay'?`<p class="${r.win||r.off.length?'sub':'warn'}" style="margin-top:6px">${L[r.win?'stayw':r.off.length?'stayo':'stayn']}</p>`:`<div class="f">${inp('r','on',r.mode=='for'?L.onmin:L.onmin2,'number',r.on,1,60)}</div>${nw?`<p class="sub" style="margin-top:6px">${L.nowhile}</p>`:''}`}</div>`:''}
<div><label class="sw"><h3 style="margin:0">${L.win}</h3><input type="checkbox" id="du"${r.win?' checked':''}></label>${r.win?`<div class="box" data-i="w"><div class="f">${days('w',r.win[2])}${inp('w','0',L.from,'time',r.win[0])}${inp('w','1',L.to,'time',r.win[1])}<p class="sub w">${L[B?'winp':'winn']}</p></div></div>`:''}</div>
${B?'':`<div><h3>${L.whenoff}</h3>${r.off.map((c,i)=>ced(c,'x'+i)).join(`<p class="sub">${L.orx}</p>`)}${r.off.length<2?`<button type="button" id="addx" data-new="x">＋ ${L.addc}</button>`:''}${r.off.length?`<label class="sw" style="margin-top:10px">${L.offall}<input type="checkbox" id="da"${r.offAll?' checked':''}></label><p class="sub">${r.offAll?L.offalln:L.offmine}</p>`:''}</div>`}
${n?`<details id="det"${D.det?' open':''}><summary>${L.det}</summary><p class="sub">${L.detn}</p><div class="f">${inp('r','rest',L[B?'restp':'rest'],'number',r.rest,low,120)}${r.mode=='while'?inp('r','cap',L.cap,'number',r.cap,1,12):''}${inp('r','max',L[B?'maxp':'max'],'number',r.max,1,30)}${B||r.mode=='while'?r.conds.map((c,i)=>c.op?`<div class="w" data-i="${i}">${inp('m'+i,'m',esc(L.margin(txt(c))),'number',c.t=='temp'?c.m/10:c.m,0,c.t=='temp'?5:20,c.t=='temp'?.1:1)}<p class="sub" id="mn${i}">${ends(c,B)}</p></div>`:'').join(''):''}</div></details>`:''}
${D.isnew?'':`<button type="button" class="line" id="delr">${D.ask?L.delq:L.delr}</button>`}</div>
<div class="act"><p id="sm" class="sub"></p><p id="pv" role="status"></p><div class="foot"><button type="button" class="line" id="no">${D.drop?L.drop:L.cancel}</button><button class="main" id="ok">${L.save}</button></div></div></form>`;$('dlg').scrollTop=y;verdict();if(f)$(f)?.focus({preventScroll:true})};
const same=()=>D.r.win&&D.r.win[0]==D.r.win[1],verdict=()=>{const r=D.r,e=$('pv');if(!e)return true;if($('det')?.querySelector(':invalid'))$('det').open=true;const none=!r.conds.length&&(isP(r)||!r.win&&!r.off.length)||same(),y=none?0:full(r),out=r.win&&now()&&!none&&!inWin(r.win,now());
$('sm').textContent=none?'':say1(r);e.textContent=same()?L.samet:none?'':D.drop?L.dropq:!r.en?L.paused:out?L.pvo:isP(r)?L.pvp:y==null||endless(r)?L.pvu:y&&!offnow(r)&&!dev(D.m)?.on?L.pvy:L.pvn;return!($('ok').disabled=none||!!$('dlg').querySelector('input:invalid'))};
const edit=m=>{const r=rowOf(m);D={m,isnew:!r,auto:!r,open:r?-1:0,r:r?copy(r):{en:1,any:0,...(bots().some(b=>b.mac==m)?{mode:'press',on:1}:{mode:'for',on:10}),rest:10,cap:2,max:30,conds:[fresh(meters().length?'temp':'at')],off:[]}};paintForm();D.was=form(m,D.r);$('dlg').showModal()};
const bye=()=>{if(form(D.m,D.r)!=D.was&&!D.drop){D.drop=1;paintForm('no')}else $('dlg').close()};
$('dlg').addEventListener('cancel',e=>{e.preventDefault();bye()});$('dlg').addEventListener('close',()=>{const m=D?.m;D=null;draw(1);$('e'+m)?.focus()});
$('dlg').addEventListener('submit',async e=>{e.preventDefault();if(verdict()&&await act('/api/rule',form(D.m,D.r)))$('dlg').close()});
$('dlg').addEventListener('input',e=>{const t=e.target,r=D.r,k=t.dataset.k,i=t.closest('[data-i]')?.dataset.i;D.drop=0;
if(t.id=='du'){r.win=t.checked?['08:00','22:00',127]:undefined;return paintForm('du')}if(t.id=='da'){r.offAll=t.checked;return paintForm('da')}const box=t.closest('label')||t.parentNode;box.querySelector('.warn')?.remove();
if(!t.validity.valid){if(t.type=='number')box.insertAdjacentHTML('beforeend',`<small class="warn">${L.range(t.min,t.max)}</small>`);return verdict()}
if(t.dataset.ti)at1(i).at[t.dataset.ti]=t.value;else if(k=='t'){const[a,n]=lst(i);a[n]=fresh(t.value);return paintForm(t.id)}else if(k=='s'){at1(i).t=t.value;return paintForm(t.id)}else if(i=='w')r.win[k]=t.value;else if(i!=null)at1(i)[k]=k=='v'||k=='m'?Math.round(t.value*(at1(i).t=='temp'?10:1)):t.value;else if(k)r[k]=+t.value;if(k=='rest')D.auto=0;if($('mn'+i)){$('mn'+i).innerHTML=ends(at1(i),isP(r));$('m'+i+'-m').parentNode.firstChild.data=L.margin(txt(at1(i)))}verdict()});
$('dlg').addEventListener('toggle',e=>{if(D&&e.target.id=='det'){D.det=e.target.open;verdict()}},true);
$('dlg').addEventListener('click',async e=>{const b=e.target.closest('button');if(!b)return;const d=b.dataset,r=D.r,i=b.closest('[data-i]')?.dataset.i;if(b.id=='no')return bye();D.drop=0;
if(d.day||d.pre){const v=i=='w'?r.win[2]:at1(i).days,n=d.pre?+d.pre:v^1<<d.day||v;if(i=='w')r.win[2]=n;else at1(i).days=n;paintForm(b.id)}
else if(d.tx){at1(i).at.splice(d.tx,1);paintForm(`c${i}-a0`)}else if(d.addt){const a=at1(i).at;a.push('12:00');paintForm(`c${i}-a${a.length-1}`)}
else if(d.p){if(r.mode=='stay'&&d.p=='mode'&&r.on==1)r.on=10;r[d.p]=d.p=='any'?+d.v:d.v;paintForm(b.id)}else if(d.open){const x=$('dlg').querySelector('.box input:invalid');if(x)return x.focus();const o=D.open;D.open=d.open;paintForm(D.open<0?`c${o}-it`:`c${D.open}-t`)}
else if(d.new!=null){const x=$('dlg').querySelector('.box input:invalid');if(x)return x.focus();const a=d.new?r.off:r.conds;a.push(d.new?{t:'at',at:['23:00'],days:127}:fresh(meters().length?'temp':'at'));D.open=d.new+(a.length-1);paintForm(`c${D.open}-t`)}else if(d.delc){const[a,n]=lst(d.delc);a.splice(n,1);D.open=-1;paintForm(d.delc[0]=='x'?'addx':'addc')}
else if(b.id=='delr'){if(!D.ask){D.ask=1;paintForm('delr')}else if(await act('/api/rule','del='+D.m))$('dlg').close()}});
