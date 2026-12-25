# Số đo hiệu năng

Cách đo ở mục B3 của [PLAN.md](../PLAN.md), script `scripts/so-voi-taskmgr.ps1`. Ghi cả lần thua.

## Máy đích, giai đoạn 0

QCTaskManager 0.1.0 mới là cửa sổ trống, chưa đọc số liệu gì. Bảng này chỉ cho biết con số phải vượt qua, **không** chứng minh app nhẹ hơn Task Manager.

Hai điểm yếu của lần đo CPU và RAM, đã sửa trong script:
- Task Manager trên máy này mở thẳng vào tab Hiệu năng nên bảng này thiếu thời gian "danh sách có dữ liệu"; bảng tốc độ mở bên dưới đo lại sau khi đổi tab mặc định sang Tiến trình. Số CPU và RAM từng tab không bị ảnh hưởng, vì script tự chuyển tab và kiểm tra lại trước khi đo.
- Đo CPU ngay sau khi dùng UI Automation với cùng cửa sổ, nên số của Task Manager có thể cao hơn thật. Giai đoạn 2 phải đo lại cả hai app bằng script mới.

Kết quả đo 25/12/2026 18:29
Windows build 19044, 2 nhân, 4 luồng, RAM 7.9 GB, 143 tiến trình
Máy đã bật 98 phút. Số lượt: 5, mỗi lần đo CPU 60 giây. Số đầu là số giữa, trong ngoặc là từng lượt.

| Chỉ số | Task Manager | QCTaskManager 0.1.0 |
|---|---|---|
| Mở: hiện cửa sổ (ms) | 59 (78; 59; 59; 62; 58) | 39 (34; 39; 38; 44; 40) |
| Mở: danh sách có dữ liệu (ms) | Không đo được | Chưa có |
| CPU, tab Tiến trình (% toàn máy) | 0.239 (0.247; 0.239; 0.236; 0.233; 0.24) | 0 (0; 0; 0; 0; 0) |
| CPU theo GetProcessTimes, tab Tiến trình (%) | 0.007 (0.007; 0.007; 0; 0.007; 0.007) | 0 (0; 0; 0; 0; 0) |
| RAM riêng, tab Tiến trình (MB) | 20.94 (20.55; 21.4; 20.94; 21.16; 20.88) | 1.11 (1.1; 1.11; 1.11; 1.11; 1.11) |
| CPU, tab Hiệu năng (% toàn máy) | 0.521 (0.575; 0.784; 0.509; 0.521; 0.509) | Chưa có |
| CPU theo GetProcessTimes, tab Hiệu năng (%) | 0.384 (0.391; 0.638; 0.384; 0.371; 0.378) | Chưa có |
| RAM riêng, tab Hiệu năng (MB) | 17.88 (18.5; 16.27; 19.18; 15.72; 17.88) | Chưa có |
| CPU, tab Chi tiết (% toàn máy) | 0.323 (0.39; 0.436; 0.306; 0.323; 0.311) | Chưa có |
| CPU theo GetProcessTimes, tab Chi tiết (%) | 0.046 (0.072; 0.137; 0.033; 0.046; 0.039) | Chưa có |
| RAM riêng, tab Chi tiết (MB) | 17.98 (19.36; 17.27; 19.38; 16.58; 17.98) | Chưa có |
| CPU, khi thu nhỏ (% toàn máy) | 0.281 (0.286; 0.281; 0.281; 0.274; 0.276) | 0 (0; 0; 0; 0; 0) |
| CPU theo GetProcessTimes, khi thu nhỏ (%) | 0 (0; 0; 0; 0; 0) | 0 (0; 0; 0; 0; 0) |
| File exe (MB) | 1.29 | 0.22 |

### Tốc độ mở, sau khi khởi động lại máy

Kết quả đo 25/12/2026 18:44 (chỉ tốc độ mở)
Windows build 19044, 2 nhân, 4 luồng, RAM 7.9 GB, 129 tiến trình
Máy đã bật 1 phút. Số lượt: 5, mỗi lần đo CPU 60 giây. Số đầu là số giữa, trong ngoặc là từng lượt.

| Chỉ số | Task Manager | QCTaskManager 0.1.0 |
|---|---|---|
| Lần đầu sau khi bật máy: hiện cửa sổ (ms) | 125 (125) | 85 (85) |
| Lần đầu sau khi bật máy: danh sách có dữ liệu (ms) | 630 (630) | Chưa có |
| Mở lại: hiện cửa sổ (ms) | 55 (52; 66; 49; 55; 63) | 32 (30; 28; 32; 36; 39) |
| Mở lại: danh sách có dữ liệu (ms) | 468 (464; 493; 458; 468; 486) | Chưa có |
| File exe (MB) | 1.29 | 0.22 |

## Máy đích, giai đoạn 2

QCTaskManager 0.3.0 có tab Tiến trình. Bản đo ngắn: 3 lượt, mỗi lần đo CPU 10 giây, thay vì 5 lượt và 60 giây.

- **Thắng:** CPU và RAM ở tab Tiến trình, CPU khi thu nhỏ. Ở cả ba chỉ số, lượt tệ nhất của QCTaskManager vẫn tốt hơn lượt tốt nhất của Task Manager.
- **Thua:** thời gian hiện cửa sổ, 78 ms so với 57 ms. Mục B3 không bắt buộc chỉ số này.
- **Thời gian danh sách có dữ liệu:** lần này không đo đủ cho Task Manager do lỗi script (đếm nhầm danh sách của tab khác, đã sửa). So với lần đo mở lại trước đó của Task Manager trên cùng máy là 468 ms, trong đó cách dò có thể chiếm tới 144 ms, thì 107 ms (chậm nhất 163 ms) vẫn nhanh hơn. Hai số này không đo cùng lúc.
- **Chưa đo:** lần mở đầu tiên sau khi bật máy.

Kết quả đo 25/12/2026 20:17
Windows build 19044, 2 nhân, 4 luồng, RAM 7.9 GB, 144 tiến trình
Máy đã bật 94 phút. Số lượt: 3, mỗi lần đo CPU 10 giây. Số đầu là số giữa, trong ngoặc là từng lượt.

| Chỉ số | Task Manager | QCTaskManager 0.3.0 |
|---|---|---|
| Mở lại: hiện cửa sổ (ms) | 57 (70; 57; 54) | 78 (99; 78; 69) |
| Mở lại: danh sách có dữ liệu (ms) | Không đo được | 107 (163; 100; 107) |
| Mở lại: danh sách có dữ liệu, sớm nhất có thể (ms) | Không đo được | 79 (100; 79; 70) |
| CPU, tab Tiến trình (% toàn máy) | 0.366 (0.848; 0.366; 0.263) | 0.1 (0.159; 0.1; 0.098) |
| CPU theo GetProcessTimes, tab Tiến trình (%) | 0.078 (0.741; 0.078; 0) | 0 (0.195; 0; 0) |
| RAM riêng, tab Tiến trình (MB) | 20.32 (20.91; 20.32; 19.14) | 5.89 (6.13; 5.89; 5.86) |
| CPU, tab Hiệu năng (% toàn máy) | 0.564 (0.907; 0.564; 0.522) | Chưa có |
| CPU theo GetProcessTimes, tab Hiệu năng (%) | 0.391 (0.703; 0.39; 0.391) | Chưa có |
| RAM riêng, tab Hiệu năng (MB) | 19.57 (21.43; 19.57; 17.93) | Chưa có |
| CPU, tab Chi tiết (% toàn máy) | 0.388 (0.919; 0.388; 0.336) | Chưa có |
| CPU theo GetProcessTimes, tab Chi tiết (%) | 0.039 (0.819; 0.039; 0.039) | Chưa có |
| RAM riêng, tab Chi tiết (MB) | 20.26 (21.91; 20.26; 19.08) | Chưa có |
| CPU, khi thu nhỏ (% toàn máy) | 0.29 (0.396; 0.286; 0.29) | 0.001 (0.003; 0.001; 0.001) |
| CPU theo GetProcessTimes, khi thu nhỏ (%) | 0 (0.078; 0; 0) | 0 (0; 0; 0) |
| Mở lại: riêng một lần dò khi đã mở xong (ms) | 144 (144; 136) | Chưa có |
| File exe (MB) | 1.29 | 0.49 |
