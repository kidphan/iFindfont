# DESIGN

- **Phong cách:** flat, chỉ nền sáng. Bóng chỉ dùng cho lớp nổi. Cùng họ với SnapBoard và iRemoBG.
- **Màu nhấn:** Chàm `#4f46e5`. Mọi màu nằm trong `ui::color` (`app/src/ui.rs`). Xanh lá chỉ dùng cho mức giống từ 90%.
- **Font:** Segoe UI Variable, có sẵn trên Windows, đủ dấu tiếng Việt.
- **Bố cục:** phương án A đã chọn (`plans/wireframe/wireframe.html`): ảnh và ô chữ bên trái 400 điểm (304 khi cửa sổ hẹp), danh sách font bên phải.
- **Danh sách:** chữ mẫu là nhân vật chính, vẽ đúng dòng chữ trong ảnh bằng từng font. Nút chỉ hiện ở dòng đang chọn.
- **Khung trên ảnh:** nét đứt là dòng chữ bấm được, nét liền màu nhấn là dòng đang tìm.
- **Logo:** chữ F, sinh từ `scripts/tao_icon.py`.
