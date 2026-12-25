# QCTaskManager

Trình quản lý tác vụ cho Windows 10, viết bằng Rust và Win32. Mục tiêu là nhẹ và nhanh hơn Task Manager có sẵn. Bản hiện tại mới có tab Tiến trình (chỉ xem): trên máy đích, tab này dùng ít CPU và RAM hơn Task Manager, nhưng cửa sổ hiện ra chậm hơn khoảng 20 ms.

- Kế hoạch: [PLAN.md](PLAN.md)
- Số đo: [docs/do-hieu-nang.md](docs/do-hieu-nang.md)
- Giấy phép: GPL-2.0-or-later

Cảm ơn dự án [WinRust](https://github.com/HuhDept/WinRust): phần "Vì sao chậm" học ý tưởng từ đó, không chép code.
