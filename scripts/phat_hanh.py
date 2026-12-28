"""Dung ban phat hanh. Chay: python scripts/phat_hanh.py [--thu]
Ra: dist/iFindfont (chep di la chay) va dist/phat_hanh/iFindfont_<phien ban>_cai_dat.exe kem ma SHA-256.
`--thu` cho phep con thay doi chua commit. Script chi tao file tren may, khong dang gi len mang."""
import hashlib, json, os, pathlib, re, shutil, subprocess, sys

GOC = pathlib.Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-gnu"
NHA = pathlib.Path.home()
GACH = "=" * 78
FONT = GOC / "google_fonts"


def chay(*lenh, **them):
    return subprocess.run(lenh, cwd=GOC, check=True, **them)


def tim_makensis():
    noi = [shutil.which("makensis"), *pathlib.Path(os.environ["LOCALAPPDATA"]).glob("tauri/NSIS*/makensis.exe"),
           pathlib.Path(os.environ["ProgramFiles(x86)"]) / "NSIS/makensis.exe"]
    return next((p for p in noi if p and pathlib.Path(p).is_file()), None) or sys.exit("Can NSIS 3: https://nsis.sourceforge.io")


def thu_vien_trong_exe(meta):
    """Cac crate duoc lien ket vao exe, bo phan chi dung luc build, luc test va proc-macro."""
    goi = {p["id"]: p for p in meta["packages"]}
    nut = {n["id"]: n for n in meta["resolve"]["nodes"]}
    macro = {i for i, p in goi.items() if any("proc-macro" in t["kind"] for t in p["targets"])}
    cho, da = [i for i, p in goi.items() if p["name"] == "ifindfont"], set()
    while cho:
        i = cho.pop()
        if i in da or i in macro:
            continue
        da.add(i)
        cho += [d["pkg"] for d in nut[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted((goi[i] for i in da if goi[i]["source"]), key=lambda p: (p["name"], p["version"]))


def gom_giay_phep(ds):
    """Moi van ban giay phep chi in mot lan, kem danh sach thu vien dung no."""
    van_ban, thieu = {}, []
    for p in ds:
        thu_muc = pathlib.Path(p["manifest_path"]).parent
        file = [f for f in sorted(thu_muc.iterdir()) if f.is_file() and f.name.upper().startswith(("LICEN", "COPY", "NOTICE", "UNLICENSE"))]
        if not file:
            thieu.append(p)
        for f in file:
            chu = f.read_text("utf8", errors="replace").replace("\r\n", "\n").strip()
            van_ban.setdefault(" ".join(chu.split()), (chu, []))[1].append(f"{p['name']} {p['version']}")
    if thieu:
        sys.exit("khong kem file giay phep, can xem tay: " + ", ".join(f"{p['name']} {p['version']} ({p['license']}) {p['repository']}" for p in thieu))
    dong = ["iFindfont is released under the MIT License (see LICENSE.txt).",
            "The fonts in google_fonts are covered by google_fonts/GIAY_PHEP.txt and the licence texts next to it.", "",
            "iFindfont.exe also contains the libraries below, each under its own license.", "",
            *(f"  {p['name']} {p['version']}  -  {p['license']}  -  {p['repository'] or 'https://crates.io/crates/' + p['name']}" for p in ds), "",
            "The Rust standard library is covered by RUST_LIBRARY_COPYRIGHT.html.",
            "Startup code comes from mingw-w64 (https://www.mingw-w64.org) and libgcc (GPL-3.0 with the GCC Runtime Library Exception)."]
    for chu, ten in van_ban.values():
        dong += ["", GACH, "Applies to: " + ", ".join(ten), GACH, "", chu]
    return "\n".join(dong) + "\n"


def kiem_exe(exe):
    than = exe.read_bytes()
    for dau in {str(NHA), NHA.as_posix(), str(GOC), GOC.as_posix()}:
        if dau.lower().encode() in than.lower():
            sys.exit(f"exe con chua duong dan may: {dau}")
    # Doc bang nhap that (objdump co san trong MinGW), khong tim chuoi: MinGW de lai ten libgcc trong exe du khong can no.
    bang = chay("objdump", "-p", str(exe), capture_output=True, text=True).stdout
    dll = set(re.findall(r"DLL Name: (\S+)", bang))
    system32 = pathlib.Path(os.environ["SystemRoot"]) / "System32"
    la = {d for d in dll if not d.lower().startswith("api-ms-win-") and not (system32 / d).exists()}
    if la or not dll:
        sys.exit(f"exe can DLL ngoai Windows: {la or 'khong doc duoc bang nhap'}")


def main():
    if "--thu" not in sys.argv and chay("git", "status", "--porcelain", capture_output=True).stdout.strip():
        sys.exit("Con thay doi chua commit. Commit truoc de ban phat hanh khop voi ma nguon.")
    font = sorted(FONT.glob("*.t*"))
    if not {"GIAY_PHEP.txt", "OFL-1.1.txt", "Apache-2.0.txt", "UFL-1.0.txt", "google_00.ttc"} <= {f.name for f in font}:
        sys.exit("Thieu bo google_fonts, tao bang scripts/tai_google_fonts.py")
    makensis = tim_makensis()
    meta = json.loads(chay("cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET, capture_output=True).stdout)
    so = next(p["version"] for p in meta["packages"] if p["name"] == "ifindfont")
    giay_phep = gom_giay_phep(thu_vien_trong_exe(meta))
    rust = pathlib.Path(chay("rustc", "--print", "sysroot", capture_output=True, text=True).stdout.strip())
    cargo = pathlib.Path(os.environ.get("CARGO_HOME", NHA / ".cargo"))
    # Dat bien nay thi cargo bo qua rustflags trong .cargo/config.toml, nen phai ghi lai target-cpu.
    co = ["-Ctarget-cpu=x86-64-v3", *(f"--remap-path-prefix={a}={b}" for a, b in [(GOC, "ifindfont"), (cargo, "cargo"), (rust, "rust")])]
    chay("cargo", "build", "--release", "--locked", "-p", "ifindfont",
         env=os.environ | {"CARGO_ENCODED_RUSTFLAGS": "\x1f".join(co), "CARGO_TARGET_DIR": str(GOC / "target/phat_hanh")})
    exe = GOC / "target/phat_hanh/release/ifindfont.exe"
    kiem_exe(exe)

    goi = GOC / "dist/iFindfont"
    (goi / "google_fonts").mkdir(parents=True, exist_ok=True)
    shutil.copy2(exe, goi / "iFindfont.exe")
    shutil.copy2(GOC / "LICENSE", goi / "LICENSE.txt")
    (goi / "THIRD_PARTY_LICENSES.txt").write_text(giay_phep, "utf8", newline="\n")
    shutil.copy2(rust / "share/doc/rust/COPYRIGHT-library.html", goi / "RUST_LIBRARY_COPYRIGHT.html")
    for cu in (goi / "google_fonts").glob("google_*.ttc"):
        cu.unlink()
    for f in font:
        shutil.copy2(f, goi / "google_fonts")

    ra = GOC / "dist/phat_hanh"
    ra.mkdir(parents=True, exist_ok=True)
    bo_cai = ra / f"iFindfont_{so}_cai_dat.exe"
    chay(str(makensis), "-V2", "-INPUTCHARSET", "UTF8", f"-DPHIEN_BAN={so}", f"-DNGUON={goi}", f"-DDICH={bo_cai}", str(GOC / "scripts/cai_dat.nsi"))
    with bo_cai.open("rb") as f:
        bam = hashlib.file_digest(f, "sha256").hexdigest()
    bo_cai.with_name(bo_cai.name + ".sha256").write_text(f"{bam}  {bo_cai.name}\n", "ascii", newline="\n")
    print(f"xong: {bo_cai.name} ({bo_cai.stat().st_size / 1e6:.1f} MB), exe {exe.stat().st_size / 1e6:.1f} MB\nsha256: {bam}")


if __name__ == "__main__":
    main()
