# BatchPrint (portable)

Công cụ Windows để in nhiều file cùng lúc, mỗi file có máy in và cài đặt in riêng.
Chỉ 1 file `BatchPrint.exe`, không cần cài đặt, không cần cài .NET. Chạy trên Windows 10 (1809+) / 11, 64-bit.

## Tính năng
- Kéo thả file/thư mục, hoặc Thêm file / Thêm thư mục (lấy cả thư mục con).
- Mỗi file chọn riêng: máy in, số bản, khổ giấy (A3/A4/A5/B4/B5/Letter/Legal), hướng (tự động/dọc/ngang),
  in 2 mặt (cạnh dài/cạnh ngắn), màu/đen trắng, co giãn (vừa trang/chỉ thu nhỏ/kích thước thực), khoảng trang (VD `1-3,5,8-`).
- Chọn nhiều dòng (Ctrl/Shift) rồi chỉnh ở bảng bên phải để áp dụng hàng loạt; nút "Áp dụng cho TẤT CẢ".
- "Thuộc tính máy in": mở hộp thoại riêng của driver (khay giấy, chất lượng, kiểu giấy…), lưu riêng cho từng file.
- Xem trước, sắp xếp thứ tự in, dừng giữa chừng, trạng thái từng file.
- Lưu / mở danh sách in (`.inds`) để dùng lại.

## Định dạng hỗ trợ
| Loại | Cách in |
|---|---|
| PDF | Thư viện PDF có sẵn của Windows, không cần Adobe |
| Ảnh JPG, PNG, BMP, GIF, TIFF (nhiều trang) | Trực tiếp |
| TXT, LOG, CSV | Trực tiếp (UTF-8 hoặc Windows-1258) |
| Word, Excel, PowerPoint (doc/docx/rtf/odt, xls/xlsx/ods, ppt/pptx/odp) | Cần Microsoft Office **hoặc** LibreOffice. Có thể đặt thư mục `LibreOfficePortable` cạnh file .exe |

## Build từ mã nguồn
Cần .NET 8 SDK:
```
dotnet publish -c Release -o out -p:DebugType=none
```
Kết quả: `out\BatchPrint.exe`.
