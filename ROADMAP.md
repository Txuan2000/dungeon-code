# ROADMAP — hoàn thiện dng-code

Lộ trình cho `dng-ai-hub autopilot` (model nhỏ/vừa chạy local, xem skill `dng-autopilot`). Mỗi task chạm 1–3 file,
có lệnh kiểm tra và yêu cầu bắt buộc; autopilot làm lần lượt: plan → review plan → code → kiểm tra → review code →
sửa → commit + push, rồi mở PR khi hết task. Task đánh `[x]` là đã xong (autopilot tự đánh khi commit).

Quy ước cho người viết task: logic đặt trong module lib nhỏ có unit test (`crates/app/src/*.rs`, khai báo trong
`lib.rs`); phần nối giao diện trong `workspace.rs` / `panels.rs` / `palette.rs` là task riêng, nhỏ. Định dạng:
`#### Txx: tiêu đề`, rồi `- **Phạm vi**:` (đường dẫn trong backtick), `- **Việc cần làm**:`, `- **Kiểm tra**:`
(lệnh trong backtick), `- **Yêu cầu bắt buộc**:` với các checkbox.

---

### Giai đoạn 1 — Soạn thảo

#### T01: Phân tích cú pháp "Go to Line"
- **Phạm vi**: `crates/app/src/goto.rs`, `crates/app/src/lib.rs`
- **Việc cần làm**: Tạo module mới `goto.rs` với `pub fn parse_goto(input: &str, line_count: usize) -> Option<(usize, usize)>`
  trả về (dòng, cột) tính từ 1. Kết quả mong đợi (line_count = 100): `"12"` → (12, 1); `"12:5"` → (12, 5);
  `":12"` → (12, 1) (dấu `:` đứng đầu chỉ là tiền tố, giống VS Code); `"12,5"` → (12, 5); `" 12 "` → (12, 1);
  `"150"` → (100, 1). `None` khi: chuỗi rỗng, không phải số, dòng 0, cột 0, hoặc có nhiều hơn một dấu phân cách.
  Thêm `pub mod goto;` vào `lib.rs` (giữ thứ tự chữ cái). Có `#[cfg(test)] mod tests` phủ mọi trường hợp trên.
- **Kiểm tra**: `cargo test -p dng-app --lib goto`
- **Yêu cầu bắt buộc**:
  - [ ] `parse_goto` đúng cho mọi dạng nhập nêu trên, không panic với chuỗi bất kỳ.
  - [ ] Có ít nhất 6 assert trong test, gồm đúng các ví dụ trên.

#### T02: Lệnh "Go to Line" (Ctrl+G)
- **Phạm vi**: `crates/app/src/workspace.rs`, `crates/app/src/quick_open.rs`, `crates/app/src/palette.rs`
- **Việc cần làm**: Thêm action `GotoLine` vào macro `actions!` trong `workspace.rs` và `KeyBinding::new("ctrl-g", GotoLine, None)`.
  Handler mở hộp nhập bằng `self.prompt_name("Đi tới dòng", "", ..)` (hàm có sẵn); trong callback dùng
  `dng_app::goto::parse_goto(&text, số_dòng)` (callback có dạng `|this, text, window, cx|`; `None` thì `return`), rồi làm y như `open_at`:
  `if let Some(tab) = this.active_tab() { let pos = Position::new((line - 1) as u32, (col - 1) as u32); tab.editor.clone().update(cx, |e, cx| e.set_cursor_position(pos, window, cx)); }`. Số dòng lấy từ nội dung editor (`e.value()` đếm `lines()`). Thêm
  `("goto_line", "Go to Line...", "Ctrl+G")` vào `COMMANDS` trong `quick_open.rs` và nhánh `"goto_line"` trong
  `run_command` của `palette.rs`. Đăng ký handler trong `render` của `workspace.rs`: ngay sau dòng `.on_action(cx.listener(Self::save_all))` thêm
  `.on_action(cx.listener(Self::goto_line))` (không có `handle_action`; chỉ định nghĩa `fn goto_line` MỘT lần).
- **Kiểm tra**: `cargo check -p dng-app`
- **Yêu cầu bắt buộc**:
  - [x] Ctrl+G và Command Palette đều mở hộp "Đi tới dòng".
  - [x] Nhập hợp lệ đưa con trỏ tới dòng/cột; nhập sai không làm gì, không panic.

#### T03: Dọn văn bản khi lưu
- **Phạm vi**: `crates/app/src/save_hooks.rs`, `crates/app/src/lib.rs`
- **Việc cần làm**: Module mới `save_hooks.rs`: `pub fn prepare_for_save(text: &str, trim_trailing: bool, final_newline: bool) -> String`.
  `trim_trailing` xóa khoảng trắng/tab cuối mỗi dòng; `final_newline` bảo đảm file kết thúc bằng đúng một ký tự
  xuống dòng (file rỗng giữ rỗng). Giữ nguyên kiểu xuống dòng: nếu văn bản có `\r\n` thì kết quả dùng `\r\n`.
  Khai báo `pub mod save_hooks;` trong `lib.rs`. Unit test cho LF, CRLF, file rỗng, nhiều dòng trống cuối file.
- **Kiểm tra**: `cargo test -p dng-app --lib save_hooks`
- **Yêu cầu bắt buộc**:
  - [x] Cả hai cờ tắt thì trả về đúng văn bản gốc.
  - [x] Test phủ LF, CRLF, rỗng, nhiều dòng trống cuối.

#### T04: Áp dụng dọn văn bản khi lưu theo setting
- **Phạm vi**: `crates/app/src/settings.rs`, `crates/app/src/workspace.rs`
- **Việc cần làm**: Trong `settings.rs` thêm getter `trim_trailing_whitespace()` (key `files.trimTrailingWhitespace`,
  mặc định false) và `insert_final_newline()` (key `files.insertFinalNewline`, mặc định false), viết theo mẫu
  `word_wrap()`; thêm setter tương ứng theo mẫu `set_word_wrap`. Trong `write_tab` của `workspace.rs`, trước khi ghi
  file, gọi `dng_app::save_hooks::prepare_for_save(...)` với hai setting; nếu văn bản thay đổi thì cập nhật lại editor
  (`set_value`) để nội dung hiển thị khớp file. `write_tab` hiện KHÔNG có `window` (không tồn tại `cx.window()` hay
  `cx.window_handle()`): thêm tham số `window: &mut Window` trước `cx` và sửa đủ 3 chỗ gọi — trong `save_tab` truyền
  `window`; trong `cx.spawn_in` của `save_tab` đổi `this.update(cx, |this, cx|` thành `this.update_in(cx, |this, window, cx|`;
  trong `save_all` đổi `_: &mut Window` thành `window: &mut Window` rồi truyền `window`. Thêm test round-trip setting vào `mod tests` CÓ SẴN của `settings.rs` (chèn sau dòng `    use super::*;`),
  KHÔNG tạo `mod tests` thứ hai.
- **Kiểm tra**: `cargo test -p dng-app --lib settings`
- **Yêu cầu bắt buộc**:
  - [x] Hai setting đọc/ghi được, mặc định false.
  - [x] Lưu file áp dụng dọn văn bản khi bật; tắt thì file giữ nguyên.

#### T05: Công tắc trong trang Settings
- **Phạm vi**: `crates/app/src/panels.rs`
- **Việc cần làm**: Trong `render_settings_page`, nhóm "Trình soạn thảo" (cạnh công tắc word wrap), thêm hai `Switch`:
  "Xóa khoảng trắng cuối dòng khi lưu" và "Thêm dòng trống cuối file khi lưu", nối với setter ở T04 và gọi
  `settings.save()` giống công tắc word wrap hiện có.
- **Kiểm tra**: `cargo check -p dng-app`
- **Yêu cầu bắt buộc**:
  - [ ] Hai công tắc hiển thị trạng thái hiện tại và lưu khi bật/tắt.

### Giai đoạn 2 — Thư mục gần đây và phiên làm việc

#### T06: Danh sách thư mục gần đây
- **Phạm vi**: `crates/app/src/recent.rs`, `crates/app/src/lib.rs`, `crates/app/src/settings.rs`
- **Việc cần làm**: Module mới `recent.rs`: `pub fn push_recent(list: &[String], path: &str, cap: usize) -> Vec<String>`
  đưa `path` lên đầu, bỏ bản trùng (so sánh không phân biệt hoa thường trên Windows: dùng `eq_ignore_ascii_case`),
  cắt còn `cap` phần tử. Trong `settings.rs` thêm `pub fn set_string_list(&mut self, key: &str, items: Vec<String>)`
  (ngược với `string_list`, theo cách `toggle_in_list` lưu mảng). Test cho cả hai.
- **Kiểm tra**: `cargo test -p dng-app --lib recent`, `cargo test -p dng-app --lib settings`
- **Yêu cầu bắt buộc**:
  - [ ] Không trùng lặp, mới nhất ở đầu, không quá `cap`.
  - [ ] `set_string_list` rồi `string_list` trả lại đúng danh sách.

#### T07: Ghi nhớ thư mục khi mở và lệnh "Open Recent"
- **Phạm vi**: `crates/app/src/workspace.rs`, `crates/app/src/palette.rs`
- **Việc cần làm**: Trong `set_root`, sau khi mở thư mục, cập nhật key `workbench.recentFolders` bằng
  `push_recent(.., cap 10)` + `set_string_list` rồi lưu settings người dùng. Trong `palette_entries` (palette.rs),
  thêm mỗi thư mục gần đây thành một mục lệnh `"open_recent:<đường dẫn>"` tiêu đề `"Open Recent: <tên thư mục>"`;
  trong `run_command` nhận tiền tố `open_recent:` và gọi `set_root` với đường dẫn đó nếu thư mục còn tồn tại.
- **Kiểm tra**: `cargo check -p dng-app`
- **Yêu cầu bắt buộc**:
  - [ ] Mở thư mục thì nó lên đầu danh sách gần đây.
  - [ ] Command Palette liệt kê và mở được thư mục gần đây; thư mục đã bị xóa thì bỏ qua, không panic.

#### T08: Mở lại thư mục gần nhất khi khởi động
- **Phạm vi**: `crates/app/src/main.rs`, `crates/app/src/workspace.rs`
- **Việc cần làm**: Khi khởi động không có tham số dòng lệnh và không có `DNG_OPEN`/`DNG_SCRIPT`, mở thư mục đầu
  tiên trong `workbench.recentFolders` nếu còn tồn tại (setting `workbench.restoreFolder`, mặc định true). Nếu có
  tham số là đường dẫn thư mục thì mở thư mục đó, là file thì mở file.
- **Kiểm tra**: `cargo check -p dng-app`
- **Yêu cầu bắt buộc**:
  - [ ] Khởi động lại mở đúng thư mục lần trước.
  - [ ] `dng-code <thư mục>` và `dng-code <file>` hoạt động.

### Giai đoạn 3 — Source Control

#### T09: Thao tác git thuần (stage, unstage, commit)
- **Phạm vi**: `crates/app/src/git_ops.rs`, `crates/app/src/lib.rs`
- **Việc cần làm**: Module mới `git_ops.rs` gọi `git` bằng `std::process::Command` (cwd = gốc repo):
  `pub fn parse_porcelain(text: &str) -> Vec<(String, String)>` (mã trạng thái 2 ký tự đã trim, đường dẫn; xử lý
  dòng đổi tên `R  a -> b` lấy `b`), `pub fn status(root) -> Vec<(String, String)>`, `pub fn stage(root, path) -> Result<(), String>`,
  `pub fn unstage(root, path)` (`git restore --staged`), `pub fn commit(root, message) -> Result<String, String>`
  (từ chối message rỗng; trả về hash ngắn). Test: `parse_porcelain` với chuỗi mẫu; một test tích hợp tạo repo tạm
  (`git init`, ghi file, stage, commit với `-c user.name=t -c user.email=t@t`) rồi kiểm tra `status` rỗng.
- **Kiểm tra**: `cargo test -p dng-app --lib git_ops`
- **Yêu cầu bắt buộc**:
  - [ ] Lỗi git trả về `Err` kèm stderr, không panic.
  - [ ] Commit message rỗng bị từ chối.
  - [ ] Test tích hợp dọn thư mục tạm khi xong.

#### T10: Mã trạng thái git đầy đủ (XY) cho Source Control
- **Phạm vi**: `crates/app/src/git_ops.rs`, `crates/app/src/workspace.rs`, `crates/app/src/panels.rs`
- **Việc cần làm**: `git_ops::parse_porcelain` hiện cắt (`trim`) mã 2 ký tự nên không phân biệt `M ` (đã stage) với ` M`
  (chưa stage). Giữ nguyên `parse_porcelain` và `status`, thêm vào `git_ops.rs`: `pub fn parse_porcelain_xy(text: &str) -> Vec<(String, String)>`
  (mã giữ đủ 2 ký tự như `"M "`, `" M"`, `"??"`; đường dẫn là `line[3..]`, với dòng đổi tên có ` -> ` thì lấy phần sau cùng; bỏ dòng ngắn hơn 4 ký tự),
  `pub fn status_xy(root: &Path) -> Result<Vec<(String, String)>, String>` (chạy `git status --porcelain` như `status` rồi gọi `parse_porcelain_xy`),
  và `pub fn is_staged(xy: &str) -> bool` (ký tự đầu của `xy` không phải khoảng trắng và không phải `?`). Test trong `mod tests` CÓ SẴN của `git_ops.rs`
  (nếu chưa có thì tạo đúng một `#[cfg(test)] mod tests`): `is_staged("M ")`, `is_staged("A ")`, `is_staged("MM")` đúng; `is_staged(" M")`, `is_staged("??")`, `is_staged("")` sai;
  `parse_porcelain_xy(" M a.rs\nM  b.rs\n?? c.rs\n")` trả `[(" M","a.rs"),("M ","b.rs"),("??","c.rs")]`.
  Trong `workspace.rs`, `refresh_git` đổi thân hàm thành `self.git_status = dng_app::git_ops::status_xy(&self.root).unwrap_or_default();`
  (module lib: từ bin phải gọi `dng_app::git_ops::`, không phải `crate::git_ops::`). Trong `render_git` của `panels.rs`, vì mã giờ có khoảng trắng:
  đổi `match code.as_str()` thành `match code.trim()` và hiển thị `code.trim().to_string()` thay cho `code.clone()`. Không thêm gì khác.
- **Kiểm tra**: `cargo test -p dng-app --lib git_ops`
- **Yêu cầu bắt buộc**:
  - [ ] `parse_porcelain_xy`, `status_xy`, `is_staged` đúng với các ví dụ trên và có test.
  - [ ] `refresh_git` dùng `status_xy`; màu và mã hiển thị trong danh sách thay đổi không đổi so với trước.

#### T20: Nút stage/unstage trên từng dòng Source Control
- **Phạm vi**: `crates/app/src/panels.rs`
- **Việc cần làm**: Trong `render_git`, mỗi dòng thêm một nút ở cuối dòng (sau `.child(rel.clone())`): tính
  `let staged = dng_app::git_ops::is_staged(code);` (mã `code` là XY đầy đủ nhờ T10; nhớ `rel` được clone cho closure).
  Nút dùng `Button::new(("git-stage", i)).icon(if staged { IconName::Minus } else { IconName::Plus }).ghost().xsmall()`
  (cả hai biến thể `IconName::Plus` và `IconName::Minus` đã có, xem `panels.rs` quanh dòng 301) và
  `.on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); ... }))`: gọi `dng_app::git_ops::unstage(&this.root, &rel)` khi `staged`,
  ngược lại `dng_app::git_ops::stage(&this.root, &rel)`; nếu trả `Err(e)` thì `this.output.error(e)`; sau đó `this.refresh_git(); cx.notify();`.
  `cx.stop_propagation()` để bấm nút không mở file của dòng. Chỉ sửa `render_git`.
- **Kiểm tra**: `cargo check -p dng-app`
- **Yêu cầu bắt buộc**:
  - [ ] Dòng chưa stage có nút "+", dòng đã stage có nút "−"; bấm xong danh sách tự làm mới.
  - [ ] Lỗi từ git ghi vào Output, không panic.

#### T21: Ô nhập message và nút Commit trong Source Control
- **Phạm vi**: `crates/app/src/workspace.rs`, `crates/app/src/panels.rs`
- **Việc cần làm**: Trong `workspace.rs`: thêm field `pub commit_input: Entity<InputState>` vào struct `Workspace` (cạnh `search_input`, ~dòng 122),
  tạo trong `new` ngay sau `search_input` (~dòng 192): `let commit_input = cx.new(|cx| InputState::new(window, cx).placeholder("Commit message"));`
  và thêm `commit_input,` vào danh sách field của `Self { .. }` (cạnh `search_input,`, ~dòng 251; thiếu dòng này sẽ lỗi E0063).
  Thêm `pub fn do_commit(&mut self, window: &mut Window, cx: &mut Context<Self>)`: `let msg = self.commit_input.read(cx).value().to_string();`
  rồi `match dng_app::git_ops::commit(&self.root, &msg)`: `Ok(hash)` thì `self.commit_input.update(cx, |i, cx| i.set_value(String::new(), window, cx));`,
  `self.output.info(format!("Đã commit {hash}"));`, `self.refresh_git();`, `cx.notify();`; `Err(e)` thì `self.output.error(e.clone());` và
  `window.push_notification(e, cx);` (như chỗ kiểm tra cập nhật ~dòng 874). Trong `panels.rs`: `render_git` thêm tham số `window: &Window` sau `glass`
  (như `render_search`), sửa chỗ gọi duy nhất trong `render_sidebar` của `workspace.rs` (~dòng 1286) thành `self.render_git(glass, window, cx)`; rồi thêm
  một hàng ngay trước `div().id("git-list")`:
  `h_flex().px_3().pb_2().gap_2().child(div().flex_1().child(crate::glass::field(&self.commit_input, glass, window, cx))).child(Button::new("git-commit").label("Commit").xsmall().on_click(cx.listener(|this, _, window, cx| this.do_commit(window, cx))))`.
- **Kiểm tra**: `cargo check -p dng-app`
- **Yêu cầu bắt buộc**:
  - [ ] Nhập message rồi bấm Commit thì commit các file đã stage, xóa ô nhập, ghi Output, làm mới danh sách.
  - [ ] Lỗi (message rỗng, chưa cấu hình user.email, không có gì được stage) hiện thành thông báo và ghi Output, app không panic.

#### T11: Ahead/behind trên status bar
- **Phạm vi**: `crates/app/src/git_ops.rs`, `crates/app/src/workspace.rs`
- **Việc cần làm**: `git_ops::ahead_behind(root) -> Option<(usize, usize)>` dùng
  `git rev-list --left-right --count HEAD...@{upstream}` (không có upstream thì `None`), có hàm thuần
  `parse_ahead_behind(&str)` kèm test. Status bar (cạnh tên nhánh trong `render_status_bar`) hiện `↑a ↓b` khi khác 0;
  tính lại trong `refresh_git`.
- **Kiểm tra**: `cargo test -p dng-app --lib git_ops`
- **Yêu cầu bắt buộc**:
  - [ ] Không có upstream thì không hiện gì, không lỗi.

### Giai đoạn 4 — Extension

#### T12: Sự kiện `didChange` cho extension (có debounce)
- **Phạm vi**: `crates/app/src/ext_runtime.rs`, `crates/app/src/workspace.rs`
- **Việc cần làm**: Khi nội dung editor thay đổi (`InputEvent::Change` đang được xử lý trong `workspace.rs`), gửi
  `ext_editor_event("didChange", cx)` nhưng tối đa một lần mỗi 400 ms: lưu một bộ đếm thế hệ (`u64`) trong
  `ExtRuntime`, mỗi thay đổi tăng bộ đếm và `cx.spawn` một tác vụ chờ 400 ms (`cx.background_executor().timer(..)`),
  hết giờ chỉ gửi nếu bộ đếm không đổi. Bỏ qua khi không có extension nào đang chạy.
- **Kiểm tra**: `cargo check -p dng-app`
- **Yêu cầu bắt buộc**:
  - [ ] Gõ liên tục chỉ gửi một `didChange` sau khi ngừng gõ 400 ms.
  - [ ] Không gửi gì khi không có extension đang chạy.

#### T13: SDK và extension mẫu xử lý `didChange`
- **Phạm vi**: `extension-sdk/README.md`, `extension-sdk/sample/src/main.dng`, `crates/app/src/exthost_node.js`
- **Việc cần làm**: README (bảng "Nhận") thêm dòng `didChange` (notification, sau khi ngừng gõ 400 ms). Extension
  mẫu xử lý `didChange` giống `didSave` (cập nhật số từ). Trong `exthost_node.js`, phát sự kiện
  `workspace.onDidChangeTextDocument` khi nhận `didChange` (theo cách `didSave` đang phát `onDidSaveTextDocument`).
- **Kiểm tra**: `cargo test -p dng-app --lib exthost`
- **Yêu cầu bắt buộc**:
  - [ ] Extension mẫu cập nhật số từ khi đang gõ.
  - [ ] Extension JS nhận `onDidChangeTextDocument`.

#### T14: Tắt Node host khi không còn extension JavaScript
- **Phạm vi**: `crates/app/src/ext_runtime.rs`
- **Việc cần làm**: Trong `deactivate_ext`, nếu extension vừa tắt là JavaScript và không còn extension JavaScript
  nào trong `active`, gửi `deactivate` rồi `kill()` tiến trình Node và đặt `node = None`; lần kích hoạt sau tự khởi
  động lại host (đường đi hiện có). Ghi một dòng Output "đã tắt Node host".
- **Kiểm tra**: `cargo check -p dng-app`
- **Yêu cầu bắt buộc**:
  - [ ] Tắt extension JS cuối cùng thì tiến trình node kết thúc.
  - [ ] Bật lại extension JS thì host chạy lại bình thường.

#### T15: `workspace.findFiles` trong lớp giả lập API VS Code
- **Phạm vi**: `crates/app/src/exthost_node.js`, `crates/app/src/exthost.rs`
- **Việc cần làm**: Cài `vscode.workspace.findFiles(include, exclude, maxResults)` trong `exthost_node.js` bằng
  `fs.readdirSync` đệ quy từ thư mục workspace, bỏ qua `.git`, `node_modules`, `target`; hỗ trợ glob đơn giản
  `**/*.ext` và `*.ext` (chuyển thành RegExp); trả về Promise của mảng `Uri`. Thêm test vào `exthost.rs` theo mẫu
  `process_roundtrip_routes_by_ext_field`: extension giả gọi `findFiles('**/*.txt')` và báo số file qua
  `showInformationMessage`.
- **Kiểm tra**: `cargo test -p dng-app --lib exthost`
- **Yêu cầu bắt buộc**:
  - [ ] `findFiles` trả đúng file theo glob, tôn trọng `maxResults`.
  - [ ] Test mới pass (bỏ qua test nếu máy không có `node`, như test hiện có).

### Giai đoạn 5 — Problems và Output

#### T16: Lọc trong panel Problems
- **Phạm vi**: `crates/app/src/log.rs`, `crates/app/src/panels.rs`
- **Việc cần làm**: Trong `log.rs` thêm `pub fn filter_problems<'a>(problems: &'a [Problem], query: &str) -> Vec<&'a Problem>`
  (khớp không phân biệt hoa thường theo message hoặc đường dẫn file; query rỗng trả tất cả) kèm test. Trong
  `render_problems` thêm ô lọc (dùng `glass::field` như ô tìm kiếm) và chỉ hiện các dòng khớp.
- **Kiểm tra**: `cargo test -p dng-app --lib log`
- **Yêu cầu bắt buộc**:
  - [ ] Lọc theo message và đường dẫn, không phân biệt hoa thường.
  - [ ] Ô lọc rỗng hiện toàn bộ.

#### T17: Nút xóa Output và giới hạn theo dòng
- **Phạm vi**: `crates/app/src/log.rs`, `crates/app/src/panels.rs`
- **Việc cần làm**: Nút "Xóa" ở góc panel Output gọi `output.clear()`. Trong `log.rs`, giữ `MAX_ENTRIES` nhưng thêm
  test chứng minh ghi 1500 dòng thì còn đúng 1000 dòng mới nhất.
- **Kiểm tra**: `cargo test -p dng-app --lib log`
- **Yêu cầu bắt buộc**:
  - [ ] Nút xóa hoạt động; test giới hạn pass.

### Giai đoạn 6 — Tài liệu và nghiệm thu

#### T18: Bảng phím tắt nhất quán
- **Phạm vi**: `crates/app/src/quick_open.rs`
- **Việc cần làm**: Thêm test trong `quick_open.rs`: mọi id trong `COMMANDS` là duy nhất, mọi tiêu đề có dạng
  `"Nhóm: Tên"` hoặc bắt đầu bằng chữ in hoa, và không có hai lệnh dùng chung một phím tắt (bỏ qua chuỗi rỗng).
  Sửa dữ liệu nếu test phát hiện trùng.
- **Kiểm tra**: `cargo test -p dng-app --lib quick_open`
- **Yêu cầu bắt buộc**:
  - [ ] Test pass, không có id hoặc phím tắt trùng.

#### T19: Cập nhật hướng dẫn người dùng
- **Phạm vi**: `docs/user_guide.md`
- **Việc cần làm**: Viết lại các mục cho bản GPUI hiện tại: mở thư mục/file, Explorer, tìm kiếm, Go to Line, Source
  Control (stage/commit), terminal, Settings (gồm hai tùy chọn lưu file), extension (Dungeon và JavaScript, trỏ tới
  `extension-sdk/README.md`), bảng phím tắt lấy từ `COMMANDS` trong `crates/app/src/quick_open.rs`. Xóa nội dung cũ
  về egui và đường dẫn không còn đúng (`~/.dng/...`, `dng-app --version`).
- **Kiểm tra**: `cargo check -p dng-app`
- **Yêu cầu bắt buộc**:
  - [ ] Không còn nhắc egui hay đường dẫn sai; phím tắt khớp `COMMANDS`.
