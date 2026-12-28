# Lộ trình iFindfont

Trạng thái (28/12/2026): app đã chạy theo wireframe A (ảnh trái, font phải), tìm trong font Windows, các thư mục riêng và bộ Google Fonts rút gọn. **Còn lại:** thử với ảnh thật của khách, đọc tên riêng viết tay nối nét.

## Brief

- **Sản phẩm:** app Windows tìm tên font từ ảnh, chạy trên máy, không gửi ảnh đi đâu.
- **Cho ai:** người làm thiết kế, in ấn cần dựng lại chữ từ ảnh mẫu của khách (đoán).
- **Việc chính:** đưa ảnh vào, khoanh dòng chữ, thấy ngay các font giống nhất, copy tên font.
- **Khác các trang web tìm font:** tìm trong chính font của mình (UTM, SVN...), đủ chữ Việt, không cần mạng.

## Kiến trúc

- Rust (toolchain GNU), giao diện Win32 thuần, không WebView. Dùng lại `ui.rs`, `canvas.rs`, `win.rs` của iRemoBG (tên cũ TachNen). Không cần C++.
- `crates/ifindfont_core`: đọc font, lập chỉ mục, xử lý ảnh, so khớp. Không biết Win32, test được riêng.
- `app`: cửa sổ, chụp vùng màn hình, clipboard, đọc chữ bằng bộ nhận chữ có sẵn của Windows.

## Thuật toán

1. OCR của Windows tìm các dòng chữ. Tách mực khỏi nền, tách từng chữ cái và dấu của nó.
2. Vòng 1: so từng chữ với chỉ mục (lưới 16 x 16, tỉ lệ rộng cao, vị trí so với dòng), giữ 64 font.
3. Vòng 2: vẽ lại bằng chính font đó, đúng cỡ và độ nhoè của ảnh, so từng điểm ảnh, tính cả dấu. Font thiếu dấu mà chữ trong ảnh có thì bị trừ điểm.
4. OCR sai thì tự đọc chữ bằng hình chữ trong chỉ mục, rồi thử từng dấu tiếng Việt bằng font khớp nhất.
5. Chữ dính nhau (font viết tay): so cả dòng, cần biết đúng chữ. OCR không đọc được thì vẽ thử các câu quen thuộc trong `phrases.rs` bằng mọi font, câu nào khớp thì lấy; tên riêng vẫn phải gõ. OCR chỉ khoanh được một khúc mà nền trơn thì thử lại với cả ảnh.
6. Ảnh nghiêng: lấy góc của OCR rồi đo lại bằng nét mực, vì OCR hay báo nghiêng cho chữ ngắn vốn thẳng. OCR không thấy chữ thì thử vài góc, sau cùng mới tự đo.

Số liệu mới nhất ở `README.md` và `scripts/thu_nghiem/ket_qua_loi_moi.txt`.

## Nguồn font

1. Font đã cài trong Windows (hệ thống và người dùng).
2. Thư mục font riêng do người dùng chọn, nằm ngoài thư mục font của Windows: thêm được nhiều thư mục, quét cả thư mục con, không cần cài font, không sao chép hay sửa file gốc.
3. Google Fonts: 2.074 họ, 3.929 file, khoảng 2,5 GB (đếm ngày 28/12/2026). Không tải cả kho: chỉ lấy bản rút gọn chứa chữ Latin và chữ Việt. Đã tải ngày 28/12/2026: 1.605 họ, 2.852 kiểu, 60 MB tải về, 86 MB sau khi đóng gói. Họ nào cũng có kiểu thường, các kiểu đậm và nghiêng ưu tiên họ phổ biến. Nằm trong thư mục `google_fonts` cạnh exe, app tự nhận thành một nguồn.

Mỗi nguồn bật tắt riêng. Phải chọn được **chỉ tìm trong một thư mục riêng**, không lẫn font Windows và Google Fonts. Kết quả luôn ghi font đến từ nguồn nào. Thư mục không còn (rút ổ đĩa) thì báo rõ và không tính vào tổng số font.

Tải bộ Google Fonts phải hỏi trước. Chỉ gửi đi tên font và bộ chữ cố định, không bao giờ gửi chữ đọc được từ ảnh.

## Các bước

- [x] Thử thuật toán trên font thật.
- [x] Duyệt brief.
- [x] Vẽ 3 wireframe.
- [x] Chọn wireframe A.
- [x] Lõi: đọc font, chỉ mục trên đĩa, chỉ đọc lại file thay đổi, test.
- [x] Lõi: tách chữ, so khớp hai vòng, tự đọc chữ và dấu, đo độ chính xác.
- [x] Cửa sổ: kéo thả, dán, chụp vùng màn hình, khoanh chữ, sửa chữ.
- [x] Nguồn font: thư mục riêng, bật tắt, lọc theo từng thư mục.
- [x] Đo RAM, thời gian mở, đóng gói, README.
- [x] Bộ Google Fonts rút gọn, nút tải font đầy đủ cho kết quả từ nguồn này.
- [x] Thử với ảnh trang trí đám cưới: tự xoay ảnh nghiêng, nhận câu quen thuộc viết tay nối nét.
- [ ] Đọc tên riêng viết tay nối nét.
- [ ] Thử với ảnh thật của khách (đã biết trước tên font), font mã VNI và TCVN3, màn hình tỉ lệ 125% và 150%, Windows 10.

## Giới hạn dự kiến

Chữ uốn cong, chữ méo phối cảnh, chữ có hiệu ứng nặng hoặc nằm trên nền ảnh rối sẽ kém chính xác. Font đã bị vẽ sửa lại nét chỉ ra được font gần giống.
