import subprocess, os, math
def squircle(x=100,y=100,w=824,h=824,r=185.4,seg=10):
    """Continuous corner. Each corner starts 1.5287 r before the edge ends, like Apple's, and follows a
    superellipse through the same 45 degree point, so curvature starts from zero and has no kink."""
    a=1.52866471*r; n=3.276; X,Y=x+w,y+h
    pts=[]
    for i in range(seg+1):
        t=math.pi/2*(1-i/seg)
        c,s=max(math.cos(t),0),max(math.sin(t),0)
        if i==0: c,s=0,1
        if i==seg: c,s=1,0
        p,q=c**(2/n),s**(2/n)           # p towards the side, q towards the top edge
        pts.append((p,q,p**(n-1),q**(n-1)))   # point and normal
    out=[]
    for m in (lambda u,v:(X-u,y+v), lambda u,v:(X-v,Y-u), lambda u,v:(x+u,Y-v), lambda u,v:(x+v,y+u)):
        P=lambda p,q:'%.2f %.2f'%m(a*(1-p),a*(1-q))
        out.append('L'+P(*pts[0][:2]))
        for (p0,q0,a0,b0),(p1,q1,a1,b1) in zip(pts,pts[1:]):
            k0,k1=a0*p0+b0*q0,a1*p1+b1*q1; D=a0*b1-a1*b0   # where the two tangents meet
            out.append('Q'+P((k0*b1-k1*b0)/D,(a0*k1-a1*k0)/D)+' '+P(p1,q1))
    p=''.join(out)
    return 'M'+p[1:]+'Z'
SQ=squircle()
def svg(body,defs='',top='#333',bot='#222',shadow=True,rim=.16,SQ=SQ,rw=5):
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
<defs>
<linearGradient id="ground" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{bot}"/></linearGradient>
<linearGradient id="rim" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity="{rim}"/><stop offset=".25" stop-color="#fff" stop-opacity="{rim/5:.3f}"/><stop offset=".8" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".18"/></linearGradient>
<linearGradient id="brassrim" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#f4e2b0"/><stop offset=".45" stop-color="#b58a40"/><stop offset="1" stop-color="#6b4818"/></linearGradient>
<linearGradient id="brass" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#d9b567"/><stop offset=".45" stop-color="#c79a48"/><stop offset=".8" stop-color="#9b6d2a"/><stop offset="1" stop-color="#8a5f24"/></linearGradient>
<radialGradient id="dome" cx=".5" cy=".42" r=".5"><stop offset="0" stop-color="#ecd08c" stop-opacity=".75"/><stop offset=".62" stop-color="#e2c078" stop-opacity=".6"/><stop offset="1" stop-color="#cfa252" stop-opacity="0"/></radialGradient>
<filter id="b2" x="-1" y="-1" width="3" height="3"><feGaussianBlur stdDeviation="2"/></filter>
<filter id="b3" x="-1" y="-1" width="3" height="3"><feGaussianBlur stdDeviation="3"/></filter>
<filter id="b6" x="-1" y="-1" width="3" height="3"><feGaussianBlur stdDeviation="6"/></filter>
<filter id="b10" x="-.3" y="-.3" width="1.6" height="1.6"><feGaussianBlur stdDeviation="10"/></filter>
<filter id="b26" x="-.3" y="-.3" width="1.6" height="1.6"><feGaussianBlur stdDeviation="26"/></filter>
<clipPath id="body"><path d="{SQ}"/></clipPath>
{defs}</defs>
'''+(f'<path d="{SQ}" transform="translate(0 12)" fill="#000" opacity=".32" filter="url(#b10)"/>\n' if shadow else '')+f'''<path d="{SQ}" fill="url(#ground)"/>
<g clip-path="url(#body)">
{body}
<path d="{SQ}" fill="none" stroke="url(#rim)" stroke-width="{rw}"/>
</g>
</svg>
'''
def brad(x,y,r):
    return f'''<g transform="translate({x} {y}) scale({r/40:.4f})">
<ellipse cx="0" cy="10" rx="39" ry="38" fill="#2a1c08" opacity=".42" filter="url(#b6)"/>
<ellipse cx="0" cy="3.500" rx="40" ry="39.500" fill="#2a1c08" opacity=".55" filter="url(#b2)"/>
<circle r="40" fill="url(#brassrim)"/>
<circle r="37.800" fill="url(#brass)"/>
<circle cy="-3" r="31" fill="url(#dome)"/>
<ellipse cy="-20" rx="14" ry="4" fill="#fff8e2" opacity=".6" filter="url(#b2)"/>
</g>
'''
def hole(x,y,r,fill='#1b1b1b',deep='#000'):
    """A punched hole: what lies under the page, the shade of the upper lip, the lit lower lip."""
    return (f'<circle cx="{x}" cy="{y+r*.09:.1f}" r="{r}" fill="#fff"/><circle cx="{x}" cy="{y}" r="{r}" fill="{deep}"/>'
            f'<path d="M{x-r} {y}A{r} {r} 0 0 0 {x+r} {y}A{r} {r*.72:.1f} 0 0 0 {x-r} {y}Z" fill="{fill}"/>\n')
def bar(x,y,w,h,fill='#26282b',rx=None):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{h*.16 if rx is None else rx:.1f}" fill="{fill}"/>'
# line list in page units (1/100 inch on an 850 x 1100 letter page)
def layout(rows,ink='#26282b',soft='#6d6f73'):
    return '\n'.join(bar(x,y,w,h,ink if k else soft) for x,y,w,h,k in rows)+'\n'
def glyphs(font,size,s):
    b=os.environ['GLYPHS']  # the built glyphs.swift
    return subprocess.run([b,font,str(size),s],capture_output=True,text=True,check=True).stdout.strip()
