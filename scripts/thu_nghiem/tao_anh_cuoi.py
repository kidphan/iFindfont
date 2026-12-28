"""Tao anh chu trang tri dam cuoi co dap an, font lay tu bo google_fonts (tao bang scripts/tai_google_fonts.py).
Chay: python scripts/thu_nghiem/tao_anh_cuoi.py <thu_muc_ra> <duong dan day du toi google_fonts> [nghieng]
Ra cuoi_ds.tsv de do bang test `ca_duong_di` trong app/src/work.rs. Them "nghieng" thi moi anh bi xoay 4 den 14 do.
Can: pip install pillow fonttools"""
import sys, random, io
from pathlib import Path
from fontTools.ttLib import TTCollection
from PIL import Image, ImageDraw, ImageFont, ImageFilter, ImageChops
S=Path(sys.argv[1]).resolve(); G=Path(sys.argv[2]).resolve(); NGHIENG="nghieng" in sys.argv[3:]
ra=S/"cuoi_mau"; ra.mkdir(parents=True,exist_ok=True); r=random.Random(11)
FONT="""Great Vibes|Dancing Script|Allura|Alex Brush|Parisienne|Sacramento|Pinyon Script|Tangerine|Italianno|Petit Formal Script|Charm|Charmonman|Lobster|Pacifico|Cormorant Garamond|Cormorant|Playfair Display|Cinzel|Cinzel Decorative|Marcellus|Bodoni Moda|Prata|Lora|Josefin Sans|Montserrat|Raleway|Quicksand|Poiret One|Satisfy|Cookie|Kaushan Script|Yellowtail|Amatic SC|Courgette|Mr De Haviland|Monsieur La Doulaise|Rouge Script|WindSong|Ballet|Birthstone|Ephesis|Fleur De Leah|Gwendolyn|Imperial Script|Lavishly Yours|Luxurious Script|MonteCarlo|Ole|Send Flowers|Style Script|The Nautigal|Whisper|Corinthia|Comforter|Caramel|Bonheur Royale|Meow Script|Mea Culpa|Licorice|Kolker Brush""".split("|")
CAU=["Minh Anh & Thu Hà","Lễ Thành Hôn","Lễ Vu Quy","Tân Hôn","Trăm Năm Hạnh Phúc","Đức Huy & Ngọc Lan"]; ANH=["Wedding Day","Save the Date","Welcome","Just Married","Mr & Mrs","Happy Wedding"]
muc=[]
for t in sorted(G.glob("google_*.ttc")):
    for i,f in enumerate(TTCollection(str(t),lazy=True).fonts):
        ten,k=f["name"].getDebugName(1),f["name"].getDebugName(2)
        if ten in FONT and k in("Regular","Bold"): muc.append((ten,k,t,i,"ễ" in map(chr,f.getBestCmap()) or 0x1EC5 in f.getBestCmap()))
print(len(muc),"kieu; thieu",set(FONT)-{m[0] for m in muc})
def nen(w,h,k):
    if k=="go":  # nen go
        b=Image.effect_noise((w//8+1,h),40).resize((w,h)).filter(ImageFilter.GaussianBlur(2)); return ImageChops.multiply(Image.merge("RGB",(b,b,b)).point(lambda v:min(255,int(v*1.2)+60)),Image.new("RGB",(w,h),(150,105,70)))
    if k=="la":  # phong la mo
        a=Image.new("RGB",(w,h),(40,62,44)); d=ImageDraw.Draw(a)
        for _ in range(260): x,y,s=r.randrange(w),r.randrange(h),r.randrange(20,90); d.ellipse((x,y,x+s,y+s//2),fill=(r.randrange(25,75),r.randrange(60,105),r.randrange(35,70)))
        return a.filter(ImageFilter.GaussianBlur(9))
    return Image.new("RGB",(w,h),k)
out=open(S/"cuoi_ds.tsv","w",encoding="utf8"); n=0
for ten,k,t,i,viet in muc:
    for kieu in ("bang","la","den"):
        cau=r.choice(CAU if viet else ANH); co=r.choice([64,90,130]); f=ImageFont.truetype(str(t),co,index=i)
        x0,y0,x1,y1=f.getbbox(cau); w,h=x1-x0+140,y1-y0+120; m=Image.new("L",(w,h),0); ImageDraw.Draw(m).text((70-x0,60-y0),cau,font=f,fill=255)
        if kieu=="bang": a=nen(w,h,(250,247,240)); mau=Image.linear_gradient("L").resize((w,h)); mau=Image.merge("RGB",(mau.point(lambda v:150+v//4),mau.point(lambda v:105+v//5),mau.point(lambda v:40+v//6)))
        elif kieu=="la": a=nen(w,h,"la"); mau=Image.new("RGB",(w,h),(252,250,244))
        else: a=nen(w,h,(28,26,40)); g=m.filter(ImageFilter.GaussianBlur(co/10)); a=Image.composite(Image.new("RGB",(w,h),(255,150,190)),a,g.point(lambda v:v*7//10)); mau=Image.new("RGB",(w,h),(255,240,246))
        a=Image.composite(mau,a,m).filter(ImageFilter.GaussianBlur(.6))
        if NGHIENG: a=a.rotate(r.choice([-1,1])*r.uniform(4,14),Image.BICUBIC,expand=True,fillcolor=a.getpixel((2,2)))
        b=io.BytesIO(); a.save(b,"JPEG",quality=82); p=ra/f"{n:03}_{kieu}.jpg"; p.write_bytes(b.getvalue()); out.write(f"{p}\t{cau}\t{t}\t{i}\t{kieu}\n"); n+=1
print(n,"anh")
