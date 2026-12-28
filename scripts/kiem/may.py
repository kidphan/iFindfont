"""Mo cua so iFindfont that, bam nut va chup hinh cua so. Khong gianh chuot hay ban phim cua nguoi dung:
moi thao tac gui thang vao cua so do bang tin nhan cua Windows."""
import ctypes, os, struct, subprocess, sys, time, zlib
from ctypes import wintypes as W
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")
user, gdi, kernel = (ctypes.WinDLL(n, use_last_error=True) for n in ("user32", "gdi32", "kernel32"))
psapi = ctypes.WinDLL("psapi")
user.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
P, I = ctypes.c_void_p, ctypes.c_int
for lib, name, result, args in [
    (user, "GetDlgItem", P, [P, I]), (user, "FindWindowExW", P, [P, P, W.LPCWSTR, W.LPCWSTR]), (user, "FindWindowW", P, [W.LPCWSTR, W.LPCWSTR]), (user, "IsWindowVisible", W.BOOL, [P]), (user, "IsWindowEnabled", W.BOOL, [P]),
    (user, "GetWindowThreadProcessId", W.DWORD, [P, P]), (user, "PostMessageW", W.BOOL, [P, W.UINT, P, P]),
    (user, "SendMessageTimeoutW", P, [P, W.UINT, P, P, W.UINT, W.UINT, P]), (user, "GetClientRect", W.BOOL, [P, P]),
    (user, "GetWindowRect", W.BOOL, [P, P]), (user, "ClientToScreen", W.BOOL, [P, P]), (user, "GetClassNameW", I, [P, W.LPWSTR, I]),
    (user, "GetWindowTextW", I, [P, W.LPWSTR, I]), (user, "SetWindowPos", W.BOOL, [P, P, I, I, I, I, W.UINT]), (user, "GetDC", P, [P]),
    (user, "ReleaseDC", I, [P, P]), (user, "PrintWindow", W.BOOL, [P, P, W.UINT]), (user, "GetDpiForWindow", W.UINT, [P]),
    (gdi, "CreateCompatibleDC", P, [P]), (gdi, "CreateCompatibleBitmap", P, [P, I, I]), (gdi, "SelectObject", P, [P, P]),
    (gdi, "GetDIBits", I, [P, P, W.UINT, W.UINT, P, P, W.UINT]), (gdi, "DeleteObject", W.BOOL, [P]), (gdi, "DeleteDC", W.BOOL, [P]),
    (kernel, "OpenProcess", P, [W.DWORD, W.BOOL, W.DWORD]), (kernel, "CloseHandle", W.BOOL, [P]),
]:
    f = getattr(lib, name); f.restype, f.argtypes = result, args
psapi.GetProcessMemoryInfo.argtypes = [P, P, W.DWORD]

GOC = Path(__file__).resolve().parents[2]
ID = {n: i + 1 for i, n in enumerate(
    "chup_man mo_anh dan nguon_font tat_ca windows rieng them_thu_muc google rong_chup rong_mo rong_dan mot hai".split())}
ID_HANG = dict(copy=101, mo_noi=102, cai=103, tai=105)
PHIM = dict(Esc=0x1B, Enter=0x0D, Left=0x25, Up=0x26, Right=0x27, Down=0x28, Delete=0x2E, Home=0x24, End=0x23, Tab=0x09)


def cho(xet, viec, toi_da=30.0):
    het = time.perf_counter() + toi_da
    while True:
        gia_tri = xet()
        if gia_tri:
            return gia_tri
        assert time.perf_counter() < het, f"Qua {toi_da} s ma chua: {viec}"
        time.sleep(0.02)


class _Nho(ctypes.Structure):
    _fields_ = [("cb", W.DWORD), ("loi", W.DWORD)] + [(n, ctypes.c_size_t) for n in (
        "dinh_ws", "ws", "a", "b", "c", "d", "pagefile", "dinh_pagefile", "rieng")]


def tieu_de(hwnd):
    dem = ctypes.create_unicode_buffer(400)
    user.GetWindowTextW(hwnd, dem, 400)
    return dem.value


class CuaSo:
    def __init__(self, anh=(), home=None, exe=None, google="khong_co"):
        """`home` la thu muc cai dat va chi muc rieng cho lan thu, khong dung toi cua nguoi dung."""
        exe = exe or GOC / "target/thu/ifindfont.exe"
        moi = dict(os.environ, IFINDFONT_HOME=str(home))
        if google:  # None: de app tu tim thu muc google_fonts canh file exe
            moi["IFINDFONT_GOOGLE"] = str(google)
        self.bat_dau = time.perf_counter()
        self.viec = subprocess.Popen([str(exe), *map(str, anh)], env=moi, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.hwnd = cho(self._tim, "hien cua so")
        self.mo_trong = time.perf_counter() - self.bat_dau
        self.s = user.GetDpiForWindow(self.hwnd) / 96

    def _tim(self):
        assert self.viec.poll() is None, f"app tat som, ma {self.viec.returncode}: {self.viec.stdout.read().decode('utf8', 'replace')}"
        thay = []

        @ctypes.WINFUNCTYPE(W.BOOL, P, P)
        def moi_cai(hwnd, _):
            pid, lop = W.DWORD(), ctypes.create_unicode_buffer(40)
            user.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            user.GetClassNameW(hwnd, lop, 40)
            if pid.value == self.viec.pid and lop.value == "IFindfontWindow" and tieu_de(hwnd) == "iFindfont" and user.IsWindowVisible(hwnd):
                thay.append(hwnd)
            return True
        user.EnumWindows(moi_cai, None)
        return thay[0] if thay else None

    def xong_viec(self):
        """Cho cua so xu ly het tin nhan dang cho. SendMessage chay truoc tin da PostMessage nen phai nghi mot nhip."""
        time.sleep(0.12)
        kq = ctypes.c_size_t()
        song = user.SendMessageTimeoutW(self.hwnd, 0, None, None, 2, 15000, ctypes.byref(kq))
        assert self.viec.poll() is None, f"app da sap, ma {self.viec.returncode & 0xFFFFFFFF:08X}"
        assert song, "cua so treo qua 15 s"

    def nut(self, ten):
        return user.GetDlgItem(self.hwnd, ID[ten])

    def chu(self, ten):
        dem = ctypes.create_unicode_buffer(200)
        user.GetWindowTextW(self.nut(ten), dem, 200)
        return dem.value

    def hop_thoai(self):
        """Hop hoi cua Windows do app nay dang mo, neu co."""
        thay = []

        @ctypes.WINFUNCTYPE(W.BOOL, P, P)
        def moi_cai(hwnd, _):
            pid, lop = W.DWORD(), ctypes.create_unicode_buffer(40)
            user.GetWindowThreadProcessId(hwnd, ctypes.byref(pid)); user.GetClassNameW(hwnd, lop, 40)
            if pid.value == self.viec.pid and lop.value == "#32770" and user.IsWindowVisible(hwnd):
                thay.append(hwnd)
            return True
        user.EnumWindows(moi_cai, None)
        return thay[0] if thay else None

    def tra_loi(self, nut):
        """1 la OK, 2 la Cancel."""
        user.PostMessageW(cho(self.hop_thoai, "hien hop hoi", 5), 0x111, nut, None)
        cho(lambda: not self.hop_thoai(), "dong hop hoi", 5)

    def hien(self, ten):
        return bool(user.IsWindowVisible(self.nut(ten)))

    def bat(self, ten):
        return bool(user.IsWindowEnabled(self.nut(ten)))

    def o_nut(self, ten):
        """(x, y, rong, cao) cua nut trong cua so."""
        r, goc = W.RECT(), W.POINT()
        user.GetWindowRect(self.nut(ten), ctypes.byref(r)); user.ClientToScreen(self.hwnd, ctypes.byref(goc))
        return r.left - goc.x, r.top - goc.y, r.right - r.left, r.bottom - r.top

    def bam(self, ten):
        assert self.hien(ten) and self.bat(ten), f"nut {ten} dang an hoac bi khoa"
        for tin, phim in [(0x201, 1), (0x202, 0)]:
            user.PostMessageW(self.nut(ten), tin, phim, 5 | 5 << 16)
        self.xong_viec(); self.xong_viec()

    def chuot(self, tin, x, y, phim=0):
        user.PostMessageW(self.hwnd, tin, phim, (int(x) & 0xFFFF) | (int(y) & 0xFFFF) << 16)

    def re(self, x, y):
        self.chuot(0x200, x, y); self.xong_viec()

    def bam_tai(self, x, y):
        self.re(x, y); self.chuot(0x201, x, y, 1); self.chuot(0x202, x, y); self.xong_viec()

    def keo(self, diem, phai=False):
        xuong, len_, phim = (0x204, 0x205, 2) if phai else (0x201, 0x202, 1)
        self.re(*diem[0]); self.chuot(xuong, *diem[0], phim)
        for d in diem[1:]:
            self.chuot(0x200, *d, phim)
        self.chuot(len_, *diem[-1]); self.xong_viec()

    def lan(self, nac, x, y):
        goc = W.POINT(); user.ClientToScreen(self.hwnd, ctypes.byref(goc))
        user.PostMessageW(self.hwnd, 0x20A, ((nac * 120) & 0xFFFF) << 16, ((int(x) + goc.x) & 0xFFFF) | ((int(y) + goc.y) & 0xFFFF) << 16)
        self.xong_viec()

    def phim(self, ten):
        user.PostMessageW(self.hwnd, 0x100, PHIM.get(ten) or ord(ten), 0); self.xong_viec()

    def co(self):
        r = W.RECT(); user.GetClientRect(self.hwnd, ctypes.byref(r))
        return r.right, r.bottom

    def doi_co(self, w, h):
        user.SetWindowPos(self.hwnd, None, 0, 0, int(w * self.s), int(h * self.s), 0x0002 | 0x0004 | 0x0010); self.xong_viec()

    def chup(self, dich=None, hwnd=None):
        """Chup rieng phan ben trong cua so, ke ca khi bi cua so khac che. Tra ve (rong, cao, BGRA)."""
        self.xong_viec()
        hwnd = hwnd or self.hwnd
        r = W.RECT(); user.GetClientRect(hwnd, ctypes.byref(r)); w, h = r.right, r.bottom
        man = user.GetDC(None); dc = gdi.CreateCompatibleDC(man); anh = gdi.CreateCompatibleBitmap(man, w, h)
        cu = gdi.SelectObject(dc, anh)
        assert user.PrintWindow(hwnd, dc, 3)
        gdi.SelectObject(dc, cu)
        dau = ctypes.create_string_buffer(struct.pack("<IiiHHIIiiII", 40, w, -h, 1, 32, 0, 0, 0, 0, 0, 0))
        du_lieu = ctypes.create_string_buffer(w * h * 4)
        gdi.GetDIBits(dc, anh, 0, h, du_lieu, dau, 0)
        gdi.DeleteObject(anh); gdi.DeleteDC(dc); user.ReleaseDC(None, man)
        tho = du_lieu.raw
        if dich:
            rgb = bytearray(w * h * 3)
            rgb[0::3], rgb[1::3], rgb[2::3] = tho[2::4], tho[1::4], tho[0::4]
            hang = b"".join(b"\0" + rgb[i:i + w * 3] for i in range(0, len(rgb), w * 3))
            manh = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
            Path(dich).write_bytes(b"\x89PNG\r\n\x1a\n" + manh(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                                   + manh(b"IDAT", zlib.compress(hang, 1)) + manh(b"IEND", b""))
        return w, h, tho

    def nho(self):
        """(dang dung, dinh) bo nho rieng, MB."""
        tt = kernel.OpenProcess(0x1000 | 0x0010, False, self.viec.pid)
        c = _Nho(); c.cb = ctypes.sizeof(c)
        psapi.GetProcessMemoryInfo(tt, ctypes.byref(c), c.cb); kernel.CloseHandle(tt)
        return round(c.rieng / 2**20), round(c.dinh_pagefile / 2**20)

    @property
    def danh_sach(self):
        """Cua so con chua danh sach ket qua."""
        return user.FindWindowExW(self.hwnd, None, "IFindfontWindow", "Font giống nhất")

    def cua_so_phu(self, ten):
        """Cua so khac cua app theo tieu de, vi du hop Nguon font."""
        thay = []

        @ctypes.WINFUNCTYPE(W.BOOL, P, P)
        def moi_cai(hwnd, _):
            pid = W.DWORD(); user.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if pid.value == self.viec.pid and tieu_de(hwnd) == ten and user.IsWindowVisible(hwnd):
                thay.append(hwnd)
            return True
        user.EnumWindows(moi_cai, None)
        return thay[0] if thay else None

    @property
    def o_chu(self):
        return user.GetDlgItem(self.hwnd, 50)

    def chu_doc(self):
        """Chu dang nam trong o "Chu trong anh"."""
        dem = ctypes.create_unicode_buffer(400); kq = ctypes.c_size_t()
        user.SendMessageTimeoutW(self.o_chu, 0x0D, 400, ctypes.cast(dem, P), 2, 5000, ctypes.byref(kq))
        return dem.value

    def go(self, chu):
        """Thay ca o chu nhu nguoi dung vua go."""
        dem = ctypes.create_unicode_buffer(chu); kq = ctypes.c_size_t()
        user.SendMessageTimeoutW(self.o_chu, 0x0C, None, ctypes.cast(dem, P), 2, 5000, ctypes.byref(kq))

    def co_ket_qua(self, toi_da=20):
        cho(lambda: self.viec.poll() is not None or user.IsWindowVisible(self.danh_sach), "ra danh sach font", toi_da)
        self.xong_viec()

    def dong(self):
        user.PostMessageW(self.hwnd, 0x10, None, None)
        self.viec.wait(20)
        return self.viec.returncode

    def __enter__(self):
        return self

    def __exit__(self, *_):
        if self.viec.poll() is None:
            self.viec.kill()
