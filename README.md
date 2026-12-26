# QCTaskManager

Trình quản lý tác vụ cho Windows 10, viết bằng Rust và Win32. Mục tiêu là nhẹ và nhanh hơn Task Manager có sẵn. Bản hiện tại có tám tab: Tiến trình, Hiệu năng, Khởi động, Người dùng, Chi tiết, Dịch vụ, Vì sao chậm và Tăng tốc. Bản 0.7.0 đo trên máy đích: mở nhanh hơn và dùng ít CPU, RAM hơn Task Manager ở mọi mục đã đo. App có thể đứng thay Task Manager của Windows; phần này mới thử trên máy ảo của GitHub.

- Kế hoạch: [PLAN.md](PLAN.md)
- Số đo: [docs/do-hieu-nang.md](docs/do-hieu-nang.md)
- Giấy phép: GPL-2.0-or-later

Cảm ơn dự án [WinRust](https://github.com/HuhDept/WinRust): phần "Vì sao chậm" học ý tưởng từ đó, không chép code.
