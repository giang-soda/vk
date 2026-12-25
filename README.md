# Soda - Sổ theo dõi thư bảo lãnh

Ứng dụng Windows quản lý thư bảo lãnh và nhắc hạn qua email, toast và cửa sổ luôn nổi.
Tauri 2 (Rust), React, SQLite.

## Nơi lưu dữ liệu

- Thư mục cài đặt mặc định: `%LOCALAPPDATA%\Soda - Sổ theo dõi thư bảo lãnh\`, file chạy là `thongbaobaolanh.exe`. Cài theo từng người dùng Windows nên không cần quyền quản trị. Thư mục này không chứa dữ liệu.
- Dữ liệu: `%APPDATA%\vn.sotheodoi.thubaolanh\du-lieu.db`. Để sao lưu hoặc chuyển máy: thoát app ở cả hai máy rồi chép file này; mật khẩu email phải nhập lại ở máy mới.
- Bản sao tự tạo trước khi nâng cấp cấu trúc dữ liệu: `du-lieu-truoc-nang-cap-<ngày>-<giờ>.db`, cùng thư mục với `du-lieu.db`. App không tự xóa file này.
- Mật khẩu ứng dụng email: Windows Credential Manager, mục `SoTheoDoiThuBaoLanh`.
- Tự khởi động: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, giá trị `SoTheoDoiThuBaoLanh`.
- Bấm vào toast mở liên kết `soda-baolanh:mo/<id>`, đăng ký ở `HKCU\Software\Classes\soda-baolanh`.
- Tự mở lại: tác vụ `SoTheoDoiThuBaoLanh` trong Task Scheduler, chạy mỗi 15 phút.

## Quy tắc nhắc

- Lịch được quét mỗi 30 giây (`src-tauri/src/scheduler.rs`). Máy tắt lúc đến giờ thì nhắc ngay khi app chạy lại.
- Nhiều lần nhắc của cùng một thư bị lỡ thì chỉ nhắc lần mới nhất, với số ngày còn lại tính theo hôm nay.
- Mốc đã qua ngay lúc lưu bản ghi thì bỏ qua.
- Email và cửa sổ nhắc có trạng thái riêng. Email lỗi được gửi lại sau 1, 5, 15, 30 phút, rồi mỗi giờ, tối đa khoảng 7 ngày app chạy (đếm theo số lần thử, thời gian tắt máy không tính).
- Cột "Ngày nhắc gia hạn" là ngày giờ của lần nhắc sắp tới trong lịch nhắc. Trong file Excel, cột này chứa một lần nhắc; các lần còn lại nằm ở cột "Lịch nhắc thêm", cách nhau bằng dấu `;`. Chỉ có ngày thì nhắc lúc 9h.
- Xóa là chuyển sang bảng `luu_tru` và ngừng nhắc. Giữ 30 ngày để khôi phục, sau đó tự xóa hẳn. Mốc nhắc trôi qua trong lúc đã xóa thì khôi phục không nhắc bù.
- Trang Danh mục quản lý giá trị được chọn trong form (`src-tauri/src/db/category.rs`). Giá trị đang có thư dùng, kể cả thư đã xóa, thì không xóa được. Nhập Excel có giá trị mới thì báo trước rồi thêm vào danh mục. Thư chỉ giữ id của giá trị (bảng `thu_gia_tri`), nên đổi tên không phải sửa từng thư.
- HĐ hết hạn là HĐ có ngày hết hạn trước hôm nay; đúng ngày hết hạn vẫn tính là còn hạn.

## Ra phiên bản mới

1. Tăng `version` trong `src-tauri/tauri.conf.json`. Trang Trợ giúp tự hiện số này.
2. Chạy `npm run app:build`.
3. Chạy bộ cài mới trên máy đã cài. Giữ nguyên `identifier` và `productName`, nếu không app mới sẽ không nhận dữ liệu hoặc bản cài cũ.

Bộ cài luôn ghi đè bản cũ, không hỏi gỡ. Mẫu bộ cài là `src-tauri/installer.nsi`, lấy từ tauri-cli 2.13.1 và chỉ bỏ trang hỏi đó, nên phiên bản `@tauri-apps/cli` được ghim trong `package.json`.

## Đổi cấu trúc dữ liệu

Phiên bản cấu trúc nằm trong `PRAGMA user_version` của file dữ liệu. Muốn đổi cấu trúc thì tăng `SCHEMA_VERSION` và thêm một bước vào `migrate` (`src-tauri/src/db/schema.rs`). Mỗi file chỉ chạy mỗi bước một lần, ở lần mở app đầu tiên sau khi cập nhật, và được sao lưu trước đó. Bản app cũ không mở được file đã nâng cấp; muốn quay lại thì dùng bản sao.

Thêm danh mục mới không cần đổi cấu trúc: thêm một mục vào `FIELDS` (`src-tauri/src/db/category.rs`), rồi thêm ô `CategoryInput` trong form và cột trong danh sách.

## Phát triển

Cần Node.js, Rust (`x86_64-pc-windows-gnu` cùng MinGW-w64, hoặc bản MSVC cùng Visual Studio Build Tools).

```
npm install
npm run app:dev      # chạy thử, dữ liệu nằm riêng trong thư mục con "dev"
npm run app:build    # tạo bộ cài trong thư mục bo-cai
cd src-tauri && cargo test
```
