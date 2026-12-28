"""Tai ban rut gon cua Google Fonts va dong goi thanh thu muc google_fonts cho app.

Chay: python scripts/tai_google_fonts.py [so_MB_toi_da]     (mac dinh 60)
Can: pip install fonttools brotli

Ho nao cung co kieu thuong. Con cho thi them dam, nghieng, manh, rat dam, ho pho bien truoc.
Ca bo day du cac kieu do khoang 95 MB.

Moi kieu chu chi lay chu Latin, chu Viet, so va dau cau. Gui di dung ten font va bo chu co dinh duoi day,
khong lien quan gi toi anh hay chu cua nguoi dung. Dung giua chung thi chay lai se tai tiep.

Nhieu tac gia khong cho ban sua doi mang ten goc (Reserved Font Name cua giay phep OFL). Vi vay moi font trong bo
mang ten trung tinh "iFindfont 0001"; ten goc nam o phan mo ta, app doc tu do.
"""
import io, json, re, shutil, sys, time, unicodedata, urllib.parse, urllib.request
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from pathlib import Path

GOC = Path(__file__).resolve().parents[1]
RA, TAM = GOC / "google_fonts", GOC / "target/google_fonts_tam"
TOI_DA = int(sys.argv[1] if len(sys.argv) > 1 else 60) * 2**20
# Thu tu them kieu: (do dam, nghieng).
THEM = [(700, False), (400, True), (900, False), (300, False), (700, True)]
MOI_FILE = 100
# Phai la trinh duyet moi thi Google moi tra WOFF2, nhe bang nua TTF.
UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36"
TEN_DAM = {100: "Thin", 200: "ExtraLight", 300: "Light", 400: "Regular", 500: "Medium", 600: "SemiBold", 700: "Bold", 800: "ExtraBold", 900: "Black"}
GIU_NOTO = {"Noto Sans", "Noto Serif", "Noto Sans Mono", "Noto Sans Display", "Noto Serif Display"}
# Ghi giay phep theo thu muc apache/ va ufl/ cua kho google/fonts; con lai la OFL.
APACHE = set("""Aclonica|Calligraffitti|Cherry Cream Soda|Chewy|Coming Soon|Crafty Girls|Crushed|Fontdiner Swanky|Homemade Apple|Irish Grover
Just Another Hand|Kosugi|Kosugi Maru|Kranky|Luckiest Guy|Maiden Orange|Montez|Mountains of Christmas|Permanent Marker|Rancho|Redressed
Roboto Slab|Rochester|Rock Salt|Satisfy|Schoolbell|Slackey|Smokum|Special Elite|Sunshiney|Syncopate|Ultra|Unkempt|Walter Turncoat|Yellowtail""".replace("\n", "|").split("|"))
BO_QUA = re.compile(r"Material |Libre Barcode|Redacted|Flow |.* Guides$")


def bo_chu():
    dau = ["", "\u0300", "\u0301", "\u0309", "\u0303", "\u0323"]
    mu = dict(a=["", "\u0306", "\u0302"], e=["", "\u0302"], o=["", "\u0302", "\u031b"], u=["", "\u031b"], i=[""], y=[""])
    viet = [unicodedata.normalize("NFC", (c.upper() if hoa else c) + m + d) for hoa in (0, 1) for c, ds in mu.items() for m in ds for d in dau]
    thuong = "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
    return "".join(dict.fromkeys(" " + thuong + thuong.lower() + "0123456789đĐ" + "".join(viet) + ".,:;!?&@#%()'\"“”‘’-–/+*₫$"))


def tai(url):
    for lan in range(4):
        try:
            return urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": UA}), timeout=40).read()
        except urllib.error.HTTPError as loi:
            if loi.code in (400, 404):
                raise
        except OSError:
            pass
        time.sleep(1.5 * (lan + 1))
    raise OSError("khong tai duoc sau 4 lan")


def danh_sach():
    file = TAM / "danh_sach.json"
    if not file.exists():
        file.write_bytes(tai("https://fonts.google.com/metadata/fonts"))
    tho = file.read_text("utf8")
    ho = []
    for x in json.loads(tho[tho.index("{"):])["familyMetadataList"]:
        ten = x["family"]
        # Ho Noto cua he chu khac dung chung phan Latin voi Noto Sans, Noto Serif.
        if "latin" not in x["subsets"] or BO_QUA.match(ten) or x.get("colorCapabilities") or ten.startswith("Noto ") and ten not in GIU_NOTO:
            continue
        ho.append((ten, {(int(k.rstrip("i")), k.endswith("i")) for k in x["fonts"]}, x["popularity"]))
    return ho


def cac_dot():
    """Tung dot (ho, kieu) nen tai, dot quan trong truoc."""
    ho = sorted(danh_sach(), key=lambda h: h[2])
    yield [(t, [min(k, key=lambda v: (v[1], abs(v[0] - 400)))]) for t, k, _ in ho]
    for kieu in THEM:
        muc = [(t, [kieu]) for t, k, _ in ho if kieu in k]
        for i in range(0, len(muc), 40):
            yield muc[i:i + 40]


def ten_file(ten, dam, nghieng):
    return TAM / f"{re.sub(r'[^A-Za-z0-9]', '_', ten)}-{dam}{'i' if nghieng else ''}.woff2"


def tai_ho(ho):
    ten, kieu = ho
    thieu = [k for k in kieu if not ten_file(ten, *k).exists()]
    if not thieu:
        return None
    truc = ";".join(f"{i:d},{d}" for i, d in sorted((n, d) for d, n in thieu))
    try:
        css = tai(f"https://fonts.googleapis.com/css2?family={urllib.parse.quote_plus(ten)}:ital,wght@{truc}&text={urllib.parse.quote(bo_chu())}").decode()
        for khoi in css.split("@font-face")[1:]:
            lay = lambda mau: re.search(mau, khoi).group(1)
            dich = ten_file(ten, int(lay(r"font-weight: (\d+)")), lay(r"font-style: (\w+)") == "italic")
            du_lieu = tai(lay(r"url\((.*?)\)"))
            dich.with_suffix(".tam").write_bytes(du_lieu); dich.with_suffix(".tam").replace(dich)
    except Exception as loi:
        return f"{ten}: {loi}"


def gon(muc):
    """Mot file WOFF2 -> TTF da bo phan app khong dung, ten viet lai. Tra ve (ten ho, giay phep, byte)."""
    from fontTools.ttLib import TTFont
    so, ten, dam, nghieng = muc
    try:
        font = TTFont(io.BytesIO(ten_file(ten, dam, nghieng).read_bytes()))
        for bang in ("STAT", "GDEF", "gasp", "fpgm", "prep", "cvt ", "DSIG", "meta", "hdmx", "VDMX", "LTSH", "kern", "MVAR", "fvar", "avar", "HVAR", "gvar"):
            if bang in font and not (bang == "kern" and "GPOS" not in font):
                del font[bang]
        if "glyf" in font:
            for g in font["glyf"].glyphs.values():
                g.expand(font["glyf"])
                g.removeHinting()
        bang_ten = font["name"]
        cu = {i: bang_ten.getDebugName(i) or "" for i in (0, 13, 14)}
        bang_ten.names = []
        kieu = TEN_DAM.get(dam, str(dam))
        kieu = "Italic" if nghieng and dam == 400 else kieu + (" Italic" if nghieng else "")
        for i, chu in {1: f"iFindfont {so:04}", 2: kieu, 10: f"Subset of {ten}", **{k: v for k, v in cu.items() if v}}.items():
            bang_ten.setName(chu, i, 3, 1, 0x409)
        ra = io.BytesIO(); font.flavor = None; font.save(ra)
        phep = "UFL-1.0" if ten.split()[0] == "Ubuntu" else "Apache-2.0" if ten in APACHE or "apache" in (cu[0] + cu[13] + cu[14]).lower() else "OFL-1.1"
        return ten, f"[{phep}] " + " | ".join(" ".join(v.split()) for v in (cu[0], cu[14] or cu[13][:120]) if v), ra.getvalue()
    except Exception as loi:
        return ten, None, f"{ten} {dam}: {loi}"


def dong_goi():
    from fontTools.ttLib import TTCollection, TTFont
    muc = [(so, ten, d, n) for so, (ten, kieu, _) in enumerate(sorted(danh_sach(), key=lambda h: h[0].lower()), 1) for d, n in sorted(kieu) if ten_file(ten, d, n).exists()]
    with ProcessPoolExecutor(6) as may:
        xong = list(may.map(gon, muc, chunksize=20))
    hong = [x[2] for x in xong if x[1] is None]
    tot = [x for x in xong if x[1] is not None]
    RA.mkdir(parents=True, exist_ok=True)
    moi = set()
    for i in range(0, len(tot), MOI_FILE):
        nhom = TTCollection(); nhom.fonts = [TTFont(io.BytesIO(x[2])) for x in tot[i:i + MOI_FILE]]
        file = RA / f"google_{i // MOI_FILE:02}.ttc"; nhom.save(file); moi.add(file)
    for cu in set(RA.glob("google_*.ttc")) - moi:
        cu.unlink()
    phep = {x[0]: x[1] for x in tot}
    dau = """Bo font nay la ban rut gon cua Google Fonts, chi de iFindfont so net chu: moi font chi con chu Latin, chu Viet, so va dau cau,
va mang ten trung tinh. Ban goc day du: https://fonts.google.com
Moi font van theo giay phep cua tac gia, ghi trong ngoac vuong; van ban day du nam trong ba file cung thu muc.

These are reduced versions of fonts from Google Fonts, used by iFindfont only to compare letter shapes: each keeps Latin and
Vietnamese letters, digits and punctuation, and carries a neutral name. Get the originals at https://fonts.google.com
Each font stays under its author's licence, shown in square brackets; the full texts are in the three files next to this one.

"""
    (RA / "GIAY_PHEP.txt").write_text(dau + "\n".join(f"{t}: {p}" for t, p in phep.items()) + "\n", "utf8", newline="\n")
    for file in (GOC / "docs/giay_phep_font").glob("*.txt"):
        shutil.copy2(file, RA)
    print(f"dong goi {len(tot)} kieu chu cua {len(phep)} ho vao {len(moi)} file, {sum(f.stat().st_size for f in moi) / 2**20:.1f} MB")
    return hong


if __name__ == "__main__":
    TAM.mkdir(parents=True, exist_ok=True)
    bat_dau, hong = time.time(), []
    da_tai = lambda: sum(f.stat().st_size for f in TAM.glob("*.woff2"))
    with ThreadPoolExecutor(12) as may:
        for i, dot in enumerate(cac_dot()):
            if i and da_tai() >= TOI_DA:
                break
            hong += filter(None, may.map(tai_ho, dot))
            print(f"dot {i}: {len(dot)} kieu, tong {da_tai() / 2**20:.1f} MB, {time.time() - bat_dau:.0f} s", flush=True)
    hong += dong_goi()
    print(f"{len(hong)} loi", *hong[:30], sep="\n  ")
