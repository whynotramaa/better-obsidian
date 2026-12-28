CSS='''
:root{--bg:#fff;--side:#f7f7f5;--line:#e6e6e2;--text:#23241f;--mut:#6b6d65;--faint:#6f7169;--sel:#eaeae5;--acc:#2f6f4f;--accbg:#e7f0ea;--code:#f3f3f0;--pop:#fff;--scrim:rgba(30,32,28,.18);--mark:#f6ecc0}
@media(prefers-color-scheme:dark){:root{--bg:#1a1b19;--side:#151614;--line:#2b2d29;--text:#e4e5df;--mut:#a0a299;--faint:#8b8d85;--sel:#272925;--acc:#86c5a1;--accbg:#22302a;--code:#232521;--pop:#20221f;--scrim:rgba(0,0,0,.28);--mark:#4b4421}}
*{box-sizing:border-box;margin:0}
html,body{height:100%}
body,div,span,p,h1,h2,b,i,td,th,li{color:var(--text)}
body{background:var(--bg);font:13px/20px "Adwaita Sans",sans-serif;overflow:hidden}
svg{width:16px;height:16px;fill:none;stroke:var(--mut);stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round;flex:none;display:block}
.app{display:flex;height:100vh}
.side{width:240px;background:var(--side);border-right:1px solid var(--line);display:flex;flex-direction:column;padding:8px;flex:none}
.right{width:248px;border-left:1px solid var(--line);padding:16px;flex:none;overflow:hidden}
.main{flex:1;min-width:0;display:flex;flex-direction:column}
.row{display:flex;align-items:center;gap:8px;height:28px;padding:0 8px;border-radius:6px;min-width:0}
.row span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.row.on{background:var(--sel)} .row.on span{font-weight:500}
.in1{padding-left:32px}.in2{padding-left:56px}
.m,.m span{color:var(--mut)} .k{margin-left:auto;color:var(--faint);font-size:12px}
.tabs{height:44px;display:flex;align-items:center;gap:4px;padding:0 12px;border-bottom:1px solid var(--line);flex:none}
.tab{height:28px;padding:0 10px;border-radius:6px;display:flex;align-items:center;max-width:180px;color:var(--mut);white-space:nowrap}
.tab.on{background:var(--sel);color:var(--text)}
.sp{flex:1}.ib{width:28px;height:28px;display:grid;place-items:center;border-radius:6px;flex:none}
.page{flex:1;overflow:hidden;padding:48px 32px 0}
.doc{max-width:660px;margin:0 auto;font-size:16px;line-height:26px}
.doc h1{font-size:28px;line-height:36px;font-weight:650;letter-spacing:-.4px;margin-bottom:16px}
.doc h2{font-size:20px;line-height:28px;font-weight:600;margin:26px 0 8px}
.doc p{margin-bottom:14px}.l{color:var(--acc)}.tag{color:var(--acc)}.s{color:var(--faint)}
.cur{display:inline-block;width:2px;height:20px;background:var(--acc);vertical-align:-4px}
.task{display:flex;gap:10px;align-items:center;height:30px}
.cb{width:16px;height:16px;border:1.5px solid var(--mut);border-radius:4px;flex:none;display:grid;place-items:center}
.cb.x{background:var(--acc);border-color:var(--acc)} .cb.x svg{width:12px;height:12px;stroke:var(--bg);stroke-width:2.5}
.done{color:var(--faint);text-decoration:line-through}
.foot{height:32px;display:flex;align-items:center;justify-content:flex-end;gap:16px;padding:0 16px;font-size:12px;color:var(--mut)}
.lab{font-size:12px;font-weight:600;color:var(--mut);margin:0 0 6px}
.right .row{padding:0;height:26px}
.bl{margin-bottom:14px}.bl b{font-weight:500;display:block}.bl p{color:var(--mut);display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
.pop{background:var(--pop);border:1px solid var(--line);border-radius:10px;padding:4px;font-size:13px;line-height:20px;box-shadow:0 8px 24px rgba(0,0,0,.10)}
.pop .row{height:32px}
.scrim{position:fixed;inset:0;background:var(--scrim);display:flex;justify-content:center;align-items:flex-start;padding:112px 20px}
.field{display:flex;align-items:center;gap:8px;height:32px;border:1px solid var(--line);border-radius:6px;padding:0 8px;background:var(--bg);margin-bottom:8px}
.hit{padding:8px;border-radius:6px}.hit b{font-weight:500;display:block}.hit p{color:var(--mut)} .hit.on{background:var(--sel)}
.hl{background:var(--mark);border-radius:2px}
.props{display:grid;grid-template-columns:110px 1fr;row-gap:4px;font-size:14px;line-height:24px;border-bottom:1px solid var(--line);padding-bottom:16px;margin-bottom:20px}
table{border-collapse:collapse;width:100%;font-size:14px;line-height:22px;margin:4px 0 20px}th{text-align:left;font-weight:600}th,td{border-bottom:1px solid var(--line);padding:7px 12px 7px 0}
.call{background:var(--accbg);border-radius:8px;padding:12px 16px;margin-bottom:18px}.call b{font-weight:600;color:var(--acc)}.call p{margin:2px 0 0}
.btn{height:36px;padding:0 16px;border-radius:8px;display:inline-flex;align-items:center;background:var(--acc);color:var(--bg);font-weight:500}

:root{--act:#d3e6da}
.top{height:44px;display:flex;align-items:center;gap:8px;padding:0 12px;flex:none}
.tab span,.crumb span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.tab{min-width:0;max-width:220px}.tab span{color:var(--mut)}.tab.on span{color:var(--text)}.crumb{display:flex;gap:6px;min-width:0}
.seg{display:flex;background:var(--sel);border-radius:8px;padding:2px;flex:none}.seg div{padding:0 10px;height:24px;line-height:24px;border-radius:6px;font-size:12px;color:var(--mut)}.seg .o{background:var(--bg);color:var(--text)}
.slot{width:16px;flex:none}.fold span{color:var(--mut)}
.row.act,.hit.act{background:var(--act)}.row.act span{font-weight:500}
.page{position:relative;padding-top:28px}.mono{font:13px/24px "Geist Mono",monospace;white-space:pre;overflow:hidden;margin-bottom:18px}
.from{border-top:1px solid var(--line);margin-top:28px;padding-top:14px;font-size:14px;line-height:22px}.from p{margin:0 0 8px}.from .n{color:var(--acc);font-weight:500;margin-right:8px}
.ticks{position:absolute;right:20px;top:36px;display:grid;gap:8px;justify-items:end}.ticks div{height:2px;border-radius:1px;background:var(--faint);opacity:.55}.ticks .o{background:var(--acc);opacity:1}
.outl{position:absolute;right:16px;top:28px;width:200px}
.find{width:820px;max-width:100%}.two{display:flex;border-top:1px solid var(--line);margin:0 -4px -4px}.res{width:400px;padding:8px 4px;min-width:0}.pre{flex:1;border-left:1px solid var(--line);padding:16px 20px;min-width:0}
.res .lab{padding:0 8px;margin-top:10px}.res .lab:first-child{margin-top:0}.cnt{display:none}
@media(prefers-color-scheme:dark){:root{--act:#2c4a3a;--pop:#242622}.pop{border-color:#3b3e38}}
@media(max-width:640px){.pre,.ticks,.outl,.tab:not(.on),.wc{display:none}.res{width:100%}.cnt{display:block;white-space:nowrap}.scrim{padding:64px 12px}}
@media(max-width:1000px){.right{display:none}}@media(max-width:640px){.side,.hide{display:none}.page{padding:28px 20px 0}}
'''
P={'side':'<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M6 3v10"/>','rside':'<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M10 3v10"/>','search':'<circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5 14 14"/>','plus':'<path d="M8 3v10M3 8h10"/>','down':'<path d="m4 6 4 4 4-4"/>','fwd':'<path d="m6 4 4 4-4 4"/>','day':'<rect x="2.5" y="3.5" width="11" height="10" rx="2"/><path d="M2.5 7h11M5.5 2v2.5M10.5 2v2.5"/>','task':'<rect x="2.5" y="2.5" width="11" height="11" rx="2.5"/><path d="m5.5 8 2 2 3.5-4"/>','graph':'<circle cx="4" cy="11.5" r="1.8"/><circle cx="8" cy="4" r="1.8"/><circle cx="12.5" cy="10" r="1.8"/><path d="m5 10 2.2-4.3M9 5.6l2.6 3M5.8 11.2l4.9-.8"/>','check':'<path d="m3 8 3.5 3.5L13 5"/>','x':'<path d="m5 5 6 6M11 5l-6 6"/>'}
I=lambda n:f'<svg viewBox="0 0 16 16">{P[n]}</svg>'
def row(t,c='',i='',k=''):return f'<div class="row {c}">{I(i) if i else ""}<span>{t}</span>{f"<i class=k style=font-style:normal>{k}</i>" if k else ""}</div>'

def t(x,s):return f'<div class=task><div class="cb {"x" if x else ""}">{I("check") if x else ""}</div><span class="{"done" if x else ""}">{s}</span></div>'
S16='<div class=slot></div>'
def fo(t,d,o):return f'<div class="row fold" style="padding-left:{8+d*16}px">{I("down" if o else "fwd")}<span>{t}</span></div>'
def no(t,d=0,c=''):return f'<div class="row {c}" style="padding-left:{8+d*16}px">{S16}<span>{t}</span></div>'
LONG='Moving companies, quotes and questions to ask'
def side(on):
  n=lambda t,d=0:no(t,d,'on' if t==on else '')
  return '<div class=side><div class=row style="margin-bottom:4px"><span style="font-weight:600">Notes</span></div>'+row('Find or create','m','search','Ctrl O')+row('Today','m','day','Ctrl D')+'<div style="height:12px"></div>'+fo('Daily',0,0)+fo('Projects',0,1)+n('Budget',1)+n('House move',1)+n(LONG,1)+fo('Reading',0,0)+fo('Recipes',0,1)+n('Dal for four',1)+n('Sourdough',1)+n('Inbox')+n('People to call')+'</div>'
def seg(r):return f'<div class=seg><div class="{"" if r else "o"}">Write</div><div class="{"o" if r else ""}">Read</div></div>'
crumb='<div class=crumb><span class=m>Projects</span><span class=s>/</span><span>House move</span></div>'
tabs2=f'<div class="tab on"><span>{LONG}</span></div><div class=tab><span>House move</span></div><div class="ib hide">{I("plus")}</div><div class="cnt m">1 more open</div>'
def app(doc,r=0,top=crumb,on='House move',extra='',over='',w='96 words'):
  return f'<div class=app>{side(on)}<div class=main><div class=top><div class=ib>{I("side")}</div>{top}<span class=sp></span><span class="m wc" style="font-size:12px;margin-right:8px">{w}</span>{seg(r)}</div><div class=page><div class=doc>{doc}</div>{extra}</div></div></div>{over}'
ticks='<div class=ticks><div style="width:18px"></div><div class=o style="width:18px"></div></div>'
outl='<div class="pop outl">'+row('Before the van comes','on')+row('Rooms')+'</div>'
frm='<div class=from><div class=lab>Linked from</div><p><span class=n>Budget</span><span class=m>Deposit and van hire are both under House move until March.</span></p><p><span class=n>People to call</span><span class=m>Ask Dev about the lift, see House move.</span></p></div>'
intro='<p>Everything that costs money goes in <span class=l>Budget</span>, everyone we need goes in <span class=l>People to call</span>.</p>'
call='<div class=call><b>Remember</b><p>The lift is only booked until noon.</p></div>'
tasks='<h2>Before the van comes</h2>'+t(1,'Book the lift for Saturday morning')+t(0,'Return the library books')+t(0,'Read the meter and take a photo')
H='<h1 style="margin-bottom:10px">House move</h1>'
last=lambda c:'<p><span class=s>**</span><b style="font-weight:600">Kitchen last.</b><span class=s>**</span> Pack it the night before, and keep the <span class=s>[[</span><span class=l>Dal for four</span><span class=s>]]</span> pot out.'+(' <span class=cur style="margin-left:-4px"></span>' if c else '')+'</p>'
raw='<div class=mono><span class=s>|</span> Room    <span class=s>|</span> Boxes <span class=s>|</span> Packed       <span class=s>|</span>\n<span class=s>|---------|-------|--------------|</span>\n<span class=s>|</span> Kitchen <span class=s>|</span> 9     <span class=s>|</span> Friday night <span class=s>|</span>\n<span class=s>|</span> Bedroom <span class=s>|</span> 6     <span class=s>|</span> Thursday     <span class=s>|</span></div>'
def write(c=1):return H+'<p class=m style="font-size:14px">14 March 2027 &nbsp; <span class=tag>#home</span> &nbsp; In progress</p>'+intro+call+tasks+'<h2>Rooms</h2>'+last(c)+raw+frm
read=H+'<div class=props style="padding-bottom:12px;margin-bottom:16px"><span class=m>Date</span><span>14 March 2027</span><span class=m>Tags</span><span class=tag>#home</span><span class=m>Status</span><span>In progress</span></div>'+intro+call+tasks+'<h2>Rooms</h2><p><b style="font-weight:600">Kitchen last.</b> Pack it the night before, and keep the <span class=l>Dal for four</span> pot out.</p><table><tr><th>Room<th>Boxes<th>Packed</tr><tr><td>Kitchen<td>9<td>Friday night</tr><tr><td>Bedroom<td>6<td>Thursday</tr></table>'+frm
ld=f'<h1>{LONG}</h1><p>Three quotes by Friday. Ask each one about stairs, parking and what happens if we run late.</p><h2>Questions</h2><p>Is packing tape included, or do we bring our own?</p><p>Send every company the numbers in <span class=s>[[</span>me<span class=cur></span></p><div class=pop style="width:320px;margin-top:-6px">'+row('Meter readings','act','','Projects')+row('Moving day meals','','','Recipes')+row('Create “me”','m','plus')+'</div>'
hv='<span class=hl>van</span>'
def hit(n,p,a=''):return f'<div class="hit {a}"><b>{n}</b><p>{p}</p></div>'
find='<div class=scrim style="padding-top:88px"><div class="pop find"><div class=row style="height:44px;font-size:15px">'+I('search')+'<span>van</span><div class=cur style="margin-left:-6px"></div></div><div class=two><div class=res><div class=lab>Notes</div>'+row('<span class=hl>Van</span> hire quotes','','','Projects')+'<div class=lab>In your notes</div>'+hit('People to call',f'Priya has a {hv} on weekends','act')+hit('Budget',f'Deposit and {hv} hire are both under House move')+hit('House move',f'Before the {hv} comes')+'<div class=lab>Actions</div>'+row('Create “van”','m','plus','Shift Enter')+f'</div><div class=pre><b style="font-size:15px;font-weight:600">People to call</b><div class=m style="margin:2px 0 14px;font-size:12px">2 other notes link here</div><p>Ask Dev about the lift, see <span class=l>House move</span>.</p><p style="margin-top:10px">Priya has a {hv} on weekends, and can take the plants if we ask by Thursday.</p><p style="margin-top:10px">Council, for the parking permit.</p></div></div></div></div>'
start='<div style="height:100vh;display:grid;place-items:center"><div style="width:400px;max-width:88vw"><h1 style="font-size:24px;line-height:32px;font-weight:650">Open your notes</h1><p class=m style="margin:4px 0 20px;font-size:14px">Any folder of Markdown files works, including an Obsidian vault.</p><div style="margin:0 -8px 20px">'+row('Notes','act','','~/Documents/Notes')+row('Work','','','~/Work/vault')+'</div><div class=btn style="background:var(--bg);border:1px solid var(--line);color:var(--text)">Open another folder</div></div></div>'
S={'1-write':app(write(),extra=ticks),'2-link':app(ld,top=tabs2,on=LONG,w='38 words'),'3-find':app(write(0),over=find),'4-read':app(read,1,extra=outl),'5-start':start}
for n,b in S.items():open('v2-'+n+'.html','w').write(f'<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width"><meta name=color-scheme content="light dark"><title>{n}</title><style>{CSS}</style>{b}')
