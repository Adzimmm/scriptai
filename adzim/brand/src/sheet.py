# sheet.py <png dir> <out.html> <title:name ...> : contact sheet, each icon on light and on dark; prints the page size
import sys,os
d,o=sys.argv[1:3]; rows=''; Z=(1024,256,128,64,32,16)
for it in sys.argv[3:]:
    t,n=it.split(':')
    for bg,fg in (('#f2f1ef','#444'),('#1f2023','#bbb')):
        rows+=f'<div class="h" style="background:{bg};color:{fg}">'+''.join(f'<figure><img src="file://{os.path.abspath(d)}/{n}-{z}.png" width="{z}" height="{z}"><figcaption>{z}</figcaption></figure>' for z in Z)+f'<b>{t}</b></div>'
n=len(sys.argv)-3
open(o,'w').write('<!doctype html><meta charset="utf-8"><style>body{margin:0;font:18px Helvetica;width:%dpx;display:flex;flex-wrap:wrap}.h{position:relative;width:1800px;height:1080px;display:flex;align-items:center;gap:36px;padding-left:20px;box-sizing:border-box}figure{margin:0;text-align:center}figcaption{margin-top:6px;opacity:.6}b{position:absolute;left:28px;top:20px;font-weight:500;font-size:26px}</style>'%3600+rows)
print(3600,1080*n)
