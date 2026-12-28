"""Tao app/icons/icon.ico. Chay: python scripts/tao_icon.py
Chu F trang tren o vuong bo goc, tinh thang tung diem anh nen khong can thu vien nao."""
import pathlib, struct, zlib

DICH = pathlib.Path(__file__).resolve().parent.parent / "app" / "icons" / "icon.ico"
CO = [16, 20, 24, 32, 40, 48, 64, 128, 256]
CHAM, TRANG = (0x4F, 0x46, 0xE5), (255, 255, 255)


def o_vuong(x, y, trai, tren, canh, bo):
    """Khoang cach tu diem toi mep hinh vuong bo goc, am la nam trong."""
    giua = canh / 2 - bo
    dx, dy = abs(x - trai - canh / 2) - giua, abs(y - tren - canh / 2) - giua
    return (max(dx, 0) ** 2 + max(dy, 0) ** 2) ** 0.5 + min(max(dx, dy), 0) - bo


def chu_nhat(x, y, trai, tren, rong, cao):
    """Khoang cach tu diem toi mep hinh chu nhat, am la nam trong."""
    dx, dy = abs(x - trai - rong / 2) - rong / 2, abs(y - tren - cao / 2) - cao / 2
    return (max(dx, 0) ** 2 + max(dy, 0) ** 2) ** 0.5 + min(max(dx, dy), 0)


# Ba net cua chu F tren khung 24, giong `draw_logo` trong app/src/canvas.rs.
NET = [(6.5, 4.0, 3.6, 16.0), (6.5, 4.0, 12.0, 3.6), (6.5, 10.6, 9.6, 3.4)]


def ve(co):
    """Khung 32 diem; chu F ve tren khung 24 dat vao giua."""
    dong = []
    for j in range(co):
        hang = bytearray(b"\0")
        for i in range(co):
            x, y = (i + 0.5) * 32 / co, (j + 0.5) * 32 / co
            u, v = x - 4, y - 4
            phu = lambda cach, ti_le: min(max(0.5 - cach * ti_le, 0), 1)
            p = phu(min(chu_nhat(u, v, *net) for net in NET), co / 32)
            mau = tuple(a + (b - a) * p for a, b in zip(CHAM, TRANG))
            hang += bytes(round(c) for c in mau) + bytes([round(255 * phu(o_vuong(x, y, 0, 0, 32, 8), co / 32))])
        dong.append(bytes(hang))
    manh = lambda ten, than: struct.pack(">I", len(than)) + ten + than + struct.pack(">I", zlib.crc32(ten + than))
    return (b"\x89PNG\r\n\x1a\n" + manh(b"IHDR", struct.pack(">IIBBBBB", co, co, 8, 6, 0, 0, 0))
            + manh(b"IDAT", zlib.compress(b"".join(dong), 9)) + manh(b"IEND", b""))


def main():
    dau, than = struct.pack("<HHH", 0, 1, len(CO)), b""
    for co in CO:
        png = ve(co)
        dau += struct.pack("<BBBBHHII", co % 256, co % 256, 0, 0, 1, 32, len(png), 6 + 16 * len(CO) + len(than))
        than += png
    DICH.parent.mkdir(parents=True, exist_ok=True)
    DICH.write_bytes(dau + than)
    print("xong:", DICH.name, len(dau + than), "byte")


if __name__ == "__main__":
    main()
