# QCTaskManager

Đọc [PLAN.md](PLAN.md) mục A4, B1 đến B4 và giai đoạn đang làm (mục B9) trước khi viết code.

## Luật chính (đủ ở mục B1)
- Nhẹ và nhanh hơn Task Manager đứng trên mọi tính năng. Không báo "nhẹ hơn" khi chưa đo trên máy đích.
- Mỗi lần chỉ làm một giai đoạn; đạt hết tiêu chí mới sang giai đoạn sau.
- App chỉ đọc, trừ các hành động ở mục B6, B8a, B8b. Đóng tiến trình chỉ nằm trong `src/act/`. Không kết nối mạng, không chạy ngầm.
- Không thử đóng app, đổi cài đặt hay thay `taskmgr.exe` trên máy chủ dự án; chỉ làm trên máy ảo.
- Không đoán API: tra tài liệu Microsoft, hoặc ghi `// CHƯA XÁC MINH` và không bật.
- Đọc lỗi thì hiện "Không đọc được", không hiện 0.
- Chỉ dùng crate `windows`. Không `unwrap()`/`expect()` trên dữ liệu hệ thống. Mỗi `unsafe` có `// SAFETY:`.
- Giao diện, thông báo, CHANGELOG bằng tiếng Việt dễ hiểu. Người dùng không biết lập trình.
- Chỉ báo "xong" khi có kết quả kiểm tra thật.
- **Repo công khai:** trước mỗi lần đẩy, rà code, ảnh, kết quả đo và commit: không có tên thật, email, đường dẫn thư mục người dùng, token, tên repo riêng tư. Commit bằng email `noreply` của GitHub.

## Lệnh (trên Windows)
```
cargo fmt --check
cargo clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings
cargo test --target x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc
powershell scripts/so-voi-taskmgr.ps1 -Nhanh
```
Trên Linux kiểm tra bằng `cargo clippy --target x86_64-pc-windows-gnu --all-targets`; bài thử Windows dựa vào CI.

## Phát hành
Tăng version trong `Cargo.toml`, ghi `CHANGELOG.md`, gộp vào `main`, rồi tạo tag `vX.Y.Z`: CI đưa file zip và mã SHA-256 lên Releases. Dọn file tạm sau khi xong.
