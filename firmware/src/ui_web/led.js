// Fetched when the LED settings are opened (S, $ and hm are those of the page).
// The LED pictures as sbl_core::art draws them, for the previews: [r,g,b] (0-1) for x,y at t seconds
const Y=[1,.72,.08],B=[.1,.4,1],R=[1,.12,.08],W=[.9,.95,1],mul=(c,k)=>c.map(v=>v*k),FX={k:'',t:-9},hue=h=>[0,8,4].map(n=>{const k=(n+h/30)%12;return .5-.5*Math.max(-1,Math.min(k-3,9-k,1))});
const PIC={left(x,y,t){if(x<1||x>3)return;const p=S.plugs.find(p=>p.st=='on'),h=4-y;if(!p)return h||x!=2?null:mul(W,.22);if(p.keep)return mul(Y,.55+.35*Math.sin(t*2-y));const n=Math.max(1,Math.ceil(5*p.left/p.tot));return h<n?mul(Y,h+1==n?.45+.4*Math.sin(t*4):.9):null},
face(x,y,t){const h=S.clk/3600,on=S.plugs.some(p=>p.st=='on'),wow=S.age<3,zz=!on&&!wow&&(h>=23||h<6),c=S.lost?R:on?Y:zz?B:[.2,.9,.8],k=zz?.35+.15*Math.sin(t*1.5):.85,eye=x==1||x==3;
 if(S.lost)return eye&&y==1||y==3&&x>0&&x<4?mul(c,.8):null;if(eye&&y==1)return zz||t%4>.18?mul(c,k):null;if(eye&&!y&&wow)return mul(c,k);if(zz)return y==3&&x==2?mul(c,k):null;
 if(wow)return y>2&&x==2||y==3&&eye?mul(c,k):null;return(on?y==3&&(x==0||x==4)||y==4&&x>0&&x<4:y==3&&x>0&&x<4)?mul(c,k):null},
sky(x,y,t){const h=S.clk/3600,d=h>=6&&h<18,q=d?(h-6)/12:((h+6)%24)/12,sx=q*4,sy=3.2-3*Math.sin(q*Math.PI),g=Math.max(0,1-Math.hypot(x-sx,y-sy)/1.3),e=d?Math.min(1,Math.min(h-6,18-h)/2):0,s=!d&&(x*7+y*13)%5==0?.25+.25*Math.sin(t*2+x*3+y):0,b=d?[.35*(1-e),.12+.2*e,.15+.5*e]:[0,.02,.12];return b.map((v,i)=>v+s+(d?Y:W)[i]*g)},
wave(x,y,t){const m=S.m.liv,v=.5+.5*Math.sin(x*.9+y*.6-t*(.6+m.hum/30));return mul(hue(Math.max(0,Math.min(225,(33-m.temp)*14))),.12+.8*v)},
fire(x,y,t){const p=Math.max(.2,Math.min(1,(S.m.liv.temp-12)/18)),n=.5+.5*Math.sin(t*7+x*2.1)*Math.sin(t*4.3+x*4.7),v=(1.6+3.6*p)*(.6+.4*n)*(1-.13*Math.abs(x-2))-(4-y);return v>0?[Math.min(1,.45+v*.5),Math.min(.8,v*.2),v>3?.12:0]:null},
rain(x,y,t){const p=(t*(4+x*3%4)+x*3.7)%(5+Math.max(0,95-S.m.liv.hum)/6),d=p-y;return d>=0&&d<2?mul([.25,.6,1],1-d/2):mul(B,.05)},
heart(x,y,t){if(!'.#.#. ##### ##### .###. ..#..'.split(' ')[y][x].includes('#'))return;const f=t*(S.plugs.some(p=>p.st=='on')?1.5:.8)%1;return mul([1,.1,.22],.25+.7*Math.min(1,Math.exp(-f*7)+.7*Math.exp(-((f+.7)%1)*7)))},
eq(x,y,t){const m=S.m,w=S.plugs.reduce((a,p)=>a+(p.st=='on'?p.w:0),0),v=[(m.liv.temp-10)/22,m.liv.hum/100,(m.bath.temp-10)/22,m.bath.hum/100,w/50][x]*5+.8*Math.sin(t*5+x*1.9)*Math.sin(t*3.1+x),h=4-y;return h<Math.max(.6,v)?mul(h>3?R:h>2?Y:[.1,.95,.4],.85):null},
radar(x,y,t){const q=Math.PI*2,d=((t*2.2-Math.atan2(y-2,x-2))%q+q)%q,k=Math.exp(-d*1.1);return x==2&&y==2?mul(W,.7):[1,9,18,21,14].includes(y*5+x)?mul(W,.15+.85*Math.exp(-d*.6)):[0,.6*k,.25*k]},
digit(x,y,t){const s=S.lost?'--':S.m.liv.temp.toFixed(1),f=t/.9%(s.length+1),i=f|0,c=s[i];if(!c||f-i>.82)return;const g={0:31599,1:11415,2:29671,3:29647,4:23497,5:31183,6:31215,7:29257,8:31727,9:31695,'.':2,'-':448}[c];return x>0&&x<4&&g>>(14-y*3-x+1)&1?mul(hue(Math.max(0,Math.min(225,(33-S.m.liv.temp)*14))),.9):null},
clock(x,y,t){if(x==2)return y%2&&t%2<1?mul(W,.35):null;const v=hm(S.clk)[x],b=4-y;return b<4?+v>>b&1?mul(x<2?Y:[.2,.85,1],.9):mul(W,.07):null},
life(x,y,t){return LF.g[y*5+x]?mul([.3,1,.45],.9):LF.o[y*5+x]?mul([.1,.4,.9],.35):null},
works(x,y,t){const n=t/2|0,f=t/2%1,cx=1+n*7%3,c=hue(n*137%360);if(f<.35)return x==cx&&Math.abs(y-(4.5-f*10))<.7?mul(W,.8):null;const a=(f-.35)/.65,d=Math.hypot(x-cx,y-1.5);return Math.abs(d-a*4)<.8?mul(c,1-a*.8):d<a*4&&(x*3+y*5+n)%4==0?mul(c,.6*(1-a)):null},
snake(x,y,t){const L=3+2*S.plugs.filter(p=>p.st=='on').length,i=y*5+(y%2?4-x:x),h=t*6%(50+2*L),q=[h-i,h-L-(49-i)].find(v=>v>=0&&v<L);return q!=null?q<1?W:mul([.2,1,.35],1-q/L*.8):null},
rainbow(x,y,t){return mul(hue(((x+y)*28+t*70)%360),.8)}};
const LF={g:Array(25).fill(0),o:[],n:0,a:0},born=()=>{LF.g=LF.g.map(v=>v|(Math.random()<.4))},life=t=>{const n=t*2|0;if(S.age<1&&LF.a>1)born();LF.a=S.age;if(n==LF.n)return;LF.n=n;const g=LF.g;LF.o=g;LF.g=g.map((v,i)=>{let c=0;for(let a=-1;a<2;a++)for(let b=-1;b<2;b++)if(a||b)c+=g[((i/5|0)+a+5)%5*5+(i%5+b+5)%5];return+(c==3||v&&c==2)});if(LF.g.every((v,i)=>v==g[i])||n%30==0)born()};
const css=c=>c?`rgb(${c.map(v=>Math.round(255*Math.sqrt(Math.max(0,Math.min(1,v))))).join()})`:'#22272a';
const calm=matchMedia('(prefers-reduced-motion:reduce)');
let odd=0;const still=()=>calm.matches;
const paint=()=>{if($('leds').hidden||!$('leds').offsetParent||(odd^=1))return;const t=still()?1:performance.now()/1000;if(!still())life(t);else if(!LF.g.some(Boolean))born();
for(const e of document.querySelectorAll('[data-led] .m5'))[...e.children].forEach((i,n)=>i.style.background=css(PIC[e.parentNode.dataset.led]?.(n%5,n/5|0,t)))};
setInterval(paint,60);
