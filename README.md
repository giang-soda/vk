# Soda - Sổ theo dõi thư bảo lãnh

Ứng dụng Windows quản lý thư bảo lãnh và nhắc hạn qua email, toast và cửa sổ luôn nổi.
Tauri 2 (Rust), React, SQLite.

## Nơi lưu dữ liệu

- Dữ liệu: `%APPDATA%\vn.sotheodoi.thubaolanh\du-lieu.db`. Để sao lưu hoặc chuyển máy: thoát app ở cả hai máy rồi chép file này; mật khẩu email phải nhập lại ở máy mới.
- Mật khẩu ứng dụng email: Windows Credential Manager, mục `SoTheoDoiThuBaoLanh`.
- Tự khởi động: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, giá trị `SoTheoDoiThuBaoLanh`.
- Bấm vào toast mở liên kết `soda-baolanh:mo/<id>`, đăng ký ở `HKCU\Software\Classes\soda-baolanh`.
- Tự mở lại: tác vụ `SoTheoDoiThuBaoLanh` trong Task Scheduler, chạy mỗi 15 phút.

## Quy tắc nhắc

- Lịch được quét mỗi 30 giây (`src-tauri/src/lich.rs`). Máy tắt lúc đến giờ thì nhắc ngay khi app chạy lại.
- Nhiều lần nhắc của cùng một thư bị lỡ thì chỉ nhắc lần mới nhất, với số ngày còn lại tính theo hôm nay.
- Mốc đã qua ngay lúc lưu bản ghi thì bỏ qua.
- Email và cửa sổ nhắc có trạng thái riêng. Email lỗi được gửi lại sau 1, 5, 15, 30 phút, rồi mỗi giờ, tối đa 7 ngày.
- Cột "Ngày nhắc gia hạn" là ngày của lần nhắc sắp tới trong lịch nhắc. Khi nhập Excel, cột này thành một lần nhắc lúc 9h.
- Xóa là chuyển sang bảng `luu_tru` và ngừng nhắc. Giữ 30 ngày để khôi phục, sau đó tự xóa hẳn. Mốc nhắc trôi qua trong lúc đã xóa thì khôi phục không nhắc bù.
- HĐ hết hạn là HĐ có ngày hết hạn trước hôm nay; đúng ngày hết hạn vẫn tính là còn hạn.

## Ra phiên bản mới

1. Tăng `version` trong `src-tauri/tauri.conf.json`. Trang Cấu hình tự hiện số này.
2. Chạy `npm run app:build`.
3. Chạy bộ cài mới trên máy đã cài. Giữ nguyên `identifier` và `productName`, nếu không app mới sẽ không nhận dữ liệu hoặc bản cài cũ.

Bộ cài luôn ghi đè bản cũ, không hỏi gỡ. Mẫu bộ cài là `src-tauri/installer.nsi`, lấy từ tauri-cli 2.13.1 và chỉ bỏ trang hỏi đó, nên phiên bản `@tauri-apps/cli` được ghim trong `package.json`.

## Phát triển

Cần Node.js, Rust (`x86_64-pc-windows-gnu` cùng MinGW-w64, hoặc bản MSVC cùng Visual Studio Build Tools).

```
npm install
npm run app:dev      # chạy thử, dữ liệu nằm riêng trong thư mục con "dev"
npm run app:build    # tạo bộ cài trong thư mục bo-cai
cd src-tauri && cargo test
```
