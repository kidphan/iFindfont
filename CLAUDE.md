# iFindfont

App Windows tìm tên font từ ảnh: Rust, Win32 thuần. Đọc `README.md`, `DESIGN.md`, `plans/lo_trinh.md` trước khi sửa.

Không gửi ảnh hay chữ đọc được từ ảnh ra ngoài máy. Không sửa, chép, xoá file font của người dùng. Không đưa email, đường dẫn máy cá nhân, ảnh khách vào mã và test.

## Mã nguồn

- `crates/ifindfont_core`: lõi, không biết Win32.
  - `glyph.rs`: đọc nét chữ, ảnh độ phủ mực, mô tả một chữ (`Desc`, lưới 16 x 16), chữ Việt.
  - `index.rs`: chỉ mục trên đĩa, đọc bằng ánh xạ bộ nhớ; chỉ đọc lại file thay đổi.
  - `photo.rs`: mở ảnh, tách mực khỏi nền, thu phóng, đo góc nghiêng và xoay thẳng.
  - `phrases.rs`: các câu hay gặp trên phông cưới, bảng hiệu. Muốn app nhận thêm câu thì thêm vào đây.
  - `search.rs`: so khớp hai vòng (`search`), tự đọc chữ (`read`), đọc lại dấu (`restore`), chọn giữa OCR và bản tự đọc (`decide`).
- `app/src/window.rs`: cửa sổ chính; `on_ui` đưa việc từ luồng khác về luồng giao diện. `view.rs` khung ảnh, `list.rs` danh sách (cửa sổ con), `dialog.rs` hộp Nguồn font, `capture.rs` khoanh màn hình.
- `work.rs`: luồng tìm, chỉ giữ yêu cầu mới nhất. `sources.rs`: các nguồn font và luồng đọc font. `ocr.rs`: OCR của Windows.
- `canvas.rs`, `ui.rs`, `win.rs`: lấy từ iRemoBG rồi sửa cho app này.

## Điều cần nhớ

- Windows không có OCR tiếng Việt, bản tiếng Anh đọc "Trà" thành "Trä". Vì vậy app bỏ dấu lạ, rồi thử từng dấu bằng chính font khớp nhất.
- `Desc` được đọc thẳng từ file chỉ mục: đổi bố cục hay cách tính thì phải đổi `magic` trong `index.rs`.
- Đọc font chạy trong nhóm luồng riêng (`sources::apart`), nếu dùng chung với tìm thì tìm phải chờ đọc xong.
- Khi chữ nghiêng, OCR trả khung chữ theo ảnh **đã xoay thẳng** quanh tâm, không theo ảnh gốc. Góc OCR báo hay sai với chữ ngắn, luôn qua `known_tilt` trong `ocr.rs`.
- Bộ `google_fonts` không đưa vào git, tạo bằng `scripts/tai_google_fonts.py`. Tải lại hay tải thêm thì hỏi trước. Lúc thử, chỉ chỗ khác bằng `IFINDFONT_GOOGLE`.
- Font trong bộ `google_fonts` mang tên trung tính "iFindfont 0001" vì giấy phép OFL cấm bản sửa đổi dùng tên gốc. Tên gốc ở mục mô tả (name ID 10), `index.rs` đọc từ đó. Đừng ghi lại tên gốc vào font.
- Hai font trùng nét chỉ hiện một, ưu tiên nguồn đứng trước (Windows, thư mục riêng, Google).
- Không giữ `RefCell::borrow` khi gọi hàm Win32 có gửi tin nhắn (SetFocus, DestroyWindow, SetWindowText, hộp thoại, menu): Windows gọi ngược lại ngay.
- `DrawTextW` với chuỗi rỗng làm sập app. Luôn vẽ chữ qua `Canvas::text`.
- Tắt bộ gõ cho cửa sổ và nút, trừ ô nhập chữ.
- Cảnh báo linker `.rsrc merge failure: multiple non-default manifests` không ảnh hưởng.
- Chạy từ phiên Claude thì `%LOCALAPPDATA%` là bản riêng của app Claude. Khi thử luôn đặt `IFINDFONT_HOME`.

## Phát hành

Kho công khai: `github.com/kidphan/iFindfont`. Đăng bản mới thì hỏi trước.

1. Tăng `version` trong `app/Cargo.toml`, commit.
2. `python scripts/phat_hanh.py`: dựng exe không lộ đường dẫn máy, gom giấy phép thư viện, tạo bộ cài NSIS (`scripts/cai_dat.nsi`) trong `dist/phat_hanh`.
3. `python scripts/kiem/bo_cai.py <thư mục tạm>`: cài, chạy, cài đè, gỡ. Không chạy trên máy đang dùng iFindfont.
4. Đẩy mã, gắn thẻ `v<phiên bản>`, đăng bộ cài kèm file `.sha256`.

## Kiểm tra

1. `cargo test --profile thu --workspace`
2. `python scripts/kiem/cua_so.py <thư mục tạm> [exe] [tên bài]`: mở cửa sổ thật, gửi tin nhắn thẳng vào đó.
3. Sửa phần so khớp thì đo lại độ chính xác: `scripts/thu_nghiem/tao_anh.py` và `tao_anh_cuoi.py` tạo ảnh, `examples/do_chinh_xac.rs` đo khi chữ đã đúng, test `ca_duong_di` trong `work.rs` đo cả đường đi. Số liệu cũ ở `scripts/thu_nghiem/ket_qua_loi_moi.txt`.
