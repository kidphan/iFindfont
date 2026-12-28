# iFindfont

App Windows tìm tên font từ ảnh. Thả ảnh có chữ vào, app liệt kê các font giống nhất kèm chữ mẫu và nơi chứa font. Viết bằng Rust, giao diện gọi thẳng Win32. Mọi thứ chạy trên máy: không cần mạng, ảnh và chữ trong ảnh không rời khỏi máy. Chỉ khi bấm **Tải font**, app mới mở trang Google Fonts của đúng font đó trong trình duyệt.

## Tải về

Vào [trang phát hành](https://github.com/kidphan/iFindfont/releases/latest), tải file `iFindfont_..._cai_dat.exe`, mở lên, bấm **Cài đặt**. Không cần quyền quản trị. Bộ cài đã gồm dữ liệu Google Fonts.

File cài chưa ký số nên Windows có thể cảnh báo ở lần mở đầu: bấm **More info**, rồi **Run anyway**.

Cần Windows 10 hoặc 11 bản 64 bit và CPU có AVX2 (Intel Core từ thế hệ 4, AMD Ryzen). Mới chạy thử trên một máy Windows 11.

## Dùng

1. Đưa ảnh vào: **Chụp màn hình** rồi khoanh dòng chữ, **Mở ảnh**, **Dán**, hoặc thả file vào cửa sổ. Đọc được JPG, PNG, WebP, BMP, TIFF.
2. App tự khoanh các dòng chữ và tìm theo dòng to nhất. Bấm dòng khác để đổi, hoặc kéo chuột khoanh sát một dòng. Ảnh chụp nghiêng thì app tự xoay thẳng.
3. Xem ô **Chữ trong ảnh**. Chữ sai thì sửa lại, app tìm lại ngay. Chữ viết tay nối nét thì app chỉ tự nhận được các câu quen thuộc như "Lễ Thành Hôn", "Trăm Năm Hạnh Phúc", "Save the Date"; tên riêng thường phải tự gõ.
4. Bấm **Copy tên** để dán vào Corel, Photoshop, Word. Font nằm trong thư mục riêng thì có thêm nút **Cài vào Windows**, font của Google thì có nút **Tải font**.

| Phím | Việc |
| --- | --- |
| `Ctrl+O` / `Ctrl+V` | Mở ảnh / dán ảnh |
| Mũi tên lên xuống | Chọn font khác |
| `Enter` / `Ctrl+C` | Copy tên font đang chọn |
| `Esc` | Huỷ khoanh, tắt thông báo |

## Nguồn font

Bấm **Nguồn font** để bật tắt từng nguồn:

- **Font Windows:** font đã cài cho cả máy và cho riêng tài khoản này.
- **Thư mục riêng:** thêm bao nhiêu thư mục cũng được, tính cả thư mục con. Không cần cài font. App chỉ đọc, không sửa hay chép file gốc. Thả thư mục vào cửa sổ cũng thêm được.
- **Google Fonts:** 1.605 họ font, 2.852 kiểu chữ, tìm được cả khi chưa cài. Dữ liệu đi kèm bộ cài, chỉ là bản rút gọn để so nét; muốn dùng thì bấm **Tải font** để lấy bản đầy đủ.

Hàng nút trên danh sách để chỉ tìm trong một nguồn, hoặc trong đúng một thư mục riêng.

## Độ chính xác

Đo trên ảnh tự tạo, tìm trong 3.699 kiểu chữ (848 font Windows của một máy và 2.851 của Google Fonts). Con số là tỷ lệ ảnh có font đúng đứng đầu danh sách. Font có các chữ trong ảnh giống hệt nhau thì tính là đúng.

| Ảnh | Không gõ gì | Đã gõ đúng chữ |
| --- | --- | --- |
| Nét (chữ hoa cao khoảng 64 px), 120 ảnh | 92% | 98% |
| Vừa (40 px, JPEG 70), 120 ảnh | 88% | 96% |
| Xấu (24 px, nhoè, JPEG 45, hơi nghiêng), 120 ảnh | 68% | 78% |
| Trang trí đám cưới, 60 họ font, đa số viết tay, 237 ảnh | 84% | 94% |

Trong ảnh đám cưới, câu quen thuộc đúng 90%, tên riêng như "Minh Anh & Thu Hà" chỉ 65% nếu không gõ. Các câu trong bộ đo đều nằm trong danh sách câu app biết sẵn, nên câu lạ viết tay nối nét sẽ gần với mức 65% hơn. Ảnh cưới chụp nghiêng 4 đến 14 độ: 62% (60 ảnh).

**Chưa có số liệu cho ảnh chụp thật.** Đã mở thử 14 ảnh thiệp và bảng cưới thật: chữ in rõ thì đọc được, kể cả nghiêng. Chữ viết phấn, chữ quá nhỏ, chữ dập nổi thì phải tự gõ hoặc không ra font.

Kém chính xác với chữ uốn cong, méo phối cảnh, có hiệu ứng nặng hoặc nằm trên nền rối.

## Tốc độ

Trên i5-12400F với 3.699 kiểu chữ: mở lần đầu đọc hết font mất khoảng 1,6 giây. Tìm chữ in thường mất khoảng 0,1 giây, chữ viết tay nối nét khoảng 0,8 giây, ca khó nhất đo được 2,6 giây. App dùng khoảng 20 MB RAM, lúc đang tìm lên tới 75 MB với ảnh nhỏ và khoảng 250 MB với ảnh lớn.

## Dữ liệu của app

Nằm ở `%LOCALAPPDATA%\iFindfont`: `cai_dat.txt` là danh sách nguồn, `chi_muc` là bản tóm tắt hình dáng chữ của các font (khoảng 10 KB mỗi kiểu chữ). Xoá đi thì app tự tạo lại chỉ mục. Gỡ app thì thư mục này cũng được dọn, font và ảnh của bạn giữ nguyên.

## Dựng từ mã nguồn

Cần Rust bản `stable-x86_64-pc-windows-gnu` và MinGW-w64.

```powershell
cargo test --profile thu --workspace
```

Bộ Google Fonts không nằm trong kho mã. Tạo bằng Python (tải khoảng 60 MB từ máy chủ Google, ra thư mục `google_fonts` khoảng 86 MB). Bỏ qua bước này thì app chỉ thiếu nguồn Google Fonts:

```powershell
pip install fonttools brotli
```

```powershell
python scripts\tai_google_fonts.py
```

Dựng bản phát hành (cần thêm [NSIS 3](https://nsis.sourceforge.io)). Lệnh này tạo `dist\iFindfont`, chép cả thư mục đi đâu cũng chạy được, và bộ cài trong `dist\phat_hanh`:

```powershell
python scripts\phat_hanh.py
```

## Giấy phép

Mã nguồn theo [giấy phép MIT](LICENSE). Mỗi font trong bộ Google Fonts rút gọn giữ giấy phép của tác giả (OFL 1.1, Apache 2.0 hoặc Ubuntu Font Licence), liệt kê trong `google_fonts\GIAY_PHEP.txt` của bản cài; văn bản đầy đủ ở [docs/giay_phep_font](docs/giay_phep_font). iFindfont không phải sản phẩm của Google.
