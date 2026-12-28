"""Bo kiem cua so that. Chay: python scripts/kiem/cua_so.py <thu_muc_tam> [exe] [ten_bai...]
Anh va kho font thu tu tao tu font co san cua Windows. Tin nhan gui thang vao cua so nen khong gianh chuot, ban phim.
Bai `dan_copy` dung toi clipboard: chi chay khi clipboard dang trong hoac la chu, va tra lai chu cu.
Bai `chup_man` phu mo man hinh khoang mot giay."""
import random, shutil, traceback
from may import *

TAM = Path(sys.argv[1]).resolve() / "kiem_cua_so"
EXE = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else GOC / "target/thu/ifindfont.exe"
KHO, ANH, TRONG, NGHIENG = TAM / "Kho font", TAM / "ap_phich.png", TAM / "trong.png", TAM / "nghieng.png"
MENU = lambda: user.FindWindowW("#32768", None)


def ps(lenh):
    kq = subprocess.run(["powershell", "-NoProfile", "-STA", "-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Add-Type -A System.Windows.Forms,System.Drawing; " + lenh],
                        capture_output=True, encoding="utf8")
    assert kq.returncode == 0, kq.stderr
    return kq.stdout.strip()


def chuan_bi():
    shutil.rmtree(TAM, ignore_errors=True)
    (KHO / "Co chan").mkdir(parents=True)
    for ten, cho_ in [("verdanab.ttf", KHO), ("georgiab.ttf", KHO / "Co chan"), ("tahoma.ttf", KHO)]:
        shutil.copy(Path(os.environ["SystemRoot"]) / "Fonts" / ten, cho_)
    # PowerShell doc lenh theo bang ma may, nen chu Viet dua qua file.
    (TAM / "chu.txt").write_text("Trà Sữa Nhà Làm\nMở cửa từ 8h", "utf8")
    ps(f"""$c=[IO.File]::ReadAllLines('{TAM / 'chu.txt'}'); $b=New-Object Drawing.Bitmap 900,600; $g=[Drawing.Graphics]::FromImage($b);
        $g.TextRenderingHint='AntiAliasGridFit'; $g.Clear([Drawing.Color]::FromArgb(250,240,220)); $m=New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(180,40,30));
        $g.DrawString($c[0],(New-Object Drawing.Font 'Verdana',56,'Bold','Pixel'),$m,120,150); $g.DrawString($c[1],(New-Object Drawing.Font 'Tahoma',34,'Regular','Pixel'),$m,300,380);
        $b.Save('{ANH}'); $x=New-Object Drawing.Bitmap 1100,800; $h=[Drawing.Graphics]::FromImage($x); $h.InterpolationMode='HighQualityBicubic';
        $h.Clear([Drawing.Color]::FromArgb(250,240,220)); $h.TranslateTransform(550,400); $h.RotateTransform(-11); $h.DrawImage($b,-450,-300,900,600); $x.Save('{NGHIENG}');
        $g.Clear([Drawing.Color]::Gray); $b.Save('{TRONG}')""")


def mo(ten, anh=(), cai_dat=None, google="khong_co"):
    home = TAM / ten; home.mkdir()
    if cai_dat is not None:
        (home / "cai_dat.txt").write_text(cai_dat, "utf8")
    return CuaSo(anh, home=home, exe=EXE, google=google)


def cai(ten):
    return (TAM / ten / "cai_dat.txt").read_text("utf8").splitlines()


def doc_xong(c, chu):
    cho(lambda: c.chu_doc() == chu, f"doc ra {chu!r}, dang la {c.chu_doc()!r}", 10); c.co_ket_qua()


def bam_con(cha, id_nut):
    for tin, phim in [(0x201, 1), (0x202, 0)]:
        user.PostMessageW(user.GetDlgItem(cha, id_nut), tin, phim, 5 | 5 << 16)
    time.sleep(0.3)


def go_phim(hwnd, *phim):
    for p in phim:
        user.PostMessageW(hwnd, 0x100, p, None); time.sleep(0.12)


# Goc anh va ti le trong khung trai (400 diem, le 20): anh 900 x 600 thu con 360 x 240.
def tren_anh(c, x, y):
    k = 360 / 900 * c.s
    cao_khung = c.co()[1] - int(56 * c.s) - int(124 * c.s)
    return 20 * c.s + x * k, 56 * c.s + (cao_khung - 600 * k) / 2 + y * k


def bai_trong():
    with mo("trong") as c:
        assert c.hien("rong_chup") and c.hien("rong_mo") and c.hien("rong_dan") and c.hien("nguon_font")
        assert not c.hien("mo_anh") and not c.hien("tat_ca") and not user.IsWindowVisible(c.o_chu)
        c.doi_co(100, 100); assert c.co()[0] >= 840 * c.s and c.co()[1] >= 560 * c.s, c.co()
        assert c.dong() == 0


def bai_tim():
    with mo("tim", [ANH]) as c:
        doc_xong(c, "Trà Sữa Nhà Làm")
        assert not c.hien("rong_chup") and c.hien("windows") and c.hien("them_thu_muc") and not c.hien("google")
        c.bam_tai(*tren_anh(c, 420, 402)); doc_xong(c, "Mở cửa từ 8h")
        c.keo([tren_anh(c, 60, 120), tren_anh(c, 500, 200), tren_anh(c, 860, 250)]); doc_xong(c, "Trà Sữa Nhà Làm")
        c.go("Tra Sua Nha Lam"); time.sleep(0.8); assert user.IsWindowVisible(c.danh_sach) and c.chu_doc() == "Tra Sua Nha Lam"
        c.go("@@@"); cho(lambda: c.hien("mot"), "bao khong tim duoc", 5)
        c.go(""); doc_xong(c, "Trà Sữa Nhà Làm")
        for _ in range(3):
            c.phim("Down")
        c.phim("Up"); c.lan(-5, *(v * 0.7 for v in c.co())); c.doi_co(870, 600); c.doi_co(1500, 900)
        assert c.dong() == 0


def bai_nghieng():
    """Anh chup nghieng: app tu xoay thang, khoanh lai vung giua anh van doc dung."""
    with mo("nghieng", [NGHIENG]) as c:
        doc_xong(c, "Trà Sữa Nhà Làm")
        w, h = 400 * c.s, c.co()[1] - 180 * c.s
        c.keo([(w * 0.08, 56 * c.s + h * 0.36), (w * 0.5, 56 * c.s + h * 0.4), (w * 0.92, 56 * c.s + h * 0.52)]); doc_xong(c, "Trà Sữa Nhà Làm")
        assert c.dong() == 0


def bai_google():
    """Font Google chi co ban rut gon: co nut Tai font, khong co Mo noi chua hay Cai vao Windows."""
    with mo("google", [ANH], google=KHO) as c:
        doc_xong(c, "Trà Sữa Nhà Làm"); cho(lambda: c.hien("google") and c.chu("google"), "hien nguon Google", 5)
        thay = lambda ten: bool(user.IsWindowVisible(user.GetDlgItem(c.danh_sach, ID_HANG[ten])))
        c.bam("windows"); cho(lambda: thay("mo_noi") and not thay("tai") and not thay("cai"), "hang font Windows", 5)
        c.bam("google"); cho(lambda: thay("tai") and thay("copy") and not thay("mo_noi") and not thay("cai"), "hang font Google", 5)
        assert c.dong() == 0


def bai_khong_chu():
    with mo("khong_chu", [TRONG]) as c:
        cho(lambda: c.hien("mot") and c.chu("mot") == "Mở ảnh khác", "bao khong doc duoc chu", 8)
        assert c.chu_doc() == "" and c.dong() == 0


def bai_thu_muc_rieng():
    mat = r"Z:\khong_co\font_cu"
    with mo("rieng", [ANH], f"font_windows=0\nthu_muc={KHO}\nthu_muc={mat}\n") as c:
        doc_xong(c, "Trà Sữa Nhà Làm")
        assert not c.hien("windows") and c.hien("rieng") and not c.hien("them_thu_muc")
        # Loc rieng thu muc mat: phai noi ro va cho doc lai.
        c.bam("rieng"); cho(MENU, "mo menu", 3); go_phim(c.hwnd, 0x28, 0x28, 0x28, 0x0D)
        cho(lambda: c.chu("rieng") == "font_cu" and c.hien("hai"), "bao mat thu muc", 5); assert c.chu("mot") == "Đọc lại"
        c.bam("hai"); hop = cho(lambda: c.cua_so_phu("Nguồn font"), "mo hop Nguon font", 5)
        assert not user.IsWindowEnabled(c.hwnd)
        bam_con(hop, 100); assert cai("rieng")[0] == "font_windows=1"
        bam_con(hop, 202); cho(MENU, "mo menu dong", 3); go_phim(hop, 0x26, 0x0D); time.sleep(0.4)
        assert [d for d in cai("rieng") if d.startswith("thu_muc")] == [f"thu_muc={KHO}"], cai("rieng")
        bam_con(hop, 2); assert not c.cua_so_phu("Nguồn font") and user.IsWindowEnabled(c.hwnd)
        assert c.chu("rieng") == "Thư mục riêng" and c.hien("windows"); c.co_ket_qua()
        # Chep them font vao thu muc rieng roi bam Doc lai: chi muc cua thu muc do duoc ghi moi.
        chi_muc = lambda: {(f.name, f.stat().st_size) for f in (TAM / "rieng/chi_muc").glob("*.ifi")}
        cu = chi_muc(); assert len(cu) == 2, cu
        shutil.copy(Path(os.environ["SystemRoot"]) / "Fonts/arial.ttf", KHO)
        c.bam("nguon_font"); hop = cho(lambda: c.cua_so_phu("Nguồn font"), "mo hop Nguon font", 5)
        bam_con(hop, 201); cho(MENU, "mo menu dong", 3); go_phim(hop, 0x28, 0x0D)
        cho(lambda: len(chi_muc() & cu) == 1 and len(chi_muc()) == 2, "ghi chi muc moi", 8); go_phim(hop, 0x1B)
        assert c.dong() == 0
    assert (KHO / "verdanab.ttf").exists() and (KHO / "Co chan/georgiab.ttf").exists(), "khong duoc dung toi font goc"


def bai_khong_nguon():
    with mo("khong_nguon", [ANH], "font_windows=0\n") as c:
        cho(lambda: c.hien("mot") and c.chu("mot") == "Mở Nguồn font", "nhac bat nguon", 8)
        assert c.dong() == 0


def bai_dan_copy():
    loai = ps("$d=[Windows.Forms.Clipboard]::GetDataObject(); if($d){$d.GetFormats() -join ','}")
    if loai and "UnicodeText" not in loai.split(","):
        return print("   bo qua: clipboard dang chua thu khac ngoai chu")
    luu = TAM / "clip.txt"
    ps(f"[IO.File]::WriteAllText('{luu}', [Windows.Forms.Clipboard]::GetText())")
    try:
        with mo("dan_copy") as c:
            ps(f"[Windows.Forms.Clipboard]::SetImage([Drawing.Image]::FromFile('{ANH}'))")
            c.bam("rong_dan"); doc_xong(c, "Trà Sữa Nhà Làm")
            user.PostMessageW(c.hwnd, 0x111, ID_HANG["copy"], None); time.sleep(0.5)
            assert ps("[Windows.Forms.Clipboard]::GetText()") == "Verdana Bold"
            assert c.dong() == 0
    finally:
        ps(f"$t=[IO.File]::ReadAllText('{luu}'); if($t){{[Windows.Forms.Clipboard]::SetText($t)}} else {{[Windows.Forms.Clipboard]::Clear()}}")
        luu.unlink()


def bai_ngau_nhien():
    """Bam, keo, cuon, doi co lien tuc: khong duoc sap hay treo."""
    r = random.Random(7)
    with mo("ngau_nhien", [ANH], f"thu_muc={KHO}\n") as c:
        c.co_ket_qua()
        for _ in range(500):
            w, h = c.co(); x, y = r.randrange(w), r.randrange(h)
            viec = r.randrange(9)
            if viec < 3:
                c.chuot(0x200, x, y); c.chuot(0x201, x, y, 1); c.chuot(0x200, r.randrange(w), r.randrange(h), 1); c.chuot(0x202, x, y)
            elif viec == 3:
                user.PostMessageW(c.hwnd, 0x100, r.choice([0x26, 0x28, 0x21, 0x22, 0x1B, 0x09]), None)
            elif viec == 4:
                # Tranh icon copy ben phai de khong dung toi clipboard.
                user.PostMessageW(c.danh_sach, 0x201, 1, r.randrange(max(w // 3, 1)) | r.randrange(h) << 16); user.PostMessageW(c.danh_sach, 0x202, 0, 0)
            elif viec == 5:
                user.PostMessageW(c.hwnd, 0x111, r.choice([ID["tat_ca"], ID["windows"]]), None)
            elif viec == 6:
                c.go(r.choice(["", "Trà", "Mở cửa từ 8h", "x" * 300, "@", "漢字", "Trà Sữa Nhà Làm"]))
            elif viec == 7:
                user.PostMessageW(c.hwnd, 0x20A, (r.choice([-120, 120, 600]) & 0xFFFF) << 16, (w - 60) | 300 << 16)
            else:
                user.SetWindowPos(c.hwnd, None, 0, 0, r.randrange(300, 1800), r.randrange(200, 1100), 0x0002 | 0x0004 | 0x0010)
            time.sleep(0.004)
        c.xong_viec(); assert c.dong() == 0


def bai_chup_man():
    with mo("chup_man") as c:
        for tin, phim in [(0x100, 0x1B), (0x205, 0)]:
            c.bam("rong_chup")
            man = cho(lambda: c.cua_so_phu("Khoanh chữ trên màn hình"), "hien man khoanh", 5)
            assert not user.IsWindowVisible(c.hwnd)
            user.PostMessageW(man, tin, phim, None); cho(lambda: user.IsWindowVisible(c.hwnd), "hien lai cua so", 5)
        assert c.hien("rong_chup") and c.dong() == 0


if __name__ == "__main__":
    chuan_bi()
    chon = sys.argv[3:] or [t[4:] for t in list(globals()) if t.startswith("bai_")]
    hong = 0
    for ten in chon:
        bat_dau = time.perf_counter()
        try:
            globals()["bai_" + ten](); print(f"DUOC {ten} {time.perf_counter() - bat_dau:.1f} s")
        except Exception:
            hong += 1; print(f"HONG {ten}"); traceback.print_exc(file=sys.stdout)
    shutil.rmtree(TAM, ignore_errors=True)
    sys.exit(hong)
