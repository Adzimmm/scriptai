# Draws the two finals, their 32 and 16 px versions, the document icon and the one-colour mark.
import sys
from lib import *
out=sys.argv[1]
INK='#25262a'; SOFT='#8c8982'
PAPER='<linearGradient id="paper" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fffefb"/><stop offset="1" stop-color="#f2efe8"/></linearGradient>\n'
BLUE,PINK,GOLD='#a3c4de','#e9a6ad','#d8a842'
OX=('#7b272b','#5a171b')
def w(n,s): open(f'{out}/{n}.svg','w').write(s)
def A():
    x,y=232,238
    b=f'<rect x="{x-14}" y="{y+6}" width="900" height="900" rx="6" fill="#000" opacity=".34" filter="url(#b26)"/>'
    for i,c in ((3,GOLD),(2,PINK),(1,BLUE)):
        d=i*13
        b+=f'<rect x="{x+d*.0}" y="{y-d+2}" width="900" height="900" rx="4" fill="#200608" opacity=".45" filter="url(#b3)"/><rect x="{x}" y="{y-d}" width="900" height="900" rx="4" fill="{c}"/>'
    b+=f'<rect x="{x}" y="{y+1}" width="900" height="900" rx="4" fill="#000" opacity=".35" filter="url(#b3)"/><rect x="{x}" y="{y}" width="900" height="900" rx="4" fill="url(#paper)"/>'
    b+=f'<path d="{glyphs("Courier-Bold",206,"INT.")}" transform="translate(396 442)" fill="{INK}"/>'
    b+=bar(414,532,560,40,SOFT)+bar(414,612,560,40,SOFT)+bar(612,730,196,40,INK)+bar(522,810,560,40,SOFT)
    b+=brad(318,382,50)+hole(318,750,21,'#5d2023','#34090c')
    return svg(b,PAPER,*OX)
def B():
    g=''
    for i,c in enumerate((GOLD,PINK,BLUE)):
        yy=-(i+1)*19
        g+=f'<path d="{SQ}" transform="translate(0 {yy+4})" fill="#2a0d0a" opacity=".32" filter="url(#b3)"/><path d="{SQ}" transform="translate(0 {yy})" fill="{c}"/>'
    g+=f'<path d="{SQ}" transform="translate(0 -71)" fill="#1d2a36" opacity=".34" filter="url(#b3)"/><path d="{SQ}" transform="translate(0 -76)" fill="url(#paper)"/>'
    g+=(bar(330,200,390,52,INK)+bar(330,306,490,32,SOFT)+bar(330,366,400,32,SOFT)
       +bar(510,466,170,32,INK)+bar(420,526,310,32,SOFT)+bar(420,586,250,32,SOFT)+bar(510,686,130,32,INK)+bar(420,746,310,32,SOFT))
    g+=brad(218,284,40)+brad(218,664,40)+hole(218,474,17,'#5d2023','#34090c')
    return svg(g,PAPER,'#9a3a33','#7c2824')

# ---- small sizes, drawn on their own pixel grid (u = one pixel) ----
def grid(n,body): 
    u=1024//n; m,k=body; return u,squircle(m*u,m*u,k*u,k*u,185.4*k*u/824)
def px(u,rows): return ''.join(f'<rect x="{x*u}" y="{y*u}" width="{a*u}" height="{b*u}" fill="{c}"/>' for x,y,a,b,c in rows)+'\n'
def dot(u,x,y,d):
    r=d*u/2
    return f'<circle cx="{x*u+r}" cy="{y*u+r+u*.45}" r="{r}" fill="#3a2408" opacity=".4"/><circle cx="{x*u+r}" cy="{y*u+r}" r="{r}" fill="url(#brass)"/><ellipse cx="{x*u+r}" cy="{y*u+r*.72}" rx="{r*.62}" ry="{r*.5}" fill="#f6dc9c" opacity=".8"/>\n'
S2='#96928a'
INTPX=['###.#..#.###..','.#..##.#..#...','.#..#.##..#...','.#..#..#..#...','###.#..#..#..#']
def A32():
    u,q=grid(32,(3,26))
    r=[(7,6,24,1,GOLD),(7,7,24,26,'#fdfcf8')]
    r+=[(14+i,10+j,1,1,INK) for j,l in enumerate(INTPX) for i,ch in enumerate(l) if ch=='#']
    r+=[(14,17,20,2,S2),(20,21,5,2,INK),(17,25,20,2,S2)]
    return svg(px(u,r)+dot(u,8,10.4,4),PAPER,*OX,SQ=q,rw=16)
def A16():
    u,q=grid(16,(1,14))
    r=[(4,3,12,1,GOLD),(4,4,12,12,'#fdfcf8'),(8,5,5,2,INK),(8,8,9,1,S2),(10,10,3,1,INK),(9,12,9,1,S2)]
    return svg(px(u,r)+dot(u,5,5,2),PAPER,*OX,SQ=q,rw=16)
def Bsmall(n):
    big=n==32; u,q=grid(n,(3,26) if big else (1,14))
    g=''
    cols=(GOLD,PINK,BLUE) if big else (BLUE,)
    for i,c in enumerate(cols+('#fdfcf8',)): g+=f'<path d="{q}" transform="translate(0 {-(i+1)*u})" fill="{c}"/>'
    if big: r=[(12,7,11,3,INK),(12,12,14,2,S2),(17,16,5,2,INK),(14,20,10,2,S2)]
    else: r=[(6,4,6,2,INK),(6,7,7,1,S2),(8,9,3,1,INK),(7,11,5,1,S2)]
    g+=px(u,r)+(dot(u,5.5,6.5,4)+dot(u,5.5,17.5,4) if big else dot(u,3,4,2)+dot(u,3,9,2))
    return svg(g,PAPER,'#9a3a33','#7c2824',SQ=q,rw=16)

# ---- the .scriptai document ----
def doc():
    x,y,W,H,F=187,82,650,841,150
    page=f'M{x+8} {y}H{x+W-F}L{x+W} {y+F}V{y+H-8}Q{x+W} {y+H} {x+W-8} {y+H}H{x+8}Q{x} {y+H} {x} {y+H-8}V{y+8}Q{x} {y} {x+8} {y}Z'
    fold=f'M{x+W-F} {y}V{y+F-14}Q{x+W-F} {y+F} {x+W-F+14} {y+F}H{x+W}Z'
    k=W/850
    rows=[(150,190,430,44,1),(150,300,590,28,0),(150,356,500,28,0),(365,460,180,28,1),(255,516,345,28,0),(255,572,280,28,0),(365,676,140,28,1),(255,732,330,28,0),(255,788,350,28,0),(255,844,180,28,0),(150,948,560,28,0)]
    t=''.join(bar(round(x+a*k,1),round(y+b*k,1),round(c*k,1),round(d*k,1),INK if e else SOFT) for a,b,c,d,e in rows)
    s=svg('','',shadow=False); defs=s[s.index('<defs>'):s.index('</defs>')]
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">\n'+defs+PAPER
     +f'<linearGradient id="fold" x1="0" y1="1" x2=".5" y2=".5"><stop offset="0" stop-color="#fffdf8"/><stop offset="1" stop-color="#d9d4c8"/></linearGradient><clipPath id="pg"><path d="{page}"/></clipPath></defs>\n'
     +f'<path d="{page}" transform="translate(0 12)" fill="#000" opacity=".34" filter="url(#b10)"/><path d="{page}" transform="translate(0 2)" fill="#000" opacity=".3" filter="url(#b3)"/>\n'
     +f'<path d="{page}" fill="url(#paper)"/>\n<g clip-path="url(#pg)"><path d="{fold}" transform="translate(-4 12)" fill="#000" opacity=".3" filter="url(#b10)"/></g>\n<path d="{fold}" fill="url(#fold)"/>\n'
     +t+brad(x+58,y+190,31)+brad(x+58,y+H-190,31)+hole(x+58,y+H/2,13,'#8b8780','#5b5751')+'\n</svg>\n')
def docsmall(n):
    u=1024//n; big=n==32
    x,y,W,H,F=(6,3,20,26,5) if big else (3,1,10,14,3)
    p=lambda *q:' '.join(str(v*u) for v in q)
    page=f'M{p(x,y)}L{p(x+W-F,y)}L{p(x+W,y+F)}L{p(x+W,y+H)}L{p(x,y+H)}Z'
    r=[(12,8,7,3,INK),(12,13,11,2,S2),(16,17,5,2,INK),(14,21,8,2,S2)] if big else [(7,5,4,2,INK),(7,8,5,1,S2),(9,10,2,1,INK),(8,12,3,1,S2)]
    d=dot(u,7.5,7.5,3)+dot(u,7.5,21.5,3) if big else dot(u,4,5,2)+dot(u,4,11,2)
    s=svg('','',shadow=False); defs=s[s.index('<defs>'):s.index('</defs>')]
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">\n'+defs+'</defs>'
     +f'<path d="{page}" transform="translate(0 {u*.4})" fill="#000" stroke="#000" stroke-width="{u*.7}" opacity=".3" filter="url(#b10)"/><path d="{page}" fill="#fdfcf8" stroke="#000" stroke-opacity=".22" stroke-width="{u*.5}"/><path d="M{p(x+W-F,y)}L{p(x+W-F,y+F)}L{p(x+W,y+F)}Z" fill="#cbc6ba"/>'
     +px(u,r)+d+'</svg>\n')

# ---- one colour, for use inside the app: 20 x 20, every edge on a whole pixel ----
def mark():
    R=lambda x,y,a,b:f'M{x} {y}v{b}h{a}v-{b}z'
    C=lambda x,y,r:f'M{x-r} {y}a{r} {r} 0 1 0 {2*r} 0a{r} {r} 0 1 0 {-2*r} 0z'
    d='M4 1H16A1 1 0 0 1 17 2V18A1 1 0 0 1 16 19H4A1 1 0 0 1 3 18V2A1 1 0 0 1 4 1Z'+C(5.5,5,1)+C(5.5,15,1)+R(8,4,6,2)+R(8,8,7,1)+R(10,11,3,1)+R(9,13,5,1)+R(9,15,4,1)
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="currentColor"><path fill-rule="evenodd" d="{d}"/></svg>\n'
os.makedirs(out+'/small',exist_ok=True)
w('final-A',A()); w('final-B',B()); w('document',doc()); w('mark',mark())
w('small/final-A-32',A32()); w('small/final-A-16',A16())
for n in (32,16): w(f'small/final-B-{n}',Bsmall(n)); w(f'small/document-{n}',docsmall(n))
