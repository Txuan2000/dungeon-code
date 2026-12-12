# Đánh giá UI hiện tại & Kế hoạch 36 việc nhỏ sửa lại giao diện `dng-code` (Liquid Glass)

Tài liệu này tổng hợp kết quả rà soát (review) mã nguồn giao diện hiện tại của `dng-code` (`crates/app/src/`) đối chiếu với `docs/ui_liquid_glass.md`, và chia nhỏ toàn bộ công việc thành **36 việc (Task T01–T36)**.

**Nguyên tắc chia việc**: Mỗi Task chỉ chạm **1–3 file**, phạm vi gọn, **hoàn thành trọn vẹn (code + `cargo check` + `cargo test`) trong đúng 1 phiên chat ngắn**, và có **Yêu cầu bắt buộc đạt được** rõ ràng để bàn giao cho người khác làm.

---

## Phần 1: Tóm tắt Review UI hiện tại

1. **Build nền tảng**: `cargo check -p dng-app` và `cargo test -p dng-app --no-run` hiện exit `0`, nhưng còn **16 warnings**, tồn tại file rác `crates/app/src/.rs` (0 byte) và `crates/app/src/editor_grid.rs` chưa được khai báo trong `lib.rs`.
2. **Chưa đạt chuẩn Liquid Glass**: `application.rs` mới copy một số màu cứng; chưa có phân tầng kính mờ (`80%–92% alpha`), chưa có `1px` specular inner rim, chưa có ambient backdrop, chưa có soft drop shadow cho popup/modal, chưa có custom title bar + traffic lights, chưa có animation (`120–180ms`), và `crates/app/src/theme.rs` chưa được sử dụng.
3. **Các lỗi chức năng nghiêm trọng**:
   - **Bottom Panel không thể mở**: `Workbench::new()` đặt `panel_visible: false` nhưng không có nút mở hay phím tắt gọi `toggle_panel()`.
   - **Explorer không mở được thư mục con**: `Explorer::scan_dir` để `children: Vec::new()` và `toggle_expand` không nạp thư mục con; thiếu `ScrollArea::vertical()` và highlight file đang mở.
   - **Editor cướp focus liên tục**: `application.rs:383` gán `self.editor.has_focus = true` mỗi frame làm không gõ được vào Search, Settings, Terminal hay Extension path.
   - **Đa tab, Cursor & Undo/Redo bị gãy**: `MainWindow` chỉ có 1 `Editor` dùng chung; click tab không chuyển tab; `Editor::ui` tạo lại `RopeBuffer` làm mất undo/redo và Status Bar luôn kẹt `Ln 1, Col 1`.
   - **Tab Bar & Status Bar sai bố cục**: đều thiếu `ui.horizontal(...)` dẫn đến xếp dọc/lệch hàng.
   - **`liquid_button` che chữ khi hover**: vẽ đè hình chữ nhật đặc lên nút sau khi `ui.button` đã vẽ chữ.
   - **Bottom Panel lặp UI & các panel con chưa hoàn chỉnh**: Search + Extensions bị render cứng phía trên thanh tab; Settings lưu mọi giá trị thành `String` và duyệt `HashMap` gây nhảy dòng; Menu `File/Edit/View/Help` và `Ctrl+S/O/F/C/V/X` đang là `TODO`; Terminal dùng `"sh -i"` và PTY `read`/`write` đang stub.

---

## Phần 2: Chuẩn Liquid Glass bắt buộc áp dụng

- **Lớp 0 (Backdrop)**: Nền cửa sổ `#1C1C1E` (Dark) / `#ECEEF2` (Light) có ambient glow rất nhẹ (3–5%) để làm nổi độ xuyên thấu của các lớp kính phía trên.
- **Lớp 1 (Frosted Chrome)**: Title Bar (`80%` alpha), Activity Bar / Sidebar / Bottom Panel (`85%` alpha), Status Bar (`88%` alpha) bằng `Color32::from_rgba_premultiplied`, kèm top sheen và `1px` specular inner rim.
- **Lớp 2 (Floating Overlays)**: Dropdown Menu, Context Menu, Find Bar, Quick Open, Command Palette, Confirm Modal (`90–92%` alpha, bo `10–12px`, specular `1px` border, soft drop shadow `18–24px`, scrim tối mờ phía sau modal).
- **Lớp 3 (Controls)**: Nút/Input bo `6–8px`, Pill Tab bo `8px`, active item tint `--accent` (`#0A84FF`) @ `15–22%` + viền specular hoặc thanh chỉ báo `2px`; animation mượt qua `ctx.animate_*` (`120–180ms`).
- **Ràng buộc kỹ thuật**: Giữ `#![forbid(unsafe_code)]` ở `crates/app/src/lib.rs`, không phát sinh compiler warnings mới.

---

## Phần 3: Danh sách 36 công việc (Mỗi việc = 1 phiên chat ngắn)

### Giai đoạn 1 — Dọn nền, Theme & Liquid Glass Primitives (T01–T06)

#### T01: Xóa file rác & dọn sạch 16 compiler warnings
- **Phạm vi**: `crates/app/src/.rs`, `crates/app/src/editor.rs`, `explorer.rs`, `terminal.rs`, `application.rs`.
- **Việc cần làm**: Xóa `crates/app/src/.rs`, bổ sung `///` doc comments cho `EditorGrid` và `terminal`, dọn biến `mut` thừa và unused code warnings.
- **Yêu cầu bắt buộc**:
  - [ ] `crates/app/src/.rs` bị xóa hoàn toàn.
  - [ ] `cargo check -p dng-app` và `cargo test -p dng-app` ra **0 errors, 0 warnings**, pass 100% test.

#### T02: Thiết kế `LiquidGlassTokens` & Theme Dark/Light trong `theme.rs`
- **Phạm vi**: `crates/app/src/theme.rs`.
- **Việc cần làm**: Thêm `LiquidGlassTokens` (đủ màu canvas, alpha premultiplied 80/85/88/92%, specular rim, sheen, shadow, radius `6/8/10/12`, accent `#0A84FF`), hoàn thiện `Theme::dark()` và `Theme::light()`, thêm `Theme::apply_to_egui(&self, ctx)` (bao gồm scrollbar `10px`, thumb radius `6px`, text sizes).
- **Yêu cầu bắt buộc**:
  - [ ] `ThemeRegistry::default()` có đủ 2 theme Liquid Glass Dark & Light (UI tokens + syntax `TokenType`).
  - [ ] `apply_to_egui` đổi giao diện egui tức thì không cần restart.
  - [ ] Có unit test kiểm tra 2 theme hợp lệ và `set_active`.

#### T03: Thay thế màu hardcode trong `application.rs` bằng `ThemeRegistry` & vẽ Ambient Backdrop
- **Phạm vi**: `crates/app/src/application.rs`, `crates/app/src/theme.rs`.
- **Việc cần làm**: Gắn `ThemeRegistry` vào `MainWindow`, xóa toàn bộ `const ACCENT`, `WINDOW_BG`, ... rời rạc trong `application.rs`, vẽ nền ambient glow rất nhẹ phủ viewport.
- **Yêu cầu bắt buộc**:
  - [ ] Không còn hằng số màu UI chrome hardcode trong `application.rs`.
  - [ ] Nền cửa sổ có độ sâu nhẹ, không làm giảm độ dễ đọc chữ code.
  - [ ] `cargo check -p dng-app` 0 warnings.

#### T04: Tạo Liquid Glass Surface & Control Widgets (`ui_kit.rs`)
- **Phạm vi**: `crates/app/src/ui_kit.rs` (mới), `crates/app/src/lib.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Tạo `paint_glass_surface`, `glass_button`, `glass_primary_button`, `glass_icon_button`, `glass_pill_tab`, `glass_text_edit` với hover/focus transition `~120ms` qua `ctx.animate_bool`, xóa `liquid_button` bị lỗi vẽ đè chữ và `liquid_text_edit` cũ.
- **Yêu cầu bắt buộc**:
  - [ ] Mọi nút hiển thị rõ 100% chữ/icon khi hover và pressed (không bị che mất chữ).
  - [ ] `glass_text_edit` không vẽ viền kép, có `hint_text` và focus halo `border_focus`.
  - [ ] Không còn mutate `ui.style_mut()` lặp lại rải rác trong `application.rs`.

#### T05: Tạo bộ Vector Icons sắc nét (`GlassIcon`) thay thế emoji thô
- **Phạm vi**: `crates/app/src/ui_kit.rs` (hoặc `icons.rs`), `crates/app/src/lib.rs`.
- **Việc cần làm**: Dùng `egui::Painter` vẽ các icon tối giản nét mảnh: `Folder`, `FolderOpen`, `File` (kèm badge đuôi file), `ChevronRight`, `ChevronDown`, `Search`, `Extensions`, `Terminal`, `Settings`, `SplitRight`, `SplitDown`, `Close`, `Refresh`, `Plus`, `Trash`, `SidebarToggle`, `PanelToggle`.
- **Yêu cầu bắt buộc**:
  - [ ] Mọi icon hiển thị nét mảnh cân đối theo `color` truyền vào, không phụ thuộc font emoji hệ điều hành.
  - [ ] Có helper `draw_icon(painter, rect, icon, color)` dùng chung cho Sidebar, TitleBar, Activity Bar, Tab Bar.

#### T06: Tách `AppAction` & làm gọn `MainWindow` điều phối trong `application.rs`
- **Phạm vi**: `crates/app/src/application.rs`, `crates/app/src/workbench.rs`.
- **Việc cần làm**: Thêm `SidebarView { Explorer, Search, Extensions }` và `BottomPanelTab { Search, Terminal, Problems, Output, Settings }` vào `Workbench`; định nghĩa `enum AppAction` và xử lý tập trung cuối frame.
- **Yêu cầu bắt buộc**:
  - [ ] `Workbench` lưu được `SidebarView` và `BottomPanelTab` đang chọn kèm unit test.
  - [ ] `MainWindow` điều phối qua `Vec<AppAction>`, hết xung đột borrow khi render các panel.

---

### Giai đoạn 2 — Workbench Chrome: Title Bar, Menu, Status Bar & Activity Bar (T07–T11)

#### T07: Custom Liquid Glass Title Bar & Traffic-Light Controls (`title_bar.rs`)
- **Phạm vi**: `crates/app/src/title_bar.rs`, `crates/app/src/lib.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Bật `with_decorations(false)` + `with_transparent(true)` (có fallback an toàn), vẽ Title Bar kính mờ 80% alpha cao `32px`, cụm Traffic Lights (`#FF5F57`, `#FEBC2E`, `#28C840`, hiện glyph `×`/`−`/`⤢` khi hover), kéo cửa sổ (`StartDrag`), double-click Maximize/Restore và resize cạnh cửa sổ (`BeginResize`).
- **Yêu cầu bắt buộc**:
  - [ ] Đóng / Thu nhỏ / Phóng to-khôi phục hoạt động thật trên Windows.
  - [ ] Kéo Title Bar di chuyển được cửa sổ; kéo mép cửa sổ resize được.
  - [ ] Có viền kính `1px` tách Title Bar với vùng nội dung bên dưới.

#### T08: Triển khai Floating Glass Dropdown Menu (`menus.rs`)
- **Phạm vi**: `crates/app/src/menus.rs`, `crates/app/src/lib.rs`, `crates/app/src/title_bar.rs`.
- **Việc cần làm**: Xây dựng 4 dropdown `File / Edit / View / Help` gắn vào Title Bar với popup kính nổi (92% alpha, bo `10px`, specular `1px`, shadow `20px`), hiển thị shortcut hint bên phải và phát `AppAction` cho mọi item (kèm `About` modal & `Check for Updates`).
- **Yêu cầu bắt buộc**:
  - [ ] Không còn `// TODO: Open dropdown menu`.
  - [ ] 100% item trong 4 menu đều có hành động tương ứng (hoặc phát đúng `AppAction`).

#### T09: Sửa `StatusBar` thành thanh ngang kính mờ tương tác (`status_bar.rs`)
- **Phạm vi**: `crates/app/src/status_bar.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Bọc `StatusBar::ui` trong `ui.horizontal(...)`, bỏ `ui.separator()` đầu dòng, nền `88%` alpha cao `24px`, chia nhóm trái (nút toggle Sidebar, tên workspace, nút toggle Bottom Panel, badge Problems) và phải (`Mode`, `Ln X, Col Y`, `Language` tự detect từ đuôi file, `UTF-8`, `Spaces: N`).
- **Yêu cầu bắt buộc**:
  - [ ] Tất cả mục nằm trên **1 hàng ngang duy nhất**, không tràn hay xếp dọc.
  - [ ] Bấm nút trên Status Bar bật/tắt được Bottom Panel và Sidebar ngay lập tức.
  - [ ] `Language` tự đổi khi mở `.rs`, `.ts`, `.json`, `.md`.

#### T10: Thêm Glass Activity Bar bên trái (`workbench.rs`, `application.rs`)
- **Phạm vi**: `crates/app/src/workbench.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Thêm `SidePanel::left("activity_bar")` rộng `48px` (kính mờ 85%, specular border phải) chứa `Explorer`, `Search`, `Extensions` và nút `Settings` ở đáy; vẽ vạch `3px` màu `accent` bên trái icon active (animation `150ms`), bấm lại icon active để thu gọn/mở Sidebar.
- **Yêu cầu bắt buộc**:
  - [ ] Activity Bar luôn hiển thị, có tooltip cho mọi nút.
  - [ ] Chuyển qua lại 3 view Sidebar mượt mà; bấm lại icon đang mở sẽ ẩn/hiện Sidebar.

#### T11: Bật Resize Panel, Animation đóng/mở & Phím tắt Workbench (`layout.rs`, `keybindings.rs`)
- **Phạm vi**: `crates/app/src/layout.rs`, `crates/app/src/keybindings.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Đặt Sidebar & Bottom Panel `resizable(true)` có `min`/`max`, animation `~180ms` khi ẩn/hiện, tách phím tắt Workbench (`Ctrl+B`, `Ctrl+J` / ``Ctrl+` ``, `Ctrl+W`, `Ctrl+Tab`, `Ctrl+P`, `Ctrl+Shift+P`) chạy độc lập với `editor.has_focus`.
- **Yêu cầu bắt buộc**:
  - [ ] Kéo chỉnh được độ rộng Sidebar (`180..480`) và chiều cao Bottom Panel (`120..500`).
  - [ ] `Ctrl+B` và `Ctrl+J`/``Ctrl+` `` hoạt động kể cả khi chưa mở file hoặc đang focus ở Terminal/Search.

---

### Giai đoạn 3 — Sidebar: Explorer & Extensions View (T12–T16)

#### T12: Sửa bug lazy-load thư mục con & sắp xếp trong `Explorer` (`explorer.rs`)
- **Phạm vi**: `crates/app/src/explorer.rs`.
- **Việc cần làm**: Thêm `loaded: bool` cho `ExplorerNode`, lazy-load `scan_dir(&path)` khi `toggle_expand` mở folder lần đầu, sort **folder trước file** rồi alphabet không phân biệt hoa/thường, giữ `expanded_paths` khi `refresh()`, thêm `collapse_all()` và `set_root()`.
- **Yêu cầu bắt buộc**:
  - [ ] Mở bất kỳ folder nào đều hiện đầy đủ file/folder con.
  - [ ] `refresh()` giữ nguyên các folder đang mở.
  - [ ] Tối thiểu 3 unit test dùng `tempfile` pass.

#### T13: Thiết kế lại UI Explorer (ScrollArea, Vector Icons, Active Accent Bar)
- **Phạm vi**: `crates/app/src/explorer.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Header Explorer gọn (`EXPLORER`, tên root cắt ellipsis + tooltip, cụm icon `New File`, `New Folder`, `Refresh`, `Collapse All`, `Open Folder`), bọc cây trong `ScrollArea::vertical()`, dùng `GlassIcon` thay emoji `📄`, active file có nền `accent` @ `15%` + vạch `2px` màu `#0A84FF` bên trái.
- **Yêu cầu bắt buộc**:
  - [ ] Cây thư mục dài cuộn mượt trong Sidebar, không tràn header.
  - [ ] File đang mở được highlight đúng chuẩn Liquid Glass với thanh `2px` bên trái.

#### T14: Explorer — Thêm Context Menu & Tạo mới File / Folder (`explorer.rs`, `application.rs`)
- **Phạm vi**: `crates/app/src/explorer.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Thêm context menu chuột phải kiểu Floating Glass trên node và nút trên header để tạo `New File` / `New Folder` (inline input dùng `glass_text_edit`), ghi xuống đĩa an toàn, refresh tree và tự mở file mới tạo vào Editor.
- **Yêu cầu bắt buộc**:
  - [x] Tạo file/folder ngay trong thư mục gốc hoặc thư mục con được chọn.
  - [x] Báo lỗi nhẹ trên UI (không panic) nếu tên rỗng, sai ký tự hoặc đã tồn tại.

#### T15: Explorer — Thêm Rename, Copy Path & Delete với Glass Confirm Modal
- **Phạm vi**: `crates/app/src/explorer.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Hỗ trợ `Rename` (cập nhật đồng bộ đĩa + tree + tab đang mở), `Copy Path` (vào clipboard), và `Delete` luôn mở **Floating Glass Confirm Modal** (scrim + card bo `12px` + nút `Delete`/`Cancel`), đóng tab tương ứng nếu file đang mở bị xóa.
- **Yêu cầu bắt buộc**:
  - [x] Đổi tên cập nhật cả tab title/path nếu file đang mở.
  - [x] Xóa luôn qua modal xác nhận, bấm `Cancel` không xóa gì trên đĩa.

#### T16: Tách riêng Extensions View dạng Glass Cards
- **Phạm vi**: `crates/app/src/application.rs` (hoặc `extensions_view.rs`), `crates/app/src/lib.rs`.
- **Việc cần làm**: Hiển thị khi `SidebarView::Extensions` active; form nhập tên (mặc định từ tên file, không hardcode `"ext"`) + đường dẫn `.wasm` + nút `Load`; danh sách extension dạng **Glass Card** bo `8px` hiện tên, ID, số `commands/views/keybindings` và thông báo đúng màu `SUCCESS`/`ERROR`.
- **Yêu cầu bắt buộc**:
  - [x] Explorer không còn dính phần Extensions ở cuối.
  - [x] Load nhiều `.wasm` không bị ghi đè chung tên `"ext"`.

---

### Giai đoạn 4 — Tab Bar, Multi-Buffer, Welcome & Split Panes (T17–T21)

#### T17: Sửa Tab Bar nằm ngang dạng Glass Pills & chuyển Tab (`workbench.rs`, `application.rs`)
- **Phạm vi**: `crates/app/src/workbench.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Thêm `Workbench::set_active_tab(index)`, render tab bar trong `ScrollArea::horizontal()` + `ui.horizontal(...)` cao `36px`, mỗi tab là 1 `glass_pill_tab` bo `8px` kèm icon file, `●` nếu `modified`, nút `×`, tooltip full path và middle-click để đóng.
- **Yêu cầu bắt buộc**:
  - [x] Mở >= 8 tab cùng lúc vẫn nằm **trên 1 hàng ngang**, cuộn ngang mượt.
  - [x] Click chuyển tab và click `×` đóng đúng tab hoạt động chính xác kèm unit test.

#### T18: Tách Buffer / Editor state độc lập cho từng Tab
- **Phạm vi**: `crates/app/src/workbench.rs`, `crates/app/src/editor.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Gắn mỗi tab một `Editor` state riêng (`RopeBuffer`, `cursor`, `selection_start`, `undo/redo`, `saved_text`), mở lại file đã có tab chỉ switch tab mà không đọc đè từ đĩa.
- **Yêu cầu bắt buộc**:
  - [x] Sửa file A -> chuyển file B -> quay lại file A: còn nguyên nội dung chưa lưu, vị trí con trỏ và undo/redo stack.
  - [x] Đóng tab cuối cùng trả về màn hình trống, không sót chữ cũ.

#### T19: Theo dõi `modified` & Glass Confirm Modal khi đóng tab chưa lưu
- **Phạm vi**: `crates/app/src/workbench.rs`, `crates/app/src/editor.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Tự cập nhật `tab.modified` theo diff với `saved_text` (undo hết về gốc thì tự tắt `●`), đóng tab `modified` hoặc đóng app hiện Floating Glass Modal `Save / Don't Save / Cancel`.
- **Yêu cầu bắt buộc**:
  - [x] Dấu `●` bật/tắt tự động chính xác khi gõ, Save, hoặc Undo về gốc.
  - [x] Modal xác nhận hoạt động đủ 3 nhánh `Save`, `Don't Save`, `Cancel`.

#### T20: Xây dựng Welcome Screen kiểu Liquid Glass (`welcome.rs`)
- **Phạm vi**: `crates/app/src/welcome.rs`, `crates/app/src/lib.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Thay màn hình `"No file open"` bị lệch bằng Welcome Screen căn giữa 2 trục gồm tên + version `dng-code`, Glass Card hành động nhanh (`New File`, `Open File`, `Open Folder`), Glass Card phím tắt dạng keycap pill và danh sách Recent Files.
- **Yêu cầu bắt buộc**:
  - [x] Căn giữa đẹp ở mọi kích thước cửa sổ, không chồng chữ.
  - [x] Tất cả nút và recent file trên Welcome Screen bấm hoạt động thật.

#### T21: Tích hợp Split Editor Panes (`editor_grid.rs`, `workbench.rs`)
- **Phạm vi**: `crates/app/src/editor_grid.rs`, `crates/app/src/lib.rs`, `crates/app/src/workbench.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Khai báo `pub mod editor_grid;` trong `lib.rs`, hỗ trợ nhiều `EditorGroup` chia ngang/dọc với splitter kính `1px` kéo resize được, nút `Split Right`/`Split Down` trên tab bar, click pane để đổi `active_group` và cập nhật Status Bar.
- **Yêu cầu bắt buộc**:
  - [x] Mở 2 file song song trên 2 pane, kéo chỉnh được tỉ lệ chia.
  - [x] Đóng hết tab ở pane phụ tự đóng pane đó sạch sẽ.

---

### Giai đoạn 5 — Editor Core, Gutter, Syntax Highlighting & Phím tắt (T22–T27)

#### T22: Sửa triệt để bug `Editor::ui` cướp Focus
- **Phạm vi**: `crates/app/src/editor.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Bỏ gán `self.editor.has_focus = true` mỗi frame; chỉ `request_focus` 1 lần khi mở tab mới hoặc click vào editor; cập nhật `self.has_focus = response.has_focus()`.
- **Yêu cầu bắt buộc**:
  - [x] Đang mở file vẫn click và gõ bình thường vào Search, Settings, Terminal, Quick Open, Rename input.

#### T23: Đồng bộ Cursor (`Ln, Col`), Selection & Undo/Redo chuẩn xác
- **Phạm vi**: `crates/app/src/editor.rs`, `crates/syntax/src/buffer.rs`.
- **Việc cần làm**: Đọc `TextEditOutput::cursor_range` để cập nhật `self.cursor` & `self.selection_start` mỗi frame; cập nhật `RopeBuffer` bằng delta edit (không gọi `RopeBuffer::with_content` xóa undo stack); đồng bộ ngược cursor vào `egui::TextEditState` khi `undo()`/`redo()`.
- **Yêu cầu bắt buộc**:
  - [x] Di chuột hoặc bấm mũi tên cập nhật `Ln X, Col Y` trên Status Bar tức thời và chính xác.
  - [x] `Ctrl+Z` / `Ctrl+Y` hoàn tác/làm lại nhiều bước đúng nội dung và đúng vị trí con trỏ.

#### T24: Gutter số dòng Liquid Glass, Highlight dòng hiện tại & Settings Editor
- **Phạm vi**: `crates/app/src/editor.rs`, `crates/app/src/settings.rs`.
- **Việc cần làm**: Bật `show_line_numbers: true`, bọc Gutter + TextEdit chung 1 `ScrollArea`, số dòng căn phải `70%` opacity, highlight dòng con trỏ hiện tại, caret `2px` `#0A84FF`, selection `#0A84FF` @ `35%`, áp dụng `editor.fontSize`, `editor.tabSize` (phím `Tab` chèn spaces), `editor.wordWrap`.
- **Yêu cầu bắt buộc**:
  - [x] Số dòng thẳng hàng 1-1 và cuộn khớp tuyệt đối với file > 500 dòng.
  - [x] Đổi `fontSize`/`wordWrap` áp dụng ngay; phím `Tab` chèn spaces thay vì nhảy focus.

#### T25: Mở rộng Tokenizer cú pháp trong `dng-syntax` (`highlighter.rs`)
- **Phạm vi**: `crates/syntax/src/highlighter.rs`.
- **Việc cần làm**: Mở rộng `Highlighter` trả về danh sách `HighlightSpan { start, end, token_type }` (Keyword, String, Comment, Function, Type, Number, Operator, Punctuation, Variable, Attribute) cho `Rust`, `TypeScript/JS`, `JSON`, `Markdown`.
- **Yêu cầu bắt buộc**:
  - [x] `highlight_spans` phân loại đúng các token cơ bản cho cả 4 ngôn ngữ.
  - [x] Có unit test kiểm tra span không chồng lấn, đúng byte offset và cover đủ 4 ngôn ngữ.

#### T26: Nối Syntax Highlighting (`LayoutJob` + Cache) vào `Editor::ui`
- **Phạm vi**: `crates/app/src/syntax.rs`, `crates/app/src/editor.rs`, `crates/app/src/theme.rs`, `crates/app/src/lib.rs`.
- **Việc cần làm**: Ánh xạ token từ `dng-syntax` sang màu của `Theme::active_theme()`, truyền `layouter` vào `egui::TextEdit` để dựng `LayoutJob` kèm cache theo `(content_hash, language, theme_name, wrap_width)`.
- **Yêu cầu bắt buộc**:
  - [x] File `.rs`, `.ts`, `.json`, `.md` tô màu cú pháp rõ ràng và đổi màu ngay khi đổi Theme Dark <-> Light.
  - [x] Gõ và cuộn mượt trên file ~2.000 dòng nhờ cache `LayoutJob`.

#### T27: Hoàn thiện Save, Save As, Open File & Clipboard (`Ctrl+S/O/C/V/X`)
- **Phạm vi**: `crates/app/src/application.rs`, `crates/app/src/clipboard.rs`, `crates/app/src/lib.rs`.
- **Việc cần làm**: Cài đặt thật `Ctrl+S`, `Ctrl+Shift+S`, `Ctrl+O`, Open Folder và `Ctrl+C`/`Ctrl+X`/`Ctrl+V` (xóa các `// TODO` trong `handle_keyboard`). Nếu không thêm crate dialog ngoài, làm Glass File Picker / Path Prompt modal chuẩn hoặc dùng native dialog an toàn.
- **Yêu cầu bắt buộc**:
  - [x] Không còn `// TODO` Save/Open/Clipboard trong `handle_keyboard`.
  - [x] `Ctrl+S` lưu file ra đĩa thật và tắt dấu `●`.

#### T28: Floating Glass Find & Replace Bar trong Editor (`Ctrl+F` / `Ctrl+H`)
- **Phạm vi**: `crates/app/src/editor.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Thêm thanh nổi kính mờ (90% alpha, bo `10px`, specular `1px`, shadow) ở góc trên phải Editor gồm ô Find, bộ đếm `X/Y`, `Prev`/`Next`, toggle `Aa`, ô Replace + `Replace`/`All`, phím `Esc` đóng và trả focus về editor.
- **Yêu cầu bắt buộc**:
  - [x] `Ctrl+F` mở thanh Find, highlight kết quả và nhảy con trỏ chính xác qua `Next`/`Prev`/`Enter`.
  - [x] `Replace` và `Replace All` cập nhật đúng nội dung và undo stack.

---

### Giai đoạn 6 — Bottom Panel, Search, Settings, Terminal & Quick Open (T29–T34)

#### T29: Dọn Bottom Panel lặp UI & Triển khai `Output` / `Problems` Views
- **Phạm vi**: `crates/app/src/application.rs`, `crates/app/src/output.rs`, `crates/app/src/problems.rs`, `crates/app/src/lib.rs`.
- **Việc cần làm**: Xóa đoạn UI Search/Extensions render lặp phía trên tab bar của Bottom Panel, làm header tab `glass_pill_tab` (`Search | Terminal | Problems | Output | Settings`), cài đặt log có timestamp cho `Output` và danh sách lỗi/cảnh báo click nhảy dòng cho `Problems`.
- **Yêu cầu bắt buộc**:
  - [x] Không còn UI lặp đôi trong Bottom Panel; chuyển 5 tab hoạt động sạch.
  - [x] Lỗi I/O, nạp extension, check update đều ghi log vào tab `Output`.

#### T30: Triển khai Workspace Search Engine (`crates/search`) & `SearchModel`
- **Phạm vi**: `crates/search/src/lib.rs`, `crates/search/src/query.rs`, `crates/app/src/search_model.rs`, `crates/app/src/lib.rs`.
- **Việc cần làm**: Cài đặt tìm kiếm text/regex qua `ignore::WalkBuilder` + `regex` (tôn trọng `.gitignore`, bỏ `.git`/`target`/`node_modules`), trả về kết quả nhóm theo file kèm số dòng, cột và đoạn text khớp.
- **Yêu cầu bắt buộc**:
  - [x] Hỗ trợ Case Sensitive và Regex (báo lỗi rõ ràng nếu regex sai, không panic).
  - [x] Có unit test tìm kiếm trong thư mục tạm `tempfile` pass 100%.

#### T31: Triển khai `SearchView` UI (Sidebar + Bottom Panel) & Nhảy tới dòng
- **Phạm vi**: `crates/app/src/search_view.rs`, `crates/app/src/lib.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Dựng UI tìm kiếm dùng chung `SearchModel` cho cả Sidebar `Search` và Bottom Panel `Search`: ô `glass_text_edit` giữ state thật, toggle `Aa` và `.*`, cây kết quả nhóm theo file có highlight từ khóa, click dòng kết quả mở file và nhảy tới đúng dòng/cột trong Editor.
- **Yêu cầu bắt buộc**:
  - [x] Không còn chuỗi giả `"Search results (G11)"`.
  - [x] Click vào bất kỳ kết quả nào mở đúng file và đặt cursor tới đúng dòng/cột.

#### T32: Sửa `SettingsEditor` — Đọc/ghi JSONC đúng kiểu, sắp xếp cố định & Live Apply
- **Phạm vi**: `crates/app/src/settings_editor.rs`, `crates/app/src/settings.rs`, `crates/app/src/lib.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Load `settings.jsonc` khi khởi động bằng `dng_config::strip_jsonc_comments`, thanh filter settings, sort key ổn định theo nhóm, render đúng widget theo kiểu (`Switch/Checkbox` cho `Bool`, `DragValue` cho `Integer/Float`, `ComboBox` cho Theme/WordWrap/AutoSave, `glass_text_edit` cho `String`), áp dụng tức thì sang Theme & Editor và lưu giữ nguyên JSON type.
- **Yêu cầu bắt buộc**:
  - [x] Danh sách settings không nhảy dòng giữa các frame.
  - [x] Lưu `editor.fontSize` là JSON number, `editor.insertSpaces` là JSON boolean.
  - [x] Đổi theme trong Settings áp dụng ngay và khởi động lại app vẫn giữ nguyên cấu hình.

#### T33: Nối PTY thật cho `dng-terminal` & Làm sạch ANSI (`crates/terminal/src/pty.rs`)
- **Phạm vi**: `crates/terminal/src/pty.rs`, `crates/terminal/src/screen.rs`.
- **Việc cần làm**: Dùng `portable_pty::native_pty_system()` mở PTY pair thật, chọn shell theo OS (`powershell.exe`/`COMSPEC` trên Windows, `$SHELL`/`sh` trên Unix), truyền đúng `cwd`, thread nền đọc output từ `pair.master`, ghi input qua writer, `kill()` dọn tiến trình con, và strip/làm sạch ANSI escape codes cơ bản.
- **Yêu cầu bắt buộc**:
  - [x] `Pty::spawn`, `read`, `write`, `is_running`, `kill` hoạt động thật (không còn stub trả `Ok(0)`).
  - [x] Có unit test kiểm tra spawn + chạy lệnh đơn giản hoặc lifecycle PTY (4/4 pass).

#### T34: Xây dựng `TerminalPanel` UI an toàn Focus & Lịch sử lệnh (`crates/app/src/terminal.rs`)
- **Phạm vi**: `crates/app/src/terminal.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Toolbar (`New Shell`, badge trạng thái `Running`/`Exited`, `Clear`, `Kill`), khung output Monospace nền kính tối bo `8px` với `ScrollArea::vertical().stick_to_bottom(true)`, ô nhập lệnh chỉ gửi khi `terminal_input` đang focus + nhấn `Enter`, hỗ trợ `Up/Down` duyệt lịch sử lệnh.
- **Yêu cầu bắt buộc**:
  - [x] Không còn dòng thông báo stub `"(PTY read/write stubbed)"`.
  - [x] Chạy `dir`/`ls`, `echo hello`, `cargo --version` hiển thị kết quả thật.
  - [x] Nhấn `Enter` bên ngoài ô Terminal không tự gửi lệnh vào Terminal.

---

### Giai đoạn 7 — Quick Open, Command Palette, Polish & Nghiệm thu (T35–T36)

#### T35: Floating Glass Quick Open (`Ctrl+P`) & Command Palette (`Ctrl+Shift+P`)
- **Phạm vi**: `crates/app/src/quick_open.rs`, `crates/app/src/commands.rs`, `crates/app/src/lib.rs`, `crates/app/src/application.rs`.
- **Việc cần làm**: Dựng `CommandRegistry` kết nối các lệnh hệ thống + extension commands; tạo modal overlay Lớp 2 Liquid Glass (scrim + card `560px` bo `12px`, specular `1px`, shadow `24px`, animation `150ms`), auto-focus ô tìm, lọc mờ file (`Ctrl+P`) hoặc lệnh (`Ctrl+Shift+P`), điều hướng `Up`/`Down`/`Enter`/`Esc`.
- **Yêu cầu bắt buộc**:
  - [x] Chỉ dùng bàn phím có thể `Ctrl+P` mở bất kỳ file nào và `Ctrl+Shift+P` chạy các lệnh chính (`Switch Theme`, `Toggle Sidebar`, `Toggle Terminal`, `Split Right`, `Save`).
  - [x] `Esc` đóng modal sạch sẽ và không làm kẹt focus.

#### T36: Tinh chỉnh Liquid Glass Dark/Light, Clippy & Nghiệm thu tổng thể
- **Phạm vi**: Toàn bộ `crates/app/` và workspace.
- **Việc cần làm**: Rà soát nhất quán animation, scrollbar, tooltip, độ tương phản Dark & Light mode trên tất cả màn hình; bổ sung test còn thiếu; chạy `cargo check --workspace`, `cargo clippy -p dng-app`, `cargo test --workspace` và chạy thử `cargo run -p dng-app` đối chiếu checklist.
- **Yêu cầu bắt buộc**:
  - [ ] `cargo check --workspace` & `cargo test --workspace` pass 100%, `cargo clippy -p dng-app` 0 errors và 0 warnings mới.
  - [ ] Đạt đủ **12/12 điểm checklist nghiệm thu UX Liquid Glass**:
    1. Custom Title Bar + Traffic Lights kéo/resize cửa sổ mượt, kính mờ phân tầng 80/85/88/92% + specular `1px`.
    2. Floating Overlays bo `10–12px` + shadow mềm tách nền.
    3. Hover/click mọi nút/pill mượt, không mất chữ.
    4. Activity Bar chuyển view mượt; Sidebar & Bottom Panel resize được + animation.
    5. Explorer mở được mọi folder con, vector icons, active bar `2px`, New/Rename/Delete thật.
    6. Tab Bar ngang glass pills; chuyển tab giữ nguyên buffer/cursor/undo; đóng tab sửa bật Glass Confirm Modal.
    7. Split Editor ngang/dọc kéo chỉnh được tỉ lệ.
    8. Editor có Gutter số dòng 70% opacity, highlight dòng hiện tại, caret `2px`, syntax highlighting theo theme, `Ln, Col` cập nhật tức thời.
    9. Không còn lỗi Editor cướp focus của Search/Settings/Terminal/Quick Open.
    10. Bottom Panel bật/tắt được từ Status Bar/Menu/Shortcut; Search nhảy tới đúng dòng.
    11. Settings ổn định, lưu đúng kiểu JSONC, đổi Dark <-> Light áp dụng tức thì.
    12. Terminal chạy shell thật theo OS và dọn process khi đóng.
