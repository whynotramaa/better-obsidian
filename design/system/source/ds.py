import re,os,sys
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from icons import *
FN={'Matter':'Matter','Inter':'Inter','Schibsted Grotesk':'SchibstedGrotesk','Geist':'Geist','Hanken Grotesk':'HankenGrotesk','Literata':'Literata','Source Serif':'SourceSerif','Newsreader':'Newsreader','Atkinson Hyperlegible':'Atkinson','Geist Mono':'GeistMono','JetBrains Mono':'JetBrainsMono'}
LT=dict(frame='#eeedeb',panel='#fbfaf9',sunk='#f4f3f1',line='#e5e4e1',strong='#cccac6',text='#232221',mut='#5a5956',faint='#666460',icon='#7a7874',glyph='#45433f',tick='#e0601c',dot='#e0246f',star='#d99512',raise_='#ffffff',float='#ffffff',hover='#e4e2df',acc='#232221',onacc='#ffffff',accs='#f3f2ef',sel='#f1f0ed',mark='#f7e6ae')
DK=dict(frame='#222326',panel='#2b2c30',sunk='#36383d',line='#45474e',strong='#5b5d63',text='#ececef',mut='#b7b9bf',faint='#afb1b8',icon='#b0b2b9',glyph='#d3d4da',tick='#ff9460',dot='#ff6fac',star='#f3bb4a',raise_='#43454c',float='#323338',hover='#3a3c42',acc='#ececef',onacc='#1b1c1f',accs='#33353a',sel='#3d3f46',mark='#66581f')
LAB={'Grey':('#eae9e6','#55554f','#30302e','#c4c4bd'),'Amber':('#f8efe0','#8a5300','#3a2c12','#f0bd68'),'Orange':('#fee9e0','#a83a0b','#3f2117','#ff9e75'),'Red':('#fde8e8','#b32424','#402020','#ff9292'),'Pink':('#fce7f2','#a81e67','#3d1f30','#ff93c8'),'Violet':('#efeafd','#5f3dc4','#2b2445','#b8a2ff'),'Blue':('#e6eefd','#1d54c4','#1c2a45','#8db4ff'),'Green':('#e2f5e8','#1a6b3a','#19331f','#7ed69a')}
AC=[('Ink','#232221'),('Violet','#6d43d9'),('Pink','#d02878'),('Orange','#cf4a12'),('Green','#1c7a43'),('Blue','#2459d6')]
def mix(a,b,p):return '#'+''.join(f'{round(int(a[i:i+2],16)*p+int(b[i:i+2],16)*(1-p)):02x}' for i in(1,3,5))
LAB={k:(x[0],x[1],mix(x[3],x[2],.14),x[3]) for k,x in LAB.items()}
def v(d,i):
    two=';'.join(f'--{k}2:{mix(d[k],d["acc" if k=="onacc" else "panel"],.26 if i==0 else .34)}' for k in('icon','glyph','text','mut','faint','star','onacc','acc'))
    two+=';'+';'.join(f'--{k}i:{x[i//2]};--{k}i2:{mix(x[i//2],d["panel"],.32 if i==0 else .4)}' for k,x in VIV.items())
    return two+';'+';'.join(f'--{k.lower()}t2:{mix(x[i+1],x[i],.34)}' for k,x in LAB.items())+';'+';'.join(f'--{k.strip("_")}:{x}' for k,x in d.items())+';'+';'.join(f'--{k.lower()}b:{x[i]};--{k.lower()}t:{x[i+1]}' for k,x in LAB.items())
CSS=''.join(f"@font-face{{font-family:'{k}';src:url({os.path.expanduser("~/.local/share/fonts/matter-sans.ttf") if f=="Matter" else f"../../../assets/fonts/{f}.ttf"});font-weight:100 900}}" for k,f in FN.items())+'''
*{box-sizing:border-box;margin:0}body{font:500 14px/20px 'Matter';background:#fff;-webkit-font-smoothing:antialiased}
.lt{LT}.dk{DK}.lt,.dk{color:var(--text);background:var(--panel)}
svg{display:block;flex:none}.f{display:flex;align-items:center}.g4{gap:4px}.g8{gap:8px}.g12{gap:12px}.g16{gap:16px}.g24{gap:24px}.c{display:flex;flex-direction:column}.wr{flex-wrap:wrap}.sp{flex:1}.mu{color:var(--mut)}.fa{color:var(--faint)}.r{font-weight:400}
.t{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;min-width:0}
.board{padding:56px 64px}.board>h1{font-size:40px;line-height:46px;font-weight:600;letter-spacing:-.025em}.board>p{font-size:17px;line-height:26px;color:var(--mut);max-width:760px;margin:8px 0 36px;font-weight:400}
h3.s{font-size:15px;line-height:22px;font-weight:600;margin:0 0 14px}.grid{display:grid}
.btn{height:36px;padding:0 14px;border-radius:10px;display:inline-flex;align-items:center;gap:7px;white-space:nowrap;font-weight:500}
.b1{background:var(--acc);color:var(--onacc)}.b2{background:var(--sunk)}.b3{border:1px solid var(--line)}.b4{color:var(--mut)}.b5{background:var(--redb);color:var(--redt)}
.ib{width:32px;height:32px;border-radius:9px;display:grid;place-items:center;flex:none}
.in{height:38px;border-radius:10px;background:var(--sunk);display:flex;align-items:center;gap:8px;padding:0 12px;color:var(--faint);font-weight:400}.in.fo{background:var(--panel);box-shadow:0 0 0 2px var(--acc);color:var(--text)}.in.er{box-shadow:0 0 0 1.5px var(--redt);background:var(--panel);color:var(--text)}
.seg{display:inline-flex;background:var(--sunk);border-radius:10px;padding:3px}.seg div{height:28px;line-height:28px;padding:0 13px;border-radius:7px;color:var(--mut)}.seg .o{background:var(--raise);color:var(--text);box-shadow:0 0 0 1px var(--line)}
.nav{height:34px;border-radius:10px;display:flex;align-items:center;gap:10px;padding:0 10px;color:var(--text);min-width:0}.nav.o{background:var(--raise);box-shadow:0 0 0 1px var(--line)}.nav.h{background:var(--hover)}.nav.k{background:var(--sel);box-shadow:inset 0 0 0 1px var(--strong)}.nav .n{margin-left:auto;color:var(--faint);font-weight:400;font-size:13px}
.chip{height:28px;border-radius:14px;padding:0 11px 0 8px;display:inline-flex;align-items:center;gap:6px;font-size:13px;white-space:nowrap}
.tag{height:24px;border-radius:7px;padding:0 8px;display:inline-flex;align-items:center;font-size:13px;white-space:nowrap}
.menu{background:var(--float);border:1px solid var(--strong);--r:14px;border-radius:var(--r);padding:6px;position:relative}.ring{box-shadow:0 0 0 5px var(--frame)}.ring::after{content:'';position:absolute;inset:-7px;border:1px dotted var(--icon);border-radius:calc(var(--r) + 6px);pointer-events:none}.mi{height:34px;border-radius:8px;display:flex;align-items:center;gap:10px;padding:0 9px}.mi.h{background:var(--sel);box-shadow:inset 0 0 0 1px var(--strong)}.sep{height:1px;background:var(--line);margin:6px 0}
.key{min-width:20px;height:20px;border-radius:5px;background:var(--sunk);color:var(--mut);display:inline-grid;place-items:center;padding:0 5px;font-size:12px;box-shadow:0 0 0 1px var(--line)}
.card{border:1px solid var(--line);border-radius:14px;padding:14px;background:var(--panel)}.pp{background:var(--sunk);border-radius:9px;padding:7px 11px;font-size:13px}.pp div{display:flex;align-items:center;height:26px;gap:8px}.pp span:nth-child(2){width:74px;color:var(--mut);font-weight:400}
.sw{width:36px;height:22px;border-radius:11px;background:var(--strong);padding:3px;display:flex;flex:none}.sw i{width:16px;height:16px;border-radius:8px;background:#fff}.sw.o{background:var(--acc);justify-content:flex-end}.sw.o i{background:var(--onacc)}
.cb{width:18px;height:18px;border-radius:6px;box-shadow:inset 0 0 0 1.5px var(--icon);display:grid;place-items:center;flex:none}.cb.o{background:var(--acc);box-shadow:none}
.ticks{display:flex;gap:3px}.ticks i{width:4px;height:14px;border-radius:1px;background:var(--line)}
.note{font-weight:400;font-size:17px;line-height:28px}.note h1{font-size:36px;line-height:42px;font-weight:600;letter-spacing:-.025em}.note h2{font-size:22px;line-height:30px;font-weight:600;letter-spacing:-.012em;margin:26px 0 8px}.note p{margin:0 0 12px}.lk{color:var(--acc);text-decoration:underline;text-decoration-color:var(--icon);text-decoration-thickness:1px;text-underline-offset:3px}.sy{color:var(--faint)}.td{display:flex;align-items:center;gap:11px;height:34px}.dn{color:var(--faint);text-decoration:line-through}
.call{border-radius:12px;padding:13px 16px;display:flex;gap:12px;font-size:16px;line-height:26px}
table{border-collapse:collapse;width:100%}th{text-align:left;font-weight:500;color:var(--mut);font-size:13px}th,td{border-bottom:1px solid var(--line);height:44px;padding:0 12px 0 0;white-space:nowrap}
pre{overflow:hidden;font:400 14px/24px 'Geist Mono';background:var(--sunk);border-radius:12px;padding:14px 16px}
.kb{background:var(--sunk);border-radius:14px;min-width:0}.kb pre{background:none;padding:2px 18px 18px}.kh{display:flex;align-items:center;gap:8px;height:46px;padding:0 8px 0 14px;font-size:13px;color:var(--mut)}.cp{height:30px;border-radius:9px;padding:0 11px 0 8px;display:inline-flex;align-items:center;gap:6px;font-size:13px;color:var(--text);background:var(--raise);box-shadow:inset 0 0 0 1px var(--line)}
.app{height:960px;background:var(--frame);display:flex;padding:8px;overflow:hidden}.side{width:272px;padding:10px 10px 10px 6px;display:flex;flex-direction:column;flex:none}
.pl{height:44px;display:flex;align-items:center;gap:14px;padding:0 12px;font-size:15px;position:relative;min-width:0;border-radius:12px;flex:none}.pl+.pl.ln::before{content:'';position:absolute;left:12px;right:-10px;top:0;height:1px;background:var(--strong);opacity:.45}.pl .n{margin-left:auto;font-size:13px;font-weight:400;color:var(--faint);white-space:nowrap}.pl .n.new{color:var(--oranget);font-weight:500}
.pl.on{background:var(--raise);box-shadow:inset 0 0 0 1px var(--line);margin:3px 0}.rb{width:28px;height:28px;border-radius:14px;background:var(--sunk);box-shadow:inset 0 0 0 1px var(--line);display:grid;place-items:center;margin-left:auto;margin-right:-4px;flex:none}
.ch{height:36px;display:flex;align-items:center;gap:11px;padding:0 12px 0 46px;position:relative;color:var(--mut);font-weight:400;min-width:0;flex:none}.ch.on{color:var(--text);font-weight:600}.ch i{width:10px;height:10px;border-radius:5px;flex:none}.ch.on>svg:first-child{position:absolute;left:13px}.pan{flex:1;background:var(--panel);border-radius:16px;box-shadow:0 0 0 1px var(--line);display:flex;flex-direction:column;min-width:0;overflow:hidden;position:relative}
.bar{height:52px;display:flex;align-items:center;gap:6px;padding:0 14px;flex:none}.lab{font-size:13px;color:var(--faint);padding:0 10px;height:30px;display:flex;align-items:center;margin-top:12px}
'''.replace('{LT}','{'+v(LT,0)+'}').replace('{DK}','{'+v(DK,2)+'}')
def I(n,s=18,c='var(--icon)'):
    if c=='var(--icon)':c=f'var(--{COL[n]}i)' if n in COL else 'var(--glyph)'
    elif n[:2]=='p-' and c[-2:]=='t)':c=c[:-2]+'i)'
    return f'<svg viewBox="0 0 24 24" width="{s}" height="{s}">{art(n,c,c[:-1]+"2)")}</svg>'
R=lambda n,s=18,c='var(--mut)':I(n,s,c)
def nav(i,t,n='',c='',d=0,ic=None):
    col=ic or 'var(--icon)'
    return f'<div class="nav {c}" style="padding-left:{10+d*18}px">{I(i,18,col)}<span class=t>{t}</span>{f"<span class=n>{n}</span>" if n else ""}</div>'
def chip(t,c,i=None):
    c=c.lower();d=I(i,16,f"var(--{c}t)") if i else f'<i style="width:8px;height:8px;border-radius:4px;margin:0 2px;background:var(--{c}t)"></i>'
    return f'<span class=chip style="background:var(--{c}b);color:var(--{c}t)">{d}{t}</span>'
def tag(t,c='grey'):c=c.lower();return f'<span class=tag style="background:var(--{c}b);color:var(--{c}t)">{t}</span>'
def ticks(a,b):return '<div class=ticks>'+''.join(f'<i style="{("background:var(--greent)" if a==b else "background:var(--tick)") if x<a else ""}"></i>' for x in range(b))+'</div>'
def cb(o=0):return f'<span class="cb {"o" if o else ""}">{I("check",14,"var(--onacc)") if o else ""}</span>'
def key(*k):return '<span class="f g4">'+''.join(f'<span class=key>{x}</span>' for x in k)+'</span>'
def mi(i,t,k='',h=0,c='var(--icon)'):return f'<div class="mi {"h" if h else ""}">{I(i,18,c)}<span style="white-space:nowrap">{t}</span><span class=sp></span>{key(*k) if k else ""}</div>'
def seg(o,*x):return '<div class=seg>'+''.join(f'<div class="{"o" if a==o else ""}">{a}</div>' for a in x)+'</div>'
def sw(o=1):return f'<span class="sw {"o" if o else ""}"><i></i></span>'
def td(o,t):return f'<div class=td>{cb(o)}<span class="{"dn" if o else ""}">{t}</span></div>'
def call(c,i,t):c=c.lower();return f'<div class=call style="background:var(--{c}b)"><span style="padding-top:3px">{I(i,20,f"var(--{c}t)")}</span><span>{t}</span></div>'
LOGO=lambda s=30:f'<svg width={s} height={s} viewBox="0 0 30 30"><rect width=30 height=30 rx=9 style="fill:var(--text)"/><path d="M8 21V10l7 7 7-7v11" style="fill:none;stroke:var(--panel);stroke-width:3;stroke-linejoin:round;stroke-linecap:round"/></svg>'
def blue(kind):
    g=''.join(f'<path d="M{x} 4V116M4 {x}H116" style="stroke:var(--line);stroke-dasharray:3 3"/>' for x in (18,102))
    s='style="fill:var(--panel);stroke:var(--mut);stroke-width:1.6;stroke-linejoin:round"'
    n='style="fill:none;stroke:var(--strong);stroke-width:1.4;stroke-linecap:round"'
    P={'notes':f'<path d="M22 44 62 24v56L22 100z" {s}/><path d="M36 48 76 28v56l-40 20z" {s}/><path d="M50 52 90 32v56l-40 20z" {s}/><path d="M59 62 81 51M59 72l22-11M59 82l14-7" {n}/>',
    'folder':f'<path d="M20 46 58 28l8 8 34-16v52L20 100z" {s}/><path d="M20 100 30 60l80-36-10 48z" {s}/><path d="M44 72 90 51" {n}/>',
    'links':f'<path d="M34 78 60 40l28 26M34 78l54-12" {n}/><path d="m34 64 13 7v14l-13 7-13-7V71z" {s}/><path d="m60 24 13 7v14l-13 7-13-7V31z" {s}/><path d="m88 52 13 7v14l-13 7-13-7V59z" {s}/>'}[kind]
    return f'<svg width=112 height=112 viewBox="0 0 120 120"><g style="fill:none">{g}</g>{P}</svg>'
def page(n,b,dk=0,w=1600):open(f'{n}.html','w').write(f'<!doctype html><meta charset=utf-8><title>{n}</title><style>{CSS}</style><body class="{"dk" if dk else "lt"}">{b}')
def lum(h):
    r=[int(h[i:i+2],16)/255 for i in(1,3,5)];r=[x/12.92 if x<=.03928 else((x+.055)/1.055)**2.4 for x in r];return .2126*r[0]+.7152*r[1]+.0722*r[2]
def cr(a,b):x,y=sorted((lum(a),lum(b)),reverse=True);return (x+.05)/(y+.05)
exec(open('boards.py').read())
for nm,d in(('light',LT),('dark',DK)):
    for f in('text','mut','faint','acc'):
        print(nm,f,[f'{b}:{cr(d[f],d[b]):.1f}' for b in('panel','frame','sunk')])
    print(nm,'onacc',round(cr(d['onacc'],d['acc']),1),'icon',round(cr(d['icon'],d['frame']),1))
print({k:(round(cr(x[1],x[0]),1),round(cr(x[3],x[2]),1)) for k,x in LAB.items()},{k:round(cr('#ffffff',x),1) for k,x in AC})
