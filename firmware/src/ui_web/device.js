// Settings of the device itself that every app has: its fixed address, and saving, after which it restarts. `items` are the
// stored settings, U what was typed and not saved yet. An app puts `ipform()` into its form
Object.assign(JA,{fix:'IPアドレスを固定',ipa:'IPアドレス',fixn:'ふだんはオフで構いません。オンにすると、いつも同じアドレスで開けます。ルーターにも固定の設定があれば、そちらがより確実です。番号を変えるなら、ルーターが自動で配る範囲の外から選んでください。',ipneed:'IPアドレスを入力してください',saving:'保存しています…',ipbad:{outside:x=>`このアドレスは今の Wi-Fi では使えないため、${x} で動いています。`,taken:x=>`このアドレスはほかの機器が使っているため、${x} で動いています。`,failed:x=>`このアドレスに固定できなかったため、${x} で動いています。`},mac:'MACアドレス'});
Object.assign(EN,{fix:'Fixed IP address',ipa:'IP address',fixn:'Usually not needed. When on, this page is always at the same address. If your router can reserve an address, that is even safer. If you choose another address, pick one outside the range that your router gives out (DHCP range).',ipneed:'Enter an IP address',saving:'Saving…',ipbad:{outside:x=>`That address does not belong to this Wi-Fi. This device uses ${x} instead.`,taken:x=>`Another device is using that address. This device uses ${x} instead.`,failed:x=>`That address could not be set. This device uses ${x} instead.`},mac:'MAC address'});
Object.assign(ANS,{'IP アドレスは 192.168.1.50 の形で入力してください':'Enter the IP address like 192.168.1.50','その IP アドレスは、この Wi-Fi では使えません。いまのアドレスの最後の数字だけを、別の数字に変えてください':'That IP address cannot be used on this Wi-Fi. Take the current one and change only its last number, or try another number','その IP アドレスが空いているか、確かめられませんでした。もう一度保存してください':'Could not check whether that IP address is free. Save again','その IP アドレスは、ほかの機器が使っています':'Another device is using that IP address','Wi-Fi につながっていません。少ししてから、もう一度保存してください':'Not connected to Wi-Fi. Wait a little and save again'});
const item=k=>items?.find(i=>i.key==k)?.value||'';
// The address to save: none if it is not to be fixed
const wantip=()=>U.fix??item('ip')?U.ip??(item('ip')||J.ip||''):'';
const ipform=()=>{const ip=wantip();return`<label class="sw">${L.fix}<input type="checkbox" id="ck"${U.fix??item('ip')?' checked':''}></label>${U.fix??item('ip')?`<label>${L.ipa}<input id="ci" data-k="ip" value="${esc(ip)}" maxlength="15" inputmode="decimal" autocomplete="off"></label>`:''}${ip&&ip==item('ip')&&L.ipbad[J.ipBy]?`<p class="warn" style="margin-top:-8px">${L.ipbad[J.ipBy](esc(J.ip))}</p>`:''}<p class="sub" style="margin-top:-8px">${L.fixn}</p>`};
const tickip=t=>{U.fix=t.checked;delete U.ip;draw(1)};
// Leaves in U.ip what is to be saved, if anything. False if the address is still missing
const settleip=()=>{const w=wantip();if((U.fix??item('ip'))&&!w){toast(L.ipneed);return false}if(w!=item('ip')||!w&&U.ip!=null)U.ip=w;else delete U.ip;return true};
// The first of these addresses at which the device answers. For a minute at most: sometimes joining the Wi-Fi takes a second try
const there=async at=>{for(const end=Date.now()+6e4;Date.now()<end;)try{return await Promise.any(at.map(x=>fetch(`http://${x}/api/status`,{mode:'no-cors',cache:'no-store',signal:AbortSignal.timeout(3000)}).then(()=>x)))}catch{await new Promise(r=>setTimeout(r,1000))}return at[0]};
let saving=0;
// Saves these lines (key=value) and opens the page again where the device is then
const save=async b=>{if(!b)return toast(L.nochg);const was=items.find(i=>i.key=='host'),h=U.host!=null&&U.host!=was?.value?U.host||was?.default||'':'',byip=/^[\d.]+$/.test(location.hostname),name=h||J.host?(h||J.host)+'.local':'',
// The name as well, in case the new address turns out to be taken
// No longer fixed: most likely the address that the router gave before. The name works too, but computers may still have the old address for it
to=U.ip==null||U.ip==item('ip')?[]:U.ip?byip?[U.ip]:U.ip==J.ip?[]:[U.ip,name].filter(x=>x):J.ipAuto!=J.ip?[J.ipAuto,name].filter(x=>x):[];saving=1;draw(1);const ok=await send('/api/settings',b);saving=0;if(!ok)return draw(1);booting=1;draw(1);
// Going to the address that is open already would only follow the #, and load nothing
setTimeout(async()=>{if(!to.length&&h&&!byip)to.push(h+'.local');const at=to.length&&await there(to);if(at&&at!=location.hostname)location.host=at;else{booting=0;items=null;U={};loop()}},20000)};
