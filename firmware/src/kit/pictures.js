// Pictures of the user: which part of them, made to fit (128x128 dots of 16 bits), and sent one by one
let fix=1,sending='',P=null;
const ownPics=()=>`<p class="sub" style="margin-top:8px">${L.own.hint}</p><ul class="list">${['on','off'].map(w=>`<li><div class="sp"><b>${L.own[w]}</b><br><span class="sub">${sending&&sending.w==w?L.own.wait:L.own.n(J.pics[w])}</span></div>${J.pics[w]&&!sending?`<button data-wipe="${w}" id="w-${w}">${L.own.clear}</button>`:''}<label class="file">${L.own.pick}<input type="file" id="f-${w}" data-pics="${w}" accept="image/*" multiple${sending?' disabled':''}></label></li>`).join('')}</ul><label class="sw">${L.own.fix}<input type="checkbox" id="fix"${fix?' checked':''}></label><p class="sub">${L.own.pace}</p>${seg('pace',Object.entries(L.own.paces),J.pace)}<p class="sub">${L.own.num}</p>${seg('num',Object.entries(L.own.nums),String(J.number))}`;
// The display shows light colors almost white, and is a little green and blue, most in the dark. Measured in a photo of it
const suit=d=>{for(let i=0;i<d.length;i+=4){const g=(d[i]*77+d[i+1]*150+d[i+2]*29)/256;[[1,1],[.86,1.12],[.74,1.25]].forEach(([k,p],n)=>{const c=Math.min(1,Math.max(0,(g+(d[i+n]-g)*.88)/255));d[i+n]=255*k*(c*c*.8+c*.2)**p})}};
const canvas=(w,h)=>{const c=document.createElement('canvas');c.width=w;c.height=h;const g=c.getContext('2d');g.imageSmoothingQuality='high';g.fillRect(0,0,w,h);return[c,g]};
// Phones have little room for canvases, and free it late by themselves
const drop=c=>{if(c.getContext)c.width=c.height=0};
// Opens a file. By halves, or small things would flicker away. 512 dots are enough for the closest look. Not more than about
// 3 MB each, also of a panorama: there may be 32
const opened=async file=>{const u=URL.createObjectURL(file);try{const m=new Image;m.src=u;await m.decode();
for(let w=m.naturalWidth,h=m.naturalHeight,from=m,all=Math.min(1,512/Math.min(w,h),Math.sqrt(786432/w/h));;){const k=Math.max(.5,all);all/=k;const a=Math.max(1,Math.round(w*k)),b=Math.max(1,Math.round(h*k)),[c,g]=canvas(a,b);g.drawImage(from,0,0,a,b);drop(from);from=c;w=a;h=b;if(all>.999)return{c,w,h,z:1,x:w/2,y:h/2}}}finally{URL.revokeObjectURL(u)}};
// The side of the part that is shown; keeps that part within the picture
const side=o=>Math.min(o.w,o.h)/o.z,keepIn=o=>{const h=side(o)/2;o.x=Math.min(o.w-h,Math.max(h,o.x));o.y=Math.min(o.h-h,Math.max(h,o.y))};
const fitted=o=>{let c,s=side(o),x=o.x-s/2,y=o.y-s/2,from=o.c;for(;;){const n=Math.max(128,Math.ceil(s/2)),r=canvas(n,n);c=r[0];r[1].drawImage(from,x,y,s,s,0,0,n,n);if(from!=o.c)drop(from);from=c;s=n;x=y=0;if(n==128)break}
const d=c.getContext('2d').getImageData(0,0,128,128).data,b=new Uint8Array(32768);drop(c);if(fix)suit(d);
// 32 steps of a color would show as bands: a fine pattern hides them
const B=[0,8,2,10,12,4,14,6,3,11,1,9,15,7,13,5];for(let i=0;i<16384;i++){const t=B[(i>>7&3)*4+(i&3)]/16,q=(v,m)=>Math.min(m,v/255*m+t|0),v=q(d[i*4],31)<<11|q(d[i*4+1],63)<<5|q(d[i*4+2],31);b[i*2]=v>>8;b[i*2+1]=v}return b};
const look1=()=>{const o=P.all[P.i],s=side(o),g=$('cc').getContext('2d');keepIn(o);g.imageSmoothingQuality='high';g.fillRect(0,0,512,512);g.drawImage(o.c,o.x-s/2,o.y-s/2,s,s,0,0,512,512);$('cz').value=o.z};
const paintCrop=()=>{const n=P.all.length,last=P.i==n-1;$('crop').innerHTML=`<div class="crop"><h2 id="chead">${L.own.crop}${n>1?` ${P.i+1}/${n}`:''}</h2><p class="sub">${L.own.drag}</p><canvas id="cc" width="512" height="512" tabindex="0" role="img" aria-label="${L.own.drag}"></canvas><label class="zoom">${L.own.zoom}<input type="range" id="cz" min="1" max="4" step="0.01"></label><p class="sub" id="csay" role="status"></p><div class="foot"><button id="cx" class="line">${P.i?L.own.back:L.cancel}</button>${last?'':`<button id="ca" class="line">${L.own.rest}</button>`}<button id="cn1" class="main">${last?L.own.send:L.own.next}</button></div></div>`;look1()};
// From here until the dialog is closed no other pictures can be chosen
const pickPics=async(w,files)=>{const most=J.pics.most,all=[];sending={w};draw(1);for(const f of files.slice(0,most))try{all.push(await opened(f))}catch{for(const o of all)drop(o.c);sending='';draw(1);return toast(L.own.bad(f.name))}
try{P={w,all,i:0,over:files.length>most};paintCrop();$('crop').showModal();$('cc').focus()}catch{for(const o of all)drop(o.c);P=null;sending='';draw(1);toast(L.own.fail)}};
// The dialog stays until all are sent: if that fails, nothing has to be chosen again. Closing it stops the sending
const sendPics=async()=>{const p=P,{w,all,over}=p,lock=on=>{p.busy=on;for(const b of $('crop').querySelectorAll('button,input'))b.disabled=on&&b.id!='cx';$('cx').textContent=p.i&&!on?L.own.back:L.cancel};
const twice=async(u,b)=>await send(u,b,20000)||(await new Promise(r=>setTimeout(r,1500)),P==p&&await send(u,b,20000));
let ok;lock(true);$('csay').textContent=L.own.wait;try{const ready=all.map(fitted);ok=await twice('/api/art','clear='+w);for(let i=0;ok&&P==p&&i<ready.length;i++){$('csay').textContent=L.own.busy(i+1,ready.length);ok=await twice(`/api/picture?on=${+(w=='on')}&i=${i}`,ready[i])}}catch{ok=false}
if(P==p){if(ok){$('crop').close();toast(over?L.own.most(all.length):L.own.done)}else{lock(false);$('csay').textContent=L.own.fail}}load()};
document.addEventListener('change',e=>{const t=e.target;if(t.id=='fix'){fix=t.checked;draw(1)}if(t.dataset.pics&&t.files.length&&!sending){const f=[...t.files];t.value='';pickPics(t.dataset.pics,f)}});
{const C=$('crop'),on=(n,f)=>C.addEventListener(n,f),at=new Map,now=()=>P.all[P.i];
const zoom=(o,z)=>{o.z=Math.min(4,Math.max(1,z));look1()};
on('close',()=>{for(const o of P.all)drop(o.c);P=null;sending='';at.clear();C.innerHTML='';draw(1)});
on('click',e=>{const b=e.target.closest('button')?.id;if(b=='cx'){if(P.i&&!P.busy){P.i--;paintCrop()}else C.close()}if(b=='ca'||b=='cn1'&&P.i==P.all.length-1)sendPics();else if(b=='cn1'){P.i++;paintCrop()}});
on('input',e=>{if(e.target.id=='cz')zoom(now(),+e.target.value)});
on('wheel',e=>{if(e.target.id=='cc'&&!P.busy){e.preventDefault();zoom(now(),now().z*Math.exp(-e.deltaY/500))}});
on('keydown',e=>{const d={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];if(e.target.id!='cc'||!d||P.busy)return;e.preventDefault();const o=now(),s=side(o)/32;o.x+=d[0]*s;o.y+=d[1]*s;look1()});
// One finger moves it, two make it larger or smaller
const apart=()=>{const[a,b]=[...at.values()];return Math.hypot(a.x-b.x,a.y-b.y)||1};
on('pointerdown',e=>{if(e.target.id=='cc'&&!P.busy){e.target.setPointerCapture(e.pointerId);at.set(e.pointerId,{x:e.clientX,y:e.clientY})}});
on('pointermove',e=>{const p=at.get(e.pointerId);if(!p||!P||P.busy)return;const o=now(),k=side(o)/$('cc').clientWidth/at.size,was=at.size>1&&apart();o.x-=(e.clientX-p.x)*k;o.y-=(e.clientY-p.y)*k;p.x=e.clientX;p.y=e.clientY;if(was)o.z=Math.min(4,Math.max(1,o.z*apart()/was));look1()});
for(const n of['pointerup','pointercancel'])on(n,e=>at.delete(e.pointerId))}
