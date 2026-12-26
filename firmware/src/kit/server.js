// The user's own server: how telling it goes, what it is told, an example made by the device itself, and the settings.
// Loaded before app.js, whose names are used only once something is drawn
Object.assign(JA,{srv:'サーバーへの送信（任意）',srvn:'自分のサーバー（AWS など）を用意している人向けの機能です。使わない場合は、空欄のままで問題ありません。',srvno:'送信していません。',srvw:'最初の送信を待っています…',srvk:t=>`送信できています（${t}前）`,srvx:(e,c)=>`送信できていません：${L.err[e]}${c?`（HTTP ${c}）`:''}。${L.errdo[e]}`,
err:{refused:'サーバーが受け取りを拒否しました',http:'サーバーからエラーが返りました',net:'接続できません',config:'認証トークンが未設定です'},errdo:{refused:'認証トークンか、許可している IP アドレスを確かめてください。',http:'接続先URLと、サーバー側の記録を確かめてください。',net:'接続先URL、サーバーの証明書、インターネットの接続を確かめてください。',config:'「設定を変更」から入力してください。'},
url:'接続先URL',tok:'認証トークン',toks:'保存済み（変更しない場合は入力不要）',sedit:'設定を変更',sback:'変更をやめる',stry:'試しに送る',stries:'送っています…',stried:(c,s)=>`試しに送りました：HTTP ${c}（${s}秒）`,striedx:s=>`試しに送りましたが、届きませんでした（${s}秒）`,strylost:'試しに送った結果を確かめられませんでした。もう一度試してください。',
w:['送り先','送り方','送る物','送らない物','成功の条件','使える証明書'],wno:'未設定',whow:'1分ごとに HTTPS で POST。認証トークンは X-Device-Token ヘッダーに入れます。',wwhat:n=>`${n==null?'機器':`機器${n}台`}の値（温湿度、開閉と動き、オン・オフと消費電力、電池、電波の強さ、MACアドレス、付けた名前）、オン・オフなどの履歴、本体の名前と稼働時間`,wnot:'Wi-Fi のパスワード、登録・名前付け・自動化のどれもしていない機器（近所の機器など）',wok:'サーバーが 200 を返すこと。返事の中身は読みません。',wca:'標準では Amazon のものだけ（API Gateway、Lambda など）',
ex:'送るデータの例',exn:'いまの機器の値で本体が作った、次の1回分の中身です。見やすいように改行しています。',exno:'接続先を決める前でも見られます。',exw:'読み込んでいます…',exto:'（接続先）',extok:'＊＊＊＊（保存したトークン）',extokc:'（トークン）',cpj:'JSON をコピー',cpc:'curl でコピー',cped:'コピーしました',cpno:'コピーできませんでした'});
Object.assign(EN,{srv:'Telling a server (optional)',srvn:'For those who run a server of their own (AWS, for example). Otherwise just leave this empty.',srvno:'Nothing is sent.',srvw:'Waiting for the first message…',srvk:t=>`It works (${t} ago)`,srvx:(e,c)=>`It does not work: ${L.err[e]}${c?` (HTTP ${c})`:''}. ${L.errdo[e]}`,
err:{refused:'the server refused the message',http:'the server answered with an error',net:'cannot connect',config:'the access token is not set'},errdo:{refused:'Check the access token, and which IP addresses the server permits.',http:'Check the server URL and the log of the server.',net:'Check the server URL, the certificate of the server and your internet connection.',config:'Enter it under “Change the settings”.'},
url:'Server URL',tok:'Access token',toks:'Saved (leave empty to keep it)',sedit:'Change the settings',sback:'Do not change',stry:'Send one now',stries:'Sending…',stried:(c,s)=>`Sent one now: HTTP ${c} (${s} s)`,striedx:s=>`Tried to send one now, but it did not get through (${s} s)`,strylost:'Could not find out how that went. Please try again.',
w:['To','How','What is sent','What is not','It worked if','Certificates'],wno:'Not set',whow:'POST over HTTPS, once a minute. The access token is in the header X-Device-Token.',wwhat:n=>`The values of ${n==null?'your devices':n==1?'1 device':n+' devices'} (temperature and humidity, open or closed and movement, on or off and power, battery, signal strength, MAC address, the name you gave it), what was turned on and off, and the name of this device and how long it has been running`,wnot:'The password of your Wi-Fi, and devices that you neither chose nor named nor use in an automation (those of neighbors, for example)',wok:'the server answers 200. What else it says is not read.',wca:'Normally only those of Amazon (API Gateway, Lambda and so on)',
ex:'Example of the data',exn:'The next message, made by the device from the present values. The line breaks are only for reading.',exno:'You can see it before you enter a server.',exw:'Loading…',exto:'(server)',extok:'**** (the saved token)',extokc:'(token)',cpj:'Copy the JSON',cpc:'Copy for curl',cped:'Copied',cpno:'Could not copy'});
Object.assign(ANS,{'接続先URLが未設定です':'The server URL is not set'});
const mins=s=>s<120?L.sec1(s):L.min1(Math.round(s/60));
// `msg`: the message as the device would send it. `asked`: how many tries the device had made when the button was pressed. The
// wait has an end; a try takes a minute at most. `boot`: when the device started, in seconds of this page
let msg='',msgAt=0,changing=0,asked=null,askedAt=0,boot=null,tried=()=>'';
const getmsg=async()=>{msgAt=Date.now();try{const r=await fetch('/api/message');if(r.ok)msg=await r.text()}catch{}draw()};
const srvto=()=>{try{return new URL(item('srv'))}catch{}};
const parsed=()=>{try{return JSON.parse(msg)}catch{}};
const pretty=()=>'{\n'+Object.entries(parsed()).map(([k,v])=>`  "${k}": `+(Array.isArray(v)&&v.length?'[\n'+v.map(x=>'    '+JSON.stringify(x)).join(',\n')+'\n  ]':JSON.stringify(v))).join(',\n')+'\n}';
const http=()=>{const u=srvto();return`POST ${u?u.pathname:'/'} HTTP/1.1\nHost: ${u?u.host:L.exto}\nContent-Type: application/json\nX-Device-Token: ${L.extok}\nContent-Length: ${new TextEncoder().encode(msg).length}\n\n${pretty()}`};
const quoted=s=>`'${s.replaceAll("'",`'\\''`)}'`,curl=()=>`curl -X POST ${quoted(item('srv')||`https://${L.exto}/`)} \\\n  -H 'Content-Type: application/json' \\\n  -H ${quoted('X-Device-Token: '+L.extokc)} \\\n  -d ${quoted(msg)}`;
// Browsers have no clipboard for a page without https, only this old way
const toclip=t=>{const e=document.createElement('textarea');e.value=t;e.style.cssText='position:fixed;top:0;opacity:0';e.readOnly=true;document.body.append(e);e.select();let ok=false;try{ok=document.execCommand('copy')}catch{}e.remove();toast(ok?L.cped:L.cpno)};
const srvstate=()=>{const c=J.cloud,e=c?.code==401?'refused':c?.error;return!c?`<p>${L.srvno}</p>`:e?`<p class="warn">${L.srvx(e,c.code)}</p>`:c.awsAge==null?`<p>${L.srvw}</p>`:`<p class="good">${L.srvk(mins(c.awsAge))}</p>`};
const srvform=()=>{const off=!items||booting||saving?' disabled':'';return changing||items&&!item('srv')?`<div class="box fm" style="margin:0;padding:16px"><label>${L.url}<input id="cu" data-k="srv" value="${esc(U.srv??item('srv'))}" maxlength="200" placeholder="https://" autocapitalize="none" autocomplete="off" spellcheck="false"></label><label>${L.tok}<input id="ct" data-k="srv_token" type="password" value="${esc(U.srv_token??'')}" maxlength="128" autocomplete="off" placeholder="${items?.find(i=>i.key=='srv_token')?.set?L.toks:''}"></label><div class="foot">${changing?`<button class="line" id="sx">${L.sback}</button>`:''}<button class="main" id="cv"${off}>${booting?L.booting:saving?L.saving:L.boot}</button></div><p class="sub">${L.bootn}</p></div>`:
`<div class="foot"><button class="line" id="sc"${off}>${L.sedit}</button><button class="main" id="st"${off||!J.cloud||asked!=null?' disabled':''}>${asked!=null?L.stries:L.stry}</button></div>`};
const lost=()=>`<p class="warn">${L.strylost}</p>`;
// With every state `j`, asked for at `t`, before the settings are looked at. After a restart they may be others, also saved from another
// browser, and the device counts from 0 again. The form stays only for what was typed and not saved. A slow answer makes the
// start look earlier, never later, so the latest one counts
const srvnew=(j,t)=>{const b=t/1000-j.uptime;if(boot!=null&&b-boot>5){tried=asked!=null&&j.cloud?lost:()=>'';asked=items=null;msg='';msgAt=0;if(U.srv==null&&!U.srv_token)changing=0;boot=b}boot=Math.max(boot??b,b)};
// At every look, whatever is shown: how the try went
const srvlook=()=>{const c=J.cloud;
if(asked!=null&&c?.tries>asked){const s=(c.tryMs/1000).toFixed(1),code=c.tryCode;tried=()=>code?`<p class="${code==200?'good':'warn'}">${L.stried(code,s)}</p>`:`<p class="warn">${L.striedx(s)}</p>`;asked=null;msgAt=0;msg=''}
if(asked!=null&&Date.now()-askedAt>9e4){tried=lost;asked=null}};
// Each part by itself: the state changes all the time, and nobody could select text or scroll in an example that is always drawn anew
const srvdraw=force=>{if(!msg&&Date.now()-msgAt>9000)getmsg();
const frame=`<div class="fm" style="max-width:760px"><div><h2 style="margin-top:30px">${L.srv}</h2><p class="sub">${L.srvn}</p></div><div id="srvs"></div><div class="box" style="margin:0;padding:16px"><dl class="what" id="srvw"></dl></div><details id="srvd"><summary>${L.ex}</summary><div id="srve"></div></details><div id="srvf"></div></div>`;
if(drawn.srv!==frame){for(const k of['srvs','srvw','srve','srvf'])delete drawn[k];put('srv',frame,1);$('srvd').ontoggle=e=>e.target.open&&Date.now()-msgAt>3000&&getmsg()}
put('srvs',srvstate()+tried(),1);
const what=[`<b>${esc(srvto()?.host||L.wno)}</b>`,L.whow,L.wwhat(parsed()?.devices.length),L.wnot,L.wok,L.wca];put('srvw',L.w.map((t,i)=>`<dt>${t}</dt><dd>${what[i]}</dd>`).join(''));
put('srve',parsed()?`<div class="fm" style="max-width:none"><p class="sub">${L.exn}${item('srv')?'':L.exno}</p><pre tabindex="0">${esc(http())}</pre><div class="foot"><button id="sj">${L.cpj}</button><button id="su">${L.cpc}</button></div></div>`:`<p class="sub">${L.exw}</p>`);
put('srvf',srvform(),force)};
// Another example whenever somebody comes here: they may have chosen or named a device
const anewmsg=()=>{msg='';msgAt=0};addEventListener('hashchange',anewmsg);
document.addEventListener('click',async e=>{const id=e.target.closest('button')?.id;if(id=='t-unit')anewmsg();
if(id=='sc'){changing=1;draw(1)}else if(id=='sx'){changing=0;delete U.srv;delete U.srv_token;draw(1)}
else if(id=='sj')toclip(pretty());else if(id=='su')toclip(curl());
else if(id=='st'){tried=()=>'';asked=J.cloud.tries;askedAt=Date.now();draw(1);if(!await send('/api/try',''))asked=null;loop()}});
