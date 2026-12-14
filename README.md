# EndTask

EndTask là ứng dụng Windows viết bằng Rust và egui. Bạn có thể tìm cửa sổ đang mở, xem mức sử dụng CPU và RAM, rồi đóng một hoặc nhiều ứng dụng từ cùng một danh sách.

## Sử dụng

- Nhấn **Ctrl + Alt + E** để hiện EndTask khi chương trình đang chạy. Bạn có thể đổi phím tắt trong phần cài đặt.
- Nhấp chuột phải vào một ứng dụng và chọn **Đóng bình thường** để ứng dụng có cơ hội hỏi lưu tài liệu.
- Dùng **Kết thúc** khi ứng dụng bị treo. Thao tác này có thể làm mất dữ liệu chưa lưu.
- Thêm ứng dụng cần giữ lại vào danh sách loại trừ trước khi dùng **Kết thúc tất cả**. Thao tác này áp dụng cả với ứng dụng nằm ngoài kết quả tìm kiếm.

EndTask hỗ trợ tiếng Việt và tiếng Anh. Cài đặt được lưu tại `%APPDATA%\EndTask\settings.json`.

## Biên dịch trên Windows

Cần Rust 1.95 trở lên với toolchain MSVC, Visual Studio Build Tools có bộ công cụ C++ cho desktop và Windows SDK.

Mở PowerShell và chạy các lệnh sau.

```powershell
git clone https://github.com/tuyennd9/EndTask.git
cd EndTask
.\build.bat
.\run.bat
```

Sau khi biên dịch, bạn có thể chạy trực tiếp `dist\EndTask.exe`.

## Kiểm thử

Chạy trong phiên Windows có giao diện desktop. Các bài kiểm thử tích hợp tự tạo và đóng cửa sổ thử nghiệm.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -- --test-threads=1
```
