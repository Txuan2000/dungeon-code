# Kế hoạch các giai đoạn còn lại - dng-code

## Tổng kết trạng thái hiện tại

| Giai đoạn | Nội dung | Trạng thái |
|---------|----------|-----------|
| M4 | Workbench (split management), Explorer (file browsing) | ✅ Hoàn thành |
| M5 | Extension API (commands, views, keybindings), Terminal (PTY), Prompt-cache, Auto-update foundation | ✅ Hoàn thành |
| M6 | Full auto-update (check/download/apply), Packaging (Inno Setup/NSIS/AppImage), Documentation, CI/CD | ✅ Hoàn thành |

**Vấn đề chặn chính**: `crates/app/src/application.rs` vẫn là stub — `Application::run()` chỉ trả về `Ok(())`, chưa khởi tạo giao diện egui. Vì vậy `dng-code.exe` chạy thoát ngay, không hiện cửa sổ.

---

## Giai đoạn 7: GUI Foundation (egui application)

**Mục tiêu**: Ứng dụng có cửa sổ egui hiển thị, có thể mở và đóng.

### Công việc chi tiết:
1. Triển khai `Application::run()` trong `crates/app/src/application.rs`:
   - Tạo egui context và event loop
   - Tạo cửa sổ chính với title bar
   - Vòng lặp render egui
2. Tạo `MainWindow` struct quản lý trạng thái ứng dụng
3. Tích hợp `Workbench` vào egui render loop
4. Xử lý sự kiện phím (keyboard events) qua egui input

### Kiểm tra:
- `cargo run -p dng-app` mở cửa sổ egui trống
- Có thể đóng cửa sổ bằng nút X hoặc phím

---

## Giai đoạn 8: Workbench & Layout

**Mục tiêu**: Giao diện chia layout (sidebar, editor area, status bar, panel).

### Công việc chi tiết:
1. Hoàn thiện `Workbench` trong `crates/app/src/workbench.rs`:
   - Layout chia vùng: sidebar trái, editor trung tâm, panel dưới
   - Split view quản lý nhiều editor tab
2. Tạo `Sidebar` với tree view (file explorer)
3. Tạo `StatusBar` hiển thị thông tin file, dòng, cột
4. Tạo `Panel` vùng dưới cho terminal, search output, problems
5. Tích hợp keybindings vào workbench

### Kiểm tra:
- Cửa sổ hiển thị sidebar + editor area + status bar
- Có thể thay đổi kích thước split view
- Status bar cập nhật khi mở file

---

## Giai đoạn 9: Editor Core

**Mục tiêu**: Có thể mở, chỉnh sửa, lưu file văn bản.

### Công việc chi tiết:
1. Triển khai `Editor` trong `crates/app/src/editor.rs`:
   - Text buffer (rope-based hoặc gap buffer)
   - Render văn bản với egui
   - Conotr chuột, nháy chuột, chọn văn bản
   - Cuộn văn bản (scroll)
2. Tích hợp syntax highlighting từ `dng-syntax`
3. Xử lý clipboard (copy/cut/paste)
4. Undo/redo cơ bản
5. Tìm kiếm trong editor (find/replace)

### Kiểm tra:
- Mở file văn bản, hiển thị nội dung
- Chỉnh sửa văn bản, lưu file
- Syntax highlighting hiển thị màu
- Undo/redo hoạt động

---

## Giai đoạn 10: File Explorer & Search

**Mục tiêu**: Duyệt thư mục, mở file, tìm kiếm văn bản.

### Công việc chi tiết:
1. Hoàn thiện `FileExplorer` trong `crates/app/src/explorer.rs`:
   - Hiển thị cấu trúc thư mục từ ổ đĩa
   - Click file để mở trong editor
   - Tạo/mở/xóa file, thư mục
2. Tích hợp `dng-files` cho thao tác tệp tin
3. Tích hợp `dng-search` cho tìm kiếm văn bản trong dự án
4. Hiển thị kết quả tìm kiếm trong panel dưới

### Kiểm tra:
- Mở thư mục dự án, hiển thị cây tệp
- Click file để mở editor
- Tìm kiếm văn bản, hiển thị kết quả

---

## Giai đoạn 11: Extension Runtime (Wasm)

**Mục tiêu**: Chạy extension .wasm trong wasmtime host.

### Công việc chi tiết:
1. Hoàn thiện `ExtensionHost` trong `crates/extension_api/src/extension_host.rs`:
   - Tải module .wasm qua wasmtime
   - Giao tiếp qua WIT component model
2. Triển khai `WasmHost` trong `crates/exthost/src/wasm_host.rs`:
   - Cung cấp API host cho extension (commands, keybindings, views, settings)
   - Quản lý vòng đời extension (load, unload, enable, disable)
3. Tích hợp extension registry vào workbench
4. Tạo Extensions view (cài đặt, gỡ, bật/tắt extension)

### Kiểm tra:
- Tải extension .wasm đơn giản
- Gọi command từ extension
- Bật/tắt extension không làm crash app

---

## Giai đoạn 12: Settings & Configuration

**Mục tiêu**: Quản lý cài đặt người dùng.

### Công việc chi tiết:
1. Hoàn thiện `Settings` trong `crates/app/src/settings.rs`:
   - Đọc/ghi settings.json
   - Schema validation từ `dng-config`
   - Default values
2. Tạo Settings UI (trang cài đặt trong workbench)
3. Tích hợp keybindings tùy chỉnh
4. Tích hợp theme (light/dark)

### Kiểm tra:
- Thay đổi cài đặt, lưu vào settings.json
- Áp dụng theme mà không cần restart
- Keybindings tùy chỉnh hoạt động

---

## Giai đoạn 13: Terminal Panel

**Mục tiêu**: Terminal tích hợp trong editor.

### Công việc chi tiết:
1. Hoàn thiện `Terminal` trong `crates/app/src/terminal.rs`:
   - Tạo PTY process (shell)
   - Render đầu ra terminal trong egui
   - Gửi输入 vào terminal
2. Tích hợp terminal vào workbench panel
3. Nhiều terminal tab

### Kiểm tra:
- Mở terminal panel, chạy lệnh shell
- Hiển thị đầu ra lệnh
- Gõ lệnh vào terminal

---

## Giai đoạn 14: Beta Release (dùng được thực sự)

**Mục tiêu**: Phiên bản beta có thể dùng cho phát triển cơ bản.

### Công việc chi tiết:
1. Sửa tất cả lỗi từ các giai đoạn trước
2. Tối ưu hiệu năng (render, startup time)
3. Thêm icon ứng dụng
4. Build binary release cho Windows, Linux
5. Tạo GitHub release với binary assets
6. Cập nhật documentation hướng dẫn cài đặt

### Kiểm tra:
- `dng-code.exe` mở cửa sổ egui đầy đủ
- Mở file, chỉnh sửa, lưu
- Cài đặt extension đơn giản
- Build và phân phối binary

---

## Quy trình làm việc cho từng giai đoạn

1. **Plan**: Tạo plan chi tiết (giống file này)
2. **Review plan**: Xem xét plan, điều chỉnh nếu cần
3. **Implement code**: Viết code theo plan
4. **Review code**: Kiểm tra code, sửa lỗi logic
5. **Verify code**: `cargo check --workspace`, chạy thử
6. **Fix**: Sửa lỗi nếu có, quay lại bước 4
7. **Commit & Push**: Commit và push lên GitHub
8. **Kết thúc giai đoạn**

---

## Ước lượng thời gian

| Giai đoạn | Ước lượng |
|-----------|-----------|
| G7: GUI Foundation | 1-2 tuần |
| G8: Workbench & Layout | 1-2 tuần |
| G9: Editor Core | 2-3 tuần |
| G10: File Explorer & Search | 1-2 tuần |
| G11: Extension Runtime | 2-3 tuần |
| G12: Settings & Configuration | 1 tuần |
| G13: Terminal Panel | 1-2 tuần |
| G14: Beta Release | 1-2 tuần |

**Tổng cộng**: 10-17 tuần (khoảng 2-4 tháng)