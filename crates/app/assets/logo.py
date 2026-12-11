# Draws the Ronin Bar logo (ensō + katana): python3 logo.py <out dir> <preview.png>. Needs Pillow; not used at build time.
# Two cuts of the same mark: the full one for 48 px and up, and a small-size cut for 16-32 px with a
# heavier blade, a simple hilt and a fuller brush tail, so the idea still reads in Explorer and the tray.
from PIL import Image, ImageDraw
import math, sys
S=1024
RED,BLADE,EDGE,INK=(209,38,59,255),(237,232,223,255),(160,155,148,255),(12,11,14,255)
def mark(bg=True, small=False):
    im=Image.new('RGBA',(S,S),(0,0,0,0)); d=ImageDraw.Draw(im)
    if bg: d.rounded_rectangle([24,24,S-24,S-24],radius=220,fill=INK)
    cx,cy=S/2,S/2
    R=345 if small else 330   # fills about two thirds of the tile
    start,end=78,78+318   # counter-clockwise from upper right round to upper right: gap at ~36..78 deg
    n=1200
    for i in range(n+1):
        t=i/n; a=math.radians(start+(end-start)*t)
        lo,hi=(56,64) if small else (26,82)
        w=lo+hi*((1-t)**0.55)*min(1,t*10+0.35)    # loaded brush, thinning to a dry tail
        r=R+(0 if small else 6*math.sin(t*7))
        x,y=cx+r*math.cos(a),cy-r*math.sin(a)
        d.ellipse([x-w/2,y-w/2,x+w/2,y+w/2],fill=RED)
    ang=math.radians(54); ux,uy=math.cos(ang),-math.sin(ang); nx,ny=-uy,ux
    def P(s,o): return (cx+ux*s+nx*o, cy+uy*s+ny*o)
    if small:
        # One solid blade, a square guard and a plain grip in the blade's colour, so the sword
        # stays one clear stroke instead of red-on-red details that vanish.
        W=34
        d.polygon([P(-150,-W),P(330,-W*0.75),P(430,0),P(330,W*0.75),P(-150,W)],fill=BLADE)
        d.polygon([P(-196,-70),P(-150,-70),P(-150,70),P(-196,70)],fill=BLADE)
        d.polygon([P(-420,-30),P(-196,-30),P(-196,30),P(-420,30)],fill=BLADE)
        return im
    W=19
    d.polygon([P(-170,-W),P(350,-W*0.7),P(430,4),P(350,W*0.7),P(-170,W)],fill=BLADE)
    d.polygon([P(-170,W),P(350,W*0.7),P(430,4),P(350,5),P(-170,5)],fill=EDGE)
    d.polygon([P(-186,-50),P(-166,-50),P(-166,50),P(-186,50)],fill=BLADE)
    d.polygon([P(-410,-20),P(-186,-22),P(-186,22),P(-410,20)],fill=RED)
    for k in range(-392,-196,38): d.polygon([P(k,-22),P(k+15,-22),P(k+15,22),P(k,22)],fill=INK)
    return im
out=sys.argv[1]
mark(False).resize((256,256),Image.LANCZOS).save(out+'/ronin-mark.png')
big,small=mark(True),mark(True,small=True)
m=big.resize((256,256),Image.LANCZOS); m.save(out+'/ronin.png')
# Each icon size drawn from the cut made for it.
sizes=[16,24,32,48,64,128,256]
imgs=[(small if s<=32 else big).resize((s,s),Image.LANCZOS) for s in sizes]
imgs[-1].save(out+'/ronin.ico',format='ICO',sizes=[(s,s) for s in sizes],append_images=imgs[:-1])
b=Image.new('RGBA',(600,300),(240,240,240,255)); b.paste(m,(10,22),m)
for i,s in enumerate([16,24,32,48]):
    r=imgs[sizes.index(s)]; b.paste(r,(300+i*70,140),r)
b.save(sys.argv[2])
