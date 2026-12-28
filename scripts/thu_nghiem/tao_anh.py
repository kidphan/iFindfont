import io, os, random, sys, unicodedata
from PIL import Image, ImageDraw, ImageFont, ImageFilter
import numpy as np
random.seed(7); np.random.seed(7)
out = sys.argv[1]; dirs = sys.argv[2].split(';'); n = int(sys.argv[3])
os.makedirs(out, exist_ok=True)
TEXTS = ["Chúc Mừng Năm Mới", "Khai Trương Hồng Phát", "Trà Sữa Nhà Làm", "Cà phê sáng 24h", "Giảm giá 50", "Thanh Hương", "Bánh Kem Sinh Nhật", "NHÀ HÀNG BIỂN XANH", "Quang Minh Studio", "Tiệc cưới Minh Anh", "Happy Birthday", "GRAND OPENING", "Mở cửa từ 8h", "Hoa Tươi Mỹ Dung", "Sale 2027"]
files = [os.path.join(d, f) for d in dirs for f in sorted(os.listdir(d)) if f.lower().endswith(('.ttf', '.otf', '.ttc'))]
random.shuffle(files)
rows, used = [], 0
def noaccent(s):
    return ''.join(c for c in unicodedata.normalize('NFD', s).replace('đ', 'd').replace('Đ', 'D') if not unicodedata.combining(c))
for f in files:
    if used >= n: break
    try:
        ft = ImageFont.truetype(f, 200, index=0)
        cmap_ok = lambda s: all(ft.getmask(c).getbbox() and bytes(ft.getmask(c)) != bytes(ft.getmask('\uffff')) for c in s if c != ' ')
        t = random.choice(TEXTS)
        if not cmap_ok(noaccent(t)): continue
        if not cmap_ok(t): t = noaccent(t)
        # bo font ky hieu / font chu khac he Latin co chu trung nhau
        if bytes(ft.getmask('A')) == bytes(ft.getmask('B')): continue
    except Exception: continue
    x0, y0, x1, y1 = ft.getbbox(t)
    big = Image.new('L', (x1 - x0 + 160, y1 - y0 + 160), 0)
    ImageDraw.Draw(big).text((80 - x0, 80 - y0), t, 255, font=ft)
    for lv, (px, blur, q, noise, rot) in {'1_net': (64, 0, 95, 0, 0), '2_vua': (40, .5, 70, 2, 0), '3_xau': (24, .7, 45, 5, 1)}.items():
        m = big.rotate(random.uniform(-rot, rot), Image.BICUBIC) if rot else big
        s = px / 145.0   # chieu cao chu hoa ~ px
        m = m.resize((max(8, int(m.width * s)), max(8, int(m.height * s))), Image.LANCZOS)
        if blur: m = m.filter(ImageFilter.GaussianBlur(blur))
        a = np.asarray(m, float)[..., None] / 255
        fg, bg = (np.array([200, 30, 40.]), np.array([250, 240, 215.])) if lv != '2_vua' else (np.array([255, 255, 255.]), np.array([20, 70, 140.]))
        im = bg * (1 - a) + fg * a + np.random.normal(0, noise, a.shape[:2] + (3,))
        im = Image.fromarray(im.clip(0, 255).astype('uint8'))
        buf = io.BytesIO(); im.save(buf, 'JPEG', quality=q); p = os.path.join(out, f'{used:03}_{lv}.jpg'); open(p, 'wb').write(buf.getvalue())
        rows.append('\t'.join([p, t, f, '0', lv]))
    used += 1
open(os.path.join(out, 'ds.tsv'), 'w', encoding='utf-8', newline='\n').write('\n'.join(rows))
print(used, 'font,', len(rows), 'anh')
