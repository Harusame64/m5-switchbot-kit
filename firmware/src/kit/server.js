// The user's own server: how telling it goes, its settings, what it is told, and an example made by the device itself.
// Loaded before app.js, whose names are used only once something is drawn
Object.assign(JA,{srv:'サーバーへの送信（任意）',srvn:'自分のサーバー（AWS など）に、機器の値を1分ごとに送る機能です。使わない場合は、このままで問題ありません。',srvl:'読み込んでいます…',srvw:'最初の送信を待っています…（起動の約30秒後）',srvk:t=>`送信できています（${t}前）`,srvx:(e,c)=>(e=='net'?'送信を確認できません':'送信できていません')+(c?`（HTTP ${c}）`:''),
errdo:{refused:'サーバーが受け取りを拒否しました。接続先URL（ステージ名やパスまで）と認証トークンを確認してください。IPアドレスで制限している場合は、それも確認してください。',http:'サーバーが 200 以外を返しました。接続先URL（ステージ名やパスまで）と、サーバー側の記録を確認してください。',net:'サーバーから応答がありません。接続先URL、サーバーの証明書、インターネットの接続を確認してください。',config:'認証トークンが未設定です。「設定を変更」から入力してください。'},
url:'接続先URL',tok:'認証トークン',toks:'保存済み',tokn:'保存済みです。接続先URLかトークンを変えるときに、入力してください（半角英数字と記号）。',tokn1:'サーバー側と同じ文字列を入力します（半角英数字と記号）。',toku:'接続先URLと認証トークンの両方を入力してください',sset:'設定する',sedit:'設定を変更',stry:'試しに送る',stries:'送っています…',stried:(ok,c,s)=>`試した結果：${ok?'成功':'失敗'}（${c?'HTTP '+c:'応答なし'}・${s}秒）`,strylost:'試した結果を確認できませんでした。もう一度試してください。',squit:'送信をやめる（接続先とトークンを消す）',squit2:'もう一度押すと、送信をやめて再起動します',
priv:'送る内容・送らない内容',told:n=>[['送る内容',`登録・名前付け・自動化のどれかをした機器${n==null?'':`（いまは${n}台）`}の値（温湿度、開閉と動き、オン・オフ、消費電力、電池、電波の強さ、MACアドレス、付けた名前）と、その操作の履歴（理由や、登録を外したときのオフを含む）、本体の名前と稼働時間`],['送らない内容','Wi-Fi のパスワード、近所の機器など、上のどれもしていない機器の値や履歴']],
ex:'サーバーを作る人向け',how2:[['送り方','起動の約30秒後から、1分ごとに HTTPS で POST します。「試しに送る」を押すと、すぐに送ります。'],['認証トークン','自分で決めた文字列です（半角英数字と記号で128文字まで）。X-Device-Token ヘッダーに入れて送るので、サーバー側で照合してください。'],['成功の条件','200 を返すこと。201 や 204 は失敗とみなします。返事の中身は読みません。'],['対応する証明書','標準では Amazon のものだけ（API Gateway、Lambda など）']],
exn:'いまの機器の値で作った、次に送るデータの例です。見やすいように改行しています。',exto:'（接続先）',extok:'＊＊＊＊（保存したトークン）',extokc:'（トークン）',cpj:'JSON をコピー',cpc:'curl コマンドをコピー',cpn:'curl は macOS・Linux・Git Bash 用です。（トークン）は書き換えてください。証明書は本体と違う基準で確認されます。',cped:'コピーしました',cpno:'コピーできませんでした'});
Object.assign(EN,{srv:'Telling a server (optional)',srvn:'Sends the values of your devices to a server of your own (AWS, for example) once a minute. If you have none, just leave this as it is.',srvl:'Loading…',srvw:'Waiting for the first message… (about 30 seconds after the start)',srvk:t=>`It works (${t} ago)`,srvx:(e,c)=>(e=='net'?'Cannot tell whether it works':'It does not work')+(c?` (HTTP ${c})`:''),
errdo:{refused:'The server refused the message. Check the server URL (with its stage and path) and the access token. If the server permits only some IP addresses, check those, too.',http:'The server did not answer 200. Check the server URL (with its stage and path) and the log of the server.',net:'The server does not answer. Check the server URL, the certificate of the server and your internet connection.',config:'The access token is not set. Enter it under “Change the settings”.'},
url:'Server URL',tok:'Access token',toks:'Saved',tokn:'One is saved. Enter it to change the server URL or the token (letters, digits and symbols).',tokn1:'The same text as on your server (letters, digits and symbols).',toku:'Enter both the server URL and the access token',sset:'Set up',sedit:'Change the settings',stry:'Send one now',stries:'Sending…',stried:(ok,c,s)=>`Result: ${ok?'it worked':'it failed'} (${c?'HTTP '+c:'no answer'}, ${s} s)`,strylost:'Could not find out how that went. Please try again.',squit:'Stop sending (forget the URL and the token)',squit2:'Press again to stop sending and restart',
priv:'What is sent and what is not',told:n=>[['Sent',`The values of the devices that you chose, named or use in an automation${n==null?'':` (${n} now)`}: temperature and humidity, open or closed and movement, on or off, power, battery, signal strength, MAC address and the name you gave it. What was done with them, and why, also that one went off as you removed it. The name of this device and how long it has been running`],['Not sent','The password of your Wi-Fi, and values or history of any other device (those of neighbors, for example)']],
ex:'For those who write the server',how2:[['How','POST over HTTPS, once a minute, from about 30 seconds after the start, and at once with “Send one now”.'],['Access token','Any text that you decide on (up to 128 letters, digits and symbols). It comes in the header X-Device-Token, and your server should check it.'],['It worked if','the server answers 200. Also 201 or 204 count as failed. What else it says is not read.'],['Certificates','Normally only those of Amazon (API Gateway, Lambda and so on)']],
exn:'The next message, made from the present values. The line breaks are only for reading.',exto:'(server)',extok:'**** (the saved token)',extokc:'(token)',cpj:'Copy the JSON',cpc:'Copy the curl command',cpn:'The curl command is for macOS, Linux and Git Bash. Put your token in place of (token). It judges certificates differently from this device.',cped:'Copied',cpno:'Could not copy'});
Object.assign(ANS,{'接続先URLが未設定です':'The server URL is not set'});
const mins=s=>s<120?L.sec1(s):L.min1(Math.round(s/60));
// `msg`: the message as the device would send it. `V`: what was typed here; `from`: the address when the form was opened, which a new token
// is meant for (another browser may save another one meanwhile). `asked`: the number of the try we wait for (at first unknown),
// `by`: of which start of the device. The wait has an end; a regular message under way may come first, each takes a minute at most.
// `seen`: how many messages there had been with the one whose result is shown. `boot`: changes when the device restarts; `stale`: then
// its settings may be others
let msg='',msgAt=0,msgs=0,changing=0,quit=0,V={},from='',asked=null,by=0,askedAt=0,seen=0,boot=null,stale=0,tried=()=>'';
const getmsg=async()=>{const me=++msgs;msgAt=Date.now();try{const r=await fetch('/api/message'),t=await r.text();if(me!=msgs)return;if(r.ok)msg=t}catch{}draw()};
const srvto=()=>{try{return new URL(item('srv'))}catch{}},hastok=()=>items?.find(i=>i.key=='srv_token')?.set;
const parsed=()=>{try{return JSON.parse(msg)}catch{}};
const pretty=()=>'{\n'+Object.entries(parsed()).map(([k,v])=>`  "${k}": `+(Array.isArray(v)&&v.length?'[\n'+v.map(x=>'    '+JSON.stringify(x)).join(',\n')+'\n  ]':JSON.stringify(v))).join(',\n')+'\n}';
const http=()=>{const u=srvto();return`POST ${u?u.pathname:'/'} HTTP/1.1\nHost: ${u?u.host:L.exto}\nContent-Type: application/json\nX-Device-Token: ${hastok()?L.extok:L.extokc}\nContent-Length: ${new TextEncoder().encode(msg).length}\n\n${pretty()}`};
const quoted=s=>`'${s.replaceAll("'",`'\\''`)}'`,curl=()=>`curl -i -X POST ${quoted(item('srv')||`https://${L.exto}/`)} \\\n  -H 'Content-Type: application/json' \\\n  -H ${quoted('X-Device-Token: '+L.extokc)} \\\n  -d ${quoted(msg)}`;
// Browsers have no clipboard for a page without https, only this old way
const toclip=t=>{const was=document.activeElement,e=document.createElement('textarea');e.value=t;e.style.cssText='position:fixed;top:0;opacity:0';e.readOnly=true;document.body.append(e);e.select();let ok=false;try{ok=document.execCommand('copy')}catch{}e.remove();was?.focus({preventScroll:true});toast(ok?L.cped:L.cpno)};
const unknown=()=>!items||stale,wrong2=()=>J.cloud?.code==401?'refused':J.cloud?.error;
const srvstate=()=>{const c=J.cloud,e=wrong2();return booting?`<p>${L.booting}</p>`:unknown()?`<p class="sub">${L.srvl}</p>`:!item('srv')?`<p class="sub">${L.srvn}</p>`:
(!c||!e&&c.awsAge==null?`<p>${L.srvw}</p>`:e?`<p class="bad">${L.srvx(e,c.code)}</p><p>${L.errdo[e]}</p>`:`<p class="good">${L.srvk(mins(c.awsAge))}</p>`)+(changing?'':`<p style="margin-top:12px;overflow-wrap:anywhere"><small>${L.url}</small>${esc(item('srv'))}</p>`)};
const srvform=()=>{const off=unknown()||booting||saving?' disabled':'',no=booting||saving?' disabled':'',e=wrong2(),set=item('srv');return changing?`<div class="box fm" style="margin:0;padding:16px"><label>${L.url}<input id="cu" type="url" value="${esc(V.srv??from)}" maxlength="200" placeholder="https://" autocapitalize="none" autocomplete="off" spellcheck="false"${no}></label><div><label>${L.tok}<input id="ct" type="password" value="${esc(V.tok??'')}" maxlength="128" autocomplete="off" placeholder="${hastok()?L.toks:''}"${no}></label><p class="sub">${hastok()?L.tokn:L.tokn1}</p></div><div><div class="foot"><button class="line" id="sx"${off}>${L.cancel}</button><button class="main" id="cv"${off}>${booting?L.booting:saving?L.saving:L.boot}</button></div><p class="sub">${L.bootn}</p></div></div>${set?`<button class="quit" id="sq"${off}>${quit?L.squit2:L.squit}</button>`:''}`:
unknown()?'':!set?`<button class="line" id="sc"${off}>${L.sset}</button>`:`<div class="foot"><button${e?' class="line"':''} id="st"${off||(J.cloud&&e!='config'?'':' disabled')}${asked!=null?' aria-disabled="true"':''}>${asked!=null?L.stries:L.stry}</button><button ${e?'class="main" ':''}id="sc"${off}>${L.sedit}</button></div>`};
const count=()=>J.cloud?J.cloud.ok+J.cloud.failed:0,result=(f,n)=>{tried=f;asked=null;seen=n},lost=()=>`<p class="bad">${L.strylost}</p>`;
// With every state `j`, before the settings are looked at. After a restart they may be others, also saved from another browser. The form
// stays only for what was typed and not saved
const srvnew=j=>{if(boot!=null&&j.boot!=boot){if(asked==null)tried=()=>'';else if(asked<1/0&&by!=j.boot)result(lost,j.cloud?j.cloud.ok+j.cloud.failed:0);stale=1;anewmsg();if(V.srv==null&&!V.tok)changing=0}boot=j.boot};
// At every look, whatever is shown: how the try went. Once a later message was sent, the state above says more than an old try
const srvlook=()=>{const c=J.cloud;if(!c){asked=null;tried=()=>''}
if(asked!=null&&asked<1/0&&J.boot!=by)result(lost,count());
if(J.boot==boot&&asked==null&&count()!=seen)tried=()=>'';
if(asked!=null&&J.boot==by&&c?.tries>=asked){const s=(c.tryMs/1000).toFixed(1),n=c.tryCode;result(()=>`<p class="${n==200?'good':'bad'}">${L.stried(n==200,n,s)}</p>`,c.trySent);anewmsg();if(count()!=seen)tried=()=>''}
if(asked!=null&&Date.now()-askedAt>15e4)result(lost,count())};
const list2=a=>`<dl class="what">${a.map(([t,d])=>`<dt>${t}</dt><dd>${d}</dd>`).join('')}</dl>`;
// Each part by itself: the state changes all the time, and nobody could select text or scroll in an example that is always drawn anew
const srvdraw=force=>{if(!msg&&Date.now()-msgAt>9000)getmsg();
const frame=`<h2>${L.srv}</h2><div id="srvs"></div><div id="srvf"></div><div id="srvt" role="status"></div><div><details id="srvp"><summary>${L.priv}</summary><div id="srvw"></div></details><details id="srvd"><summary>${L.ex}</summary>${list2(L.how2)}<div id="srve"></div></details></div>`;
if(drawn.srv!==frame){for(const k of['srvs','srvf','srvt','srvw','srve'])delete drawn[k];put('srv',frame,1);$('srvd').ontoggle=e=>e.target.open&&Date.now()-msgAt>3000&&getmsg()}
put('srvs',srvstate(),1);put('srvt',booting?'':tried(),1);$('srvp').hidden=!changing&&!item('srv');
put('srvw',list2(L.told(parsed()?.devices.length)));
put('srve',parsed()?`<p class="sub">${L.exn}</p><pre tabindex="0">${esc(http())}</pre><div class="foot"><button id="sj">${L.cpj}</button><button id="su">${L.cpc}</button></div><p class="sub">${L.cpn}</p>`:`<p class="sub">${L.srvl}</p>`);
// A form that is to go does so also with the cursor in it
put('srvf',srvform(),force||!changing)};
// Another example whenever somebody comes here: they may have chosen or named a device
const anewmsg=()=>{msg='';msgAt=0;msgs++};addEventListener('hashchange',anewmsg);
// Saves only what belongs here: what was typed above stays as it is, not saved. Then the device restarts, at the same address
const srvsave=async lines=>{saving=1;draw(1);const ok=await send('/api/settings',lines.join('\n'));saving=0;if(ok){booting=1;asked=null;tried=()=>'';setTimeout(async()=>{booting=changing=0;V={};stale=1;await loop();draw(1)},20000)}draw(1)};
document.addEventListener('input',e=>{if(e.target.id=='cu')V.srv=e.target.value.trim();if(e.target.id=='ct')V.tok=e.target.value.trim()});
document.addEventListener('click',async e=>{const id=e.target.closest('button')?.id,sure=quit;if(quit){quit=0;if(id!='sq')draw(1)}if(id=='t-unit')anewmsg();
if(id=='sc'){changing=1;V={};from=item('srv');draw(1);$('cu').focus()}else if(id=='sx'){changing=0;V={};draw(1);$('sc')?.focus()}
else if(id=='sq'){if(sure)srvsave(['srv=']);else{quit=1;draw(1)}}
// The token always goes with the address it was typed for
else if(id=='cv'){const to=V.srv??from,now=item('srv');if(!to&&now){quit=1;draw(1);$('sq').focus()}else if(to==now&&!V.tok)toast(L.nochg);else if(!to||!V.tok)toast(L.toku);else srvsave(['srv='+to,'srv_token='+V.tok])}
else if(id=='sj'||id=='su'){if(parsed())toclip(id=='sj'?pretty():curl());else toast(L.srvl)}
else if(id=='st'&&asked==null){tried=()=>'';asked=1/0;askedAt=Date.now();draw(1);const r=await send('/api/try','');[by,asked]=r?r.split(' ').map(Number):[0,null];loop()}});
