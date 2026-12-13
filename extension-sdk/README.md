# Viết extension cho dng-code bằng Dungeon

dng-code không kèm sẵn extension nào: extension là phần riêng, ai cũng tự viết và cài được.
Ngôn ngữ chính thức là [Dungeon](https://github.com/Txuan2000/dungeon-lang). Extension JavaScript viết theo API
VS Code cũng chạy được (trên Node.js của máy), xem cuối trang.

Thư mục này gồm:

| File | Dùng để |
| --- | --- |
| `dngcode.dng` | SDK: đọc thông điệp từ dng-code và gọi lại editor. Đã nhúng sẵn trong dng-code. |
| `sample/` | Extension mẫu: đếm từ trên status bar, lệnh báo thống kê, lệnh chèn chữ. Chép thư mục này để bắt đầu. |
| `build.py` | Build binary dựng sẵn cho nhiều nền tảng, cài vào máy. |

## 1. Tạo extension

Cần cài `dng` (xem README của dungeon-lang) và Python 3.

```
my-ext/
├── package.json
└── src/
    └── main.dng
```

`package.json` theo định dạng VS Code, thêm trường `"dungeon"` trỏ tới file chính:

```json
{
  "name": "my-ext",
  "publisher": "your-name",
  "displayName": "My Extension",
  "version": "0.1.0",
  "engines": { "dng-code": "^0.1.0" },
  "dungeon": "src/main.dng",
  "activationEvents": ["onCommand:myExt.hello"],
  "contributes": {
    "commands": [{ "command": "myExt.hello", "title": "My Ext: Hello" }]
  }
}
```

`src/main.dng` chỉ cần `import dngcode` (không phải chép SDK, dng-code và `build.py` tự thêm vào khi build):

```dng
import dngcode

fn main():
    while true:
        match dngcode.next():
            None => return                      # dng-code đóng kết nối
            Some(msg) =>
                if msg.method == "initialize":
                    dngcode.register_command("myExt.hello", "My Ext: Hello")
                    dngcode.ok(msg)
                elif msg.method == "executeCommand":
                    dngcode.info(f"Xin chào! File đang mở: {dngcode.editor(msg).path}")
                    dngcode.ok(msg)
                elif msg.method == "deactivate":
                    dngcode.ok(msg)
                    return
                else:
                    dngcode.ok(msg)
```

Mọi request (`initialize`, `executeCommand`, `deactivate`) phải được trả lời bằng `dngcode.ok(msg)`;
gọi `ok` với notification là vô hại.

## 2. Chạy thử khi đang viết

Trỏ dng-code tới thư mục extension (hoặc thư mục chứa nhiều extension) bằng biến môi trường, rồi mở dng-code:

```powershell
$env:DNG_EXTENSIONS_PATH = "D:\code\my-ext"; dng-code
```

dng-code tự build bằng `dng` ở lần kích hoạt đầu (vài chục giây lần đầu tiên, sau đó cache) và build lại
khi mã nguồn đổi. Thông báo build, lỗi biên dịch và `dngcode.output(...)` hiện trong panel **Output**.
Extension hiện trong view Extensions (Ctrl+Shift+X), nhóm **DNG-CODE · DUNGEON**.

Thử nhanh không cần editor: chương trình đọc stdin, nên có thể gõ thông điệp bằng tay:

```
dng run src/main.dng      # (chép dngcode.dng cạnh main.dng trước)
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}
```

## 3. Build và cài

```
python build.py my-ext                          # 6 nền tảng desktop
python build.py my-ext --targets host --install # chỉ máy này, rồi cài
```

Script build `--release` cho `windows-x64`, `windows-arm64`, `linux-x64`, `linux-arm64`, `macos-x64`,
`macos-arm64` vào `my-ext/bin/<target>/main[.exe]` và ghi đường dẫn vào `"dungeonBinaries"` của `package.json`.
Mỗi binary khoảng 60–130 KB, chạy độc lập (Windows chỉ cần DLL có sẵn của hệ thống, Linux là static-pie):
**người dùng không cần cài `dng` hay Zig**.

Cài đặt = chép cả thư mục extension (có `bin/`) vào `~/.dng-code/extensions/<publisher>.<name>/`
(`--install` làm việc này). Extension ở đó tự bật; tắt trong view Extensions. Khởi động lại dng-code để nhận.

dng-code chọn binary của nền tảng đang chạy. Nếu không có, hoặc máy có `dng` và mã nguồn mới hơn binary,
nó build từ nguồn.

## 4. API của SDK (`dngcode.dng`)

**Nhận** — `dngcode.next() -> Option[Message]`; `msg.method` là một trong:

| method | Loại | Khi nào |
| --- | --- | --- |
| `initialize` | request | Ngay sau khi chạy. Đăng ký lệnh ở đây. |
| `executeCommand` | request | Người dùng chạy lệnh của extension. `dngcode.command(msg)` cho id lệnh. |
| `didOpen` / `didSave` / `didChange` / `didChangeActive` | notification | Mở / lưu / thay đổi nội dung / chuyển sang file khác. |
| `deactivate` | request | Tắt extension hoặc đóng dng-code. Trả lời rồi thoát. |

Mọi thông điệp kèm ngữ cảnh editor: `dngcode.editor(msg)` → `Editor { path, language, text }`
(rỗng khi không mở file nào).

**Gọi lại editor:**

| Hàm | Tác dụng |
| --- | --- |
| `register_command(id, title)` | Thêm lệnh vào Command Palette (Ctrl+Shift+P). |
| `info(text)` / `warn(text)` / `error(text)` | Thông báo góc màn hình. |
| `status(id, text, tooltip, command)` | Tạo / cập nhật mục trên status bar; `command` rỗng = không bấm được. |
| `clear_status(id)` | Xóa mục status bar. |
| `output(text)` | Ghi một dòng vào panel Output. |
| `insert(text)` | Chèn tại con trỏ của editor đang mở. |
| `replace_document(text)` | Thay toàn bộ nội dung editor đang mở. |
| `open_file(path, line)` | Mở file, nhảy tới dòng (từ 1; 0 = không nhảy). |
| `reply(msg, value)` / `ok(msg)` | Trả lời request. |

## 5. Kích hoạt (`activationEvents`)

Extension chỉ chạy khi cần: `onStartupFinished` hoặc `*` (khi mở dng-code), `onCommand:<id>` (lần đầu chạy lệnh đó),
`onLanguage:<id>` (lần đầu mở file ngôn ngữ đó). Lệnh trong `contributes.commands` có trong Command Palette
ngay cả khi extension chưa chạy; chọn lệnh sẽ kích hoạt extension.

## 6. Giao thức (cho ngôn ngữ khác)

SDK chỉ là lớp mỏng trên JSON-RPC 2.0 qua stdin/stdout, **mỗi thông điệp một dòng**. Bất kỳ chương trình nào nói
giao thức này đều làm extension được (đặt đường dẫn exe trong `dungeonBinaries`). Thông điệp dng-code gửi:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"workspace":"D:/proj","editor":{"path":"D:/proj/a.rs","languageId":"rust","text":"..."}}}
{"jsonrpc":"2.0","id":2,"method":"executeCommand","params":{"command":"myExt.hello","args":[],"editor":{...}}}
{"jsonrpc":"2.0","method":"didSave","params":{"editor":{...}}}
```

Extension gửi notification `registerCommand {command,title}`, `showMessage {level,message}`,
`setStatusBar {id,text,tooltip,command}`, `clearStatusBar {id}`, `output {text}`,
`applyEdit {insert | replaceDocument}`, `openFile {path,line}`. Stdout phải được xả (flush) sau mỗi dòng;
stderr được ghi vào Output.

## Extension JavaScript (API VS Code)

Extension VS Code có `"main"` chạy trên Node.js có sẵn của máy, mọi extension dùng chung một tiến trình Node.
dng-code giả lập phần API hay dùng (`commands`, `window` thông báo/output/status bar/`activeTextEditor`,
`workspace` cấu hình/sự kiện); API chưa hỗ trợ chỉ ghi log, không làm extension lỗi. Chưa có: language features
(hover, gợi ý), webview. Extension cài cho VS Code (`~/.vscode/extensions`) mặc định tắt, bật từng cái trong view
Extensions.
