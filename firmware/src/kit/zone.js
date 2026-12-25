// The time zone of this browser in the form that the device understands (core/src/zone.rs)
const wallOf=tz=>{const f=new Intl.DateTimeFormat('en-US',{timeZone:tz,hourCycle:'h23',year:'numeric',month:'numeric',day:'numeric',hour:'numeric',minute:'numeric'});return t=>{const p=Object.fromEntries(f.formatToParts(t).map(x=>[x.type,x.value]));return Date.UTC(p.year,p.month-1,p.day,p.hour,p.minute)/6e4}};
const zoneOf=(tz,year=new Date().getUTCFullYear(),now=Date.now())=>{
const wall=wallOf(tz),off=m=>wall(m*6e4)-m,plain=`${tz} ${off(Math.floor(now/6e4))}`;let on=null,ends=null,std,sum;
// Every change of the next years: the day, then the minute. A rule has to fit all of them
for(let y=year;y<year+5;y++){const at=[];let a=Date.UTC(y,0,1)/6e4,o=off(a);
for(const z=Date.UTC(y+1,0,1)/6e4;a<z;a+=1440){const n=off(a+1440);if(n==o)continue;let lo=a,hi=a+1440;while(hi-lo>1){const m=(lo+hi)>>1;if(off(m)==o)lo=m;else hi=m}at.push([hi,o,n]);o=n}
if(at.length!=2)return plain;
for(const [t,from,to] of at){const up=to>from,s=new Set();lo=up?from:to,hi=up?to:from;if(std!=null&&(std!=lo||sum!=hi))return plain;std=lo;sum=hi;
for(const k of[0,1,-1,2,-2]){const w=t+from,d=new Date((Math.floor(w/1440)-k)*864e5),m=((w%1440)+1440)%1440+1440*k,dd=d.getUTCDate(),len=new Date(Date.UTC(d.getUTCFullYear(),d.getUTCMonth()+1,0)).getUTCDate();
for(const wk of[dd>len-7&&5,dd<=28&&Math.ceil(dd/7)])if(wk)s.add([d.getUTCMonth()+1,wk,d.getUTCDay(),m].join('.'))}
const was=up?on:ends,both=was?new Set([...was].filter(x=>s.has(x))):s;if(up)on=both;else ends=both}}
return on?.size&&ends?.size?`${tz} ${std} ${sum} ${[...on][0]} ${[...ends][0]}`:plain};
let zoned;const myZone=()=>{if(zoned==null)try{const tz=Intl.DateTimeFormat().resolvedOptions().timeZone;zoned=/^[A-Z][\w+/-]*$/i.test(tz||'')?zoneOf(tz):''}catch{zoned=''}return zoned};
// Minutes between the clock of the device and the one of this browser, when it told us. Set times mean something else then
const zoneGap=()=>{if(!J?.time)return 0;const n=new Date(J.at);return Math.round((Date.parse(J.time.replace(' ','T')+'Z')-Date.UTC(n.getFullYear(),n.getMonth(),n.getDate(),n.getHours(),n.getMinutes()))/6e4)},zoneOff=()=>Math.abs(zoneGap())>=10;
