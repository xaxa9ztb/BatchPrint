# BatchPrint

Công cụ portable cho Windows để **in nhiều file cùng lúc**, mỗi file có máy in và cài đặt in riêng.
Viết bằng Rust, chỉ **1 file `BatchPrint.exe` khoảng 700 KB**, không cần cài đặt, không cần .NET hay thư viện ngoài.
Chạy trên Windows 10 / 11 (64-bit).

**Tải về:** xem mục [Releases](../../releases) – tải `BatchPrint.exe` hoặc file `.zip`.

## Tính năng
- Kéo thả file/thư mục vào cửa sổ (hoặc vào biểu tượng exe), hay bấm Thêm file / Thêm thư mục (lấy cả thư mục con).
- Mỗi file chọn riêng: **máy in, số bản, khổ giấy** (A3/A4/A5/B4/B5/Letter/Legal), **hướng** (tự động/dọc/ngang),
  **in 2 mặt** (lật cạnh dài/ngắn), **màu/đen trắng**, **co giãn** (vừa trang/chỉ thu nhỏ/kích thước thực), **khoảng trang** (VD `1-3,5,8-`).
- Chọn nhiều dòng (Ctrl/Shift) rồi chỉnh ở khung bên phải để áp dụng hàng loạt; nút "Áp dụng cho TẤT CẢ".
- **Thuộc tính máy in**: mở hộp thoại riêng của driver (khay giấy, chất lượng, loại giấy…), lưu riêng cho từng file.
- **Nút nhanh**: In màu, Đen trắng, 1 mặt, 2 mặt, A3, A4 cho các file đang chọn (Ctrl+A chọn tất cả).
- **Profile in**: lưu bộ cài đặt thành profile có tên, áp dụng cho nhiều file; lưu đè profile thì mọi file đang dùng nó được **đồng bộ**. Copy/Dán cài đặt giữa các file.
- **Xem trước bản in** đúng khổ giấy, hướng, lề máy in và màu.
- **Tự kiểm tra phiên bản mới** khi mở, bấm cập nhật là tải và thay exe rồi tự khởi động lại.
- Sắp xếp thứ tự in, dừng giữa chừng, trạng thái từng file, lưu/mở danh sách in (`.bpl`).
- In bằng dòng lệnh: `BatchPrint.exe file1.pdf file2.docx --printer="Tên máy in" --print` (in xong tự thoát, kết quả ghi vào `BatchPrint.log`).

Cài đặt và profile lưu trong `BatchPrint.json` cạnh file exe (portable). Nếu repo để riêng tư, điền `github_token`
(token chỉ đọc) vào file này để chức năng cập nhật hoạt động.

## Định dạng hỗ trợ
| Loại | Cách in |
|---|---|
| PDF | Thư viện PDF có sẵn của Windows 10/11, không cần Adobe |
| Ảnh JPG, PNG, BMP, GIF, TIFF (nhiều trang) | Trực tiếp (WIC), tự xoay theo EXIF |
| TXT, LOG, CSV | Trực tiếp (UTF-8, UTF-16 hoặc Windows-1258) |
| Word, Excel, PowerPoint | Có Microsoft Office: in dạng vector qua XPS (nhanh như in từ Word; Office chỉ mở một lần cho cả đợt, file sau được chuyển đổi trong lúc file trước đang in). In theo khoảng trang hoặc không có Office: chuyển sang PDF (Office **hoặc** LibreOffice, có thể đặt `LibreOfficePortable` cạnh file exe) |
| XPS, OXPS | Gửi thẳng tới máy in |

## Build
Trên Windows (cần [Rust](https://rustup.rs)):
```
cargo build --release
```
Trên Linux (biên dịch chéo):
```
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64
cargo build --release --target x86_64-pc-windows-gnu
```

## Phát hành
Mỗi lần đẩy code lên `main`, GitHub Actions tự build exe. Muốn ra bản mới: tăng `version` trong `Cargo.toml`,
workflow sẽ tự tạo release `vX.Y.Z` kèm `BatchPrint.exe`.
