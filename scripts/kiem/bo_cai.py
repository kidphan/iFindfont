"""Cai thu bo cai vao thu muc tam, chay app tu do, cai de, roi go. Chay: python scripts/kiem/bo_cai.py <thu_muc_tam>
Dung chung loi tat, muc go cai dat va thu muc du lieu voi ban that, nen khong chay tren may dang dung iFindfont."""
import hashlib, shutil
import cua_so
from may import *

TAM = Path(sys.argv[1]).resolve() / "kiem_bo_cai"
BO_CAI = max((GOC / "dist/phat_hanh").glob("iFindfont_*_cai_dat.exe"), key=lambda p: p.stat().st_mtime)
O, LOI_TAT, DU_LIEU = TAM / "Ứng dụng iFindfont", Path.home() / "Desktop/iFindfont.lnk", Path(os.environ["LOCALAPPDATA"]) / "iFindfont"


def chup_bo_cai(dich):
    viec = subprocess.Popen([str(BO_CAI)])
    c = CuaSo.__new__(CuaSo); c.viec, c.hwnd = viec, None
    try:
        # Hop dau tien chi bao dang kiem tra file; trang cai that moi co nut Cai dat (ma 1).
        t = time.perf_counter()
        c.hwnd = cho(lambda: (h := c.hop_thoai()) and user.IsWindowVisible(user.GetDlgItem(h, 1)) and h, "hien trang cai", 60)
        print(f"mo bo cai: {time.perf_counter() - t:.1f} s"); time.sleep(0.5); c.chup(dich)
    finally:
        viec.kill()


def main():
    assert not LOI_TAT.exists() and not DU_LIEU.exists(), "may nay dang dung iFindfont"
    shutil.rmtree(TAM, ignore_errors=True); TAM.mkdir(parents=True)
    chup_bo_cai(TAM / "bo_cai.png")
    for lan in ("cai moi", "cai de"):
        t = time.perf_counter()
        # /D phai dung cuoi va khong co dau nhay, ke ca khi duong dan co khoang trang.
        assert subprocess.run(f'"{BO_CAI}" /S /D={O}').returncode == 0
        print(f"{lan}: {time.perf_counter() - t:.1f} s")
    nguon = GOC / "dist/iFindfont"
    for f in (p for p in nguon.rglob("*") if p.is_file()):
        a, b = (hashlib.file_digest(open(p, "rb"), "sha256").digest() for p in (f, O / f.relative_to(nguon)))
        assert a == b, f
    assert LOI_TAT.exists()
    kiem = subprocess.run([sys.executable, str(Path(__file__).with_name("cua_so.py")), str(TAM), str(O / "iFindfont.exe"), "tim", "thu_muc_rieng"],
                          capture_output=True, text=True, encoding="utf8")
    print(kiem.stdout.strip()); assert kiem.returncode == 0
    # Nut nguon chi hien khi da mo anh. Khong chi cho thu muc font, de app tu tim bo kem theo.
    cua_so.chuan_bi()
    with CuaSo([cua_so.ANH], home=TAM / "nha", exe=O / "iFindfont.exe", google=None) as c:
        cho(lambda: c.hien("google"), "ban cai co nguon Google Fonts", 20); c.co_ket_qua(); c.bam("google"); time.sleep(1); c.chup(TAM / "ban_cai.png")
        # App dang mo thi khong duoc go.
        subprocess.run(f'"{O / "go_cai_dat.exe"}" /S'); time.sleep(3); assert (O / "iFindfont.exe").exists(); assert c.dong() == 0
    la = O / "file_cua_nguoi_dung.txt"; la.write_text("giu lai")
    subprocess.run(f'"{O / "go_cai_dat.exe"}" /S')
    cho(lambda: not (O / "go_cai_dat.exe").exists() and not LOI_TAT.exists(), "go xong", 30); time.sleep(0.5)
    assert [p.name for p in O.rglob("*")] == [la.name], list(O.rglob("*"))
    shutil.rmtree(cua_so.TAM)
    print("DAT  bo cai")


if __name__ == "__main__":
    main()
