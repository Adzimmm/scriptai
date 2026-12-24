import sys
from lib import *
out=sys.argv[1]
INK='#24262a'; SOFT='#73767b'
ROWS=[(150,128,470,38,1),
 (150,222,590,24,0),(150,274,520,24,0),
 (365,372,190,24,1),(255,424,345,24,0),(255,476,290,24,0),
 (365,574,140,24,1),(255,626,330,24,0),(255,678,350,24,0),(255,730,180,24,0),
 (150,828,560,24,0),(150,880,400,24,0)]
def sheet(w=850,h=1100,fill='url(#paper)',r=5):
    return f'<rect width="{w}" height="{h}" rx="{r}" fill="{fill}"/>'
PAPER='<linearGradient id="paper" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fffefb"/><stop offset="1" stop-color="#f1eee7"/></linearGradient>\n'
def shadow(x,y,s,rot=0,w=850,h=1100,op=.45):
    return (f'<g transform="translate({x} {y}) rotate({rot}) scale({s})"><rect y="34" x="6" width="{w-12}" height="{h-20}" fill="#000" opacity="{op}" filter="url(#b26)"/>'
            f'<rect y="7" width="{w}" height="{h}" rx="5" fill="#000" opacity="{op*.8:.2f}" filter="url(#b6)"/></g>\n')
def c1():
    s=.60; x=512-425*s; y=512-550*s
    b=shadow(x,y,s)+f'<g transform="translate({x} {y}) scale({s})">{sheet()}{layout(ROWS)}{hole(66,550,17,"#17352a","#0d211a")}{brad(66,150,38)}{brad(66,950,38)}</g>'
    return svg(b,PAPER,'#23493b','#17352a')
def c2():
    t=glyphs('Courier-Bold',250,'INT.')
    rows=[(0,0,0,0,1)]
    b=(f'<rect x="232" y="246" width="900" height="900" rx="5" fill="#000" opacity=".5" filter="url(#b26)"/><rect x="236" y="232" width="900" height="900" rx="5" fill="#000" opacity=".35" filter="url(#b6)"/>'
      f'<rect x="236" y="226" width="900" height="900" rx="4" fill="url(#paper)"/>'
      f'<path d="{t}" transform="translate(408 478)" fill="{INK}"/>'
      +bar(420,580,560,44,SOFT)+bar(420,676,560,44,SOFT)+bar(640,812,560,44,INK)+brad(322,402,54)+hole(322,800,24,'#6a2024','#3a0f12'))
    return svg(b,PAPER,'#7a262a','#5b181c')
def c3():
    s=.565; g=''
    for col,rot,dx,dy in [('#d9a63a',9,40,14),('#a9c79a',5.5,27,9),('#eda9b0',2,14,5),('#a9c6de',-1.5,4,0)]:
        x=290+dx;y=196+dy
        g+=shadow(x,y,s,rot,op=.22)+f'<g transform="translate({x} {y}) rotate({rot} 0 0) scale({s})">{sheet(fill=col)}</g>'
    x,y,rot=262,232,-5
    g+=shadow(x,y,s,rot,op=.3)+f'<g transform="translate({x} {y}) rotate({rot}) scale({s})">{sheet()}{layout(ROWS)}{hole(66,550,17,"#a9c6de","#6f8ea8")}{brad(66,150,38)}{brad(66,950,38)}</g>'
    return svg(g,PAPER,'#28323f','#1a212b')
def c4():
    s=.60; x=512-425*s; y=512-550*s
    front='M0 0H850V800C800 905 700 1010 560 1100H0Z'
    curl='M850 800C760 790 680 800 640 830C640 930 610 1030 560 1100C700 1010 800 905 850 800Z'
    d=PAPER+'<linearGradient id="curl" x1=".85" y1=".85" x2=".2" y2=".1"><stop offset="0" stop-color="#fff"/><stop offset=".45" stop-color="#e6e2d8"/><stop offset="1" stop-color="#bdb7a9"/></linearGradient>\n'
    rows=[q for q in ROWS if q[1]<800]
    b=shadow(x,y,s,op=.4)+f'<g transform="translate({x} {y}) scale({s})">{sheet(fill="#e79aa3")}<path d="M0 0H850V1086H0Z" fill="#a9c9e4"/><path d="M850 800C790 900 700 1010 560 1100L600 1100C740 1040 830 940 850 860Z" fill="#000" opacity=".3" filter="url(#b10)"/><path d="{front}" fill="url(#paper)"/>{layout(rows)}<path d="{curl}" fill="#000" opacity=".25" filter="url(#b6)" transform="translate(-6 -4)"/><path d="{curl}" fill="url(#curl)"/>{hole(66,550,17,"#a9c9e4","#6b8ba6")}{brad(66,150,38)}{brad(66,950,38)}</g>'
    return svg(b,d,'#dfa93a','#c98f22',rim=.4)
def c5():
    # the icon body is the script itself: card cover, revision colours at the foot, white page filling the square
    g=''
    for i,col in enumerate(['#d9a63a','#eda3ac','#9fc3e2']):
        yy=-(i+1)*17
        g+=f'<path d="{SQ}" transform="translate(0 {yy+3})" fill="#000" opacity=".28" filter="url(#b3)"/><path d="{SQ}" transform="translate(0 {yy})" fill="{col}"/>'
    g+=f'<path d="{SQ}" transform="translate(0 -65)" fill="#000" opacity=".3" filter="url(#b3)"/><path d="{SQ}" transform="translate(0 -68)" fill="url(#paper)"/>'
    g+=(bar(330,232,420,54,INK)+bar(330,342,500,30,SOFT)+bar(330,404,430,30,SOFT)+bar(520,506,180,30,INK)+bar(424,568,320,30,SOFT)+bar(424,630,270,30,SOFT)+bar(520,732,130,30,INK)
       +brad(216,300,42)+brad(216,690,42)+hole(216,495,19,'#9fc3e2','#6886a0'))
    return svg(g,PAPER,'#a83e35','#8e2f28')
for i,f in enumerate([c1,c2,c3,c4,c5],1): open(f'{out}/candidate-{i}.svg','w').write(f())
