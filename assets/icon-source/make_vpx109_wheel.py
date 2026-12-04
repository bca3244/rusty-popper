import math, sys
from PIL import Image, ImageDraw, ImageFilter, ImageFont
S=1000
SRC=sys.argv[1]; OUT=sys.argv[2]
BLACK='/usr/share/fonts/opentype/inter/InterDisplay-Black.otf'
base=Image.open(SRC).convert('RGBA')
cx,cy=500,515
disc=Image.new('RGBA',(S,S)); px=disc.load()
for y in range(S):
    for x in range(S):
        r=math.hypot(x-cx,(y-cy)*1.05)/390
        g=math.exp(-(r*1.6)**2)
        px[x,y]=(int(20+150*g),int(8+50*g),int(10+12*g),255)
from PIL import ImageChops
m=Image.new('L',(S,S),0)
ImageDraw.Draw(m).rounded_rectangle((235,245,765,800),radius=60,fill=255)
m=m.filter(ImageFilter.GaussianBlur(10))
e=Image.new('L',(S,S),0)
ImageDraw.Draw(e).ellipse((cx-352,cy-352,cx+352,cy+352),fill=255)
m=ImageChops.multiply(m,e.filter(ImageFilter.GaussianBlur(4)))
base.paste(disc,(0,0),m)

def chrome_text(text,size,center,top_col,bot_col,stroke,stroke_col,glow=None,glow_blur=24,track=0):
    font=ImageFont.truetype(BLACK,size)
    layer=Image.new('RGBA',(S,S),(0,0,0,0)); d=ImageDraw.Draw(layer)
    bbox=d.textbbox((0,0),text,font=font,stroke_width=stroke)
    w,h=bbox[2]-bbox[0],bbox[3]-bbox[1]
    x,y=center[0]-w/2-bbox[0],center[1]-h/2-bbox[1]
    if glow:
        g=Image.new('L',(S,S),0)
        ImageDraw.Draw(g).text((x,y),text,font=font,fill=255,stroke_width=stroke+10,stroke_fill=255)
        g=g.filter(ImageFilter.GaussianBlur(glow_blur))
        gl=Image.new('RGBA',(S,S),glow); gl.putalpha(g.point(lambda v:v*glow[3]//255))
        layer=Image.alpha_composite(layer,gl); d=ImageDraw.Draw(layer)
    d.text((x,y),text,font=font,fill=stroke_col+(255,),stroke_width=stroke,stroke_fill=stroke_col+(255,))
    mask=Image.new('L',(S,S),0); ImageDraw.Draw(mask).text((x,y),text,font=font,fill=255)
    top,bot=y+bbox[1]+stroke,y+bbox[3]-stroke
    grad=Image.new('RGBA',(S,S)); gp=grad.load()
    for yy in range(S):
        t=max(0.0,min(1.0,(yy-top)/max(1,bot-top)))
        k=1.0+0.45*math.exp(-((t-0.22)**2)/0.004)-0.25*math.exp(-((t-0.55)**2)/0.01)
        col=tuple(max(0,min(255,int((top_col[i]*(1-t)+bot_col[i]*t)*k))) for i in range(3))
        for xx in range(S): gp[xx,yy]=col+(255,)
    layer.paste(grad,(0,0),mask)
    return layer

def shadow(img,off=10,blur=12,alpha=170):
    a=img.split()[3].filter(ImageFilter.GaussianBlur(blur)).point(lambda v:v*alpha//255)
    sh=Image.new('RGBA',(S,S),(0,0,0,0)); sh.paste(Image.new('RGBA',(S,S),(0,0,0,255)),(off,off),a); return sh

vpx=chrome_text('VPX',270,(500,445),(235,238,245),(150,155,168),16,(20,10,6),glow=(255,120,40,200),glow_blur=30)
ver=chrome_text('10.9',190,(500,665),(250,200,140),(160,95,45),12,(20,10,6),glow=(255,110,30,140),glow_blur=22)
for l in (vpx,ver):
    base=Image.alpha_composite(base,shadow(l)); base=Image.alpha_composite(base,l)
base.save(OUT)
base.resize((256,256),Image.LANCZOS).save(OUT.replace('.png','-256.png'))
