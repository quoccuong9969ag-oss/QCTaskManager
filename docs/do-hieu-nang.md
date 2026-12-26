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

### Tốc độ mở, sau khi sửa

Bản này hiện khung cửa sổ trước, vẽ danh sách, rồi mới kích hoạt cửa sổ. Bộ đo dò cửa sổ liên tục, không ngủ giữa hai lần như bảng trên.

- **Hiện cửa sổ:** 33 ms so với 55 ms. Lượt chậm nhất của QCTaskManager (37 ms) nhanh hơn lượt nhanh nhất của Task Manager (53 ms).
- **Danh sách có dữ liệu:** 114 ms so với 476 ms. Một lần dò Task Manager tốn khoảng 210 ms; trừ hết phần này thì Task Manager vẫn cần khoảng 266 ms.
- **Chưa đo:** lần mở đầu tiên sau khi bật máy.

Kết quả đo 25/12/2026 22:43 (chỉ tốc độ mở)
Windows build 19044, 2 nhân, 4 luồng, RAM 7.9 GB, 138 tiến trình
Máy đã bật 13 phút. Số lượt: 15, mỗi lần đo CPU 60 giây. Số đầu là số giữa, trong ngoặc là từng lượt.

| Chỉ số | Task Manager | QCTaskManager 0.3.0 |
|---|---|---|
| Mở lại: hiện cửa sổ (ms) | 55 (56; 54; 54; 55; 56; 56; 53; 58; 56; 56; 54; 55; 54; 55; 54) | 33 (34; 34; 34; 33; 33; 33; 37; 33; 32; 33; 33; 33; 33; 33; 33) |
| Mở lại: danh sách có dữ liệu (ms) | 476 (490; 502; 471; 475; 480; 490; 470; 478; 466; 471; 475; 472; 476; 495; 478) | 114 (125; 90; 91; 92; 92; 109; 117; 115; 114; 116; 90; 111; 122; 119; 119) |
| Mở lại: danh sách có dữ liệu, sớm nhất có thể (ms) | 55 (56; 54; 54; 55; 56; 56; 53; 58; 56; 56; 54; 55; 54; 55; 54) | 34 (36; 34; 34; 33; 33; 35; 39; 35; 34; 35; 33; 34; 34; 35; 35) |
| Mở lại: riêng một lần dò khi đã mở xong (ms) | 210 (233; 212; 211; 220; 206; 205; 213; 220; 208; 210; 213; 207; 205; 163; 210) | Chưa có |
| File exe (MB) | 1.29 | 0.5 |

QCTaskManager thắng 2 chỉ số, thua 0.

Từng khâu lúc mở QCTaskManager, tính từ khi Windows tạo tiến trình:

```
   17.3 ms  Windows nạp xong app
   45.8 ms  Tạo cửa sổ
   56.9 ms  Hiện khung
   84.2 ms  Tạo tab, danh sách, ô tìm
   99.6 ms  Phông, sắp chỗ
  101.2 ms  Lấy danh sách đã đọc
  127.5 ms  Vẽ lần đầu
  158.1 ms  Kích hoạt
  158.3 ms  Danh sách có dữ liệu
```

## Máy đích, giai đoạn 6

QCTaskManager 0.7.0 có đủ bảy tab. Bản đo ngắn khoảng 5 phút: 2 lượt, mỗi lần đo CPU 5 giây, thay vì 5 lượt và 60 giây như mục B3.

- **Thắng cả 15 chỉ số so được.** Ở từng chỉ số, lượt tệ nhất của QCTaskManager vẫn tốt hơn lượt tốt nhất của Task Manager. Với 2 lượt, script lấy số cao hơn làm số giữa cho cả hai app.
- **Danh sách có dữ liệu:** 141 ms so với 644 ms. Một lần dò Task Manager tốn khoảng 133 ms; trừ hết phần này thì Task Manager vẫn cần khoảng 511 ms.
- **RAM so với 0.3.0:** tab Tiến trình 6,39 MB, trước là 5,89 MB, tăng 8%.
- **Không có gì để so:** tab Vì sao chậm, vì Task Manager không có tab này.
- **Chưa đo:** lần mở đầu tiên sau khi bật máy; dùng liên tục 2 giờ.

Kết quả đo 26/12/2026 13:37
Windows build 19044, 2 nhân, 4 luồng, RAM 7.9 GB, 140 tiến trình
Máy đã bật 14 phút. Số lượt: 2, mỗi lần đo CPU 5 giây. Số đầu là số giữa, trong ngoặc là từng lượt.

| Chỉ số | Task Manager | QCTaskManager 0.7.0 |
|---|---|---|
| Mở lại: hiện cửa sổ (ms) | 100 (51; 100) | 40 (34; 40) |
| Mở lại: danh sách có dữ liệu (ms) | 644 (539; 644) | 141 (134; 141) |
| Mở lại: danh sách có dữ liệu, sớm nhất có thể (ms) | 100 (51; 100) | 41 (36; 41) |
| Mở lại: riêng một lần dò khi đã mở xong (ms) | 133 (133; 126) | Chưa có |
| CPU, tab Tiến trình (% toàn máy) | 0.532 (0.532; 0.415) | 0.132 (0.132; 0.127) |
| CPU theo GetProcessTimes, tab Tiến trình (%) | 0.312 (0.312; 0.156) | 0 (0; 0) |
| RAM riêng, tab Tiến trình (MB) | 19.6 (19.6; 18.78) | 6.39 (6.05; 6.39) |
| CPU, tab Hiệu năng (% toàn máy) | 0.563 (0.563; 0.532) | 0.258 (0.257; 0.258) |
| CPU theo GetProcessTimes, tab Hiệu năng (%) | 0.39 (0.39; 0.389) | 0 (0; 0) |
| RAM riêng, tab Hiệu năng (MB) | 19.41 (19.41; 17.61) | 6.51 (6.3; 6.51) |
| CPU, tab Người dùng (% toàn máy) | 0.203 (0.19; 0.203) | 0.093 (0.093; 0.081) |
| CPU theo GetProcessTimes, tab Người dùng (%) | 0 (0; 0) | 0 (0; 0) |
| RAM riêng, tab Người dùng (MB) | 19.54 (19.54; 18.25) | 7.14 (7.04; 7.14) |
| CPU, tab Chi tiết (% toàn máy) | 0.356 (0.351; 0.356) | 0.129 (0.129; 0.121) |
| CPU theo GetProcessTimes, tab Chi tiết (%) | 0 (0; 0) | 0 (0; 0) |
| RAM riêng, tab Chi tiết (MB) | 21.04 (21.04; 19.78) | 7.37 (6.89; 7.37) |
| CPU, tab Dịch vụ (% toàn máy) | 0.237 (0.237; 0.221) | 0.089 (0.087; 0.089) |
| CPU theo GetProcessTimes, tab Dịch vụ (%) | 0 (0; 0) | 0 (0; 0) |
| RAM riêng, tab Dịch vụ (MB) | 21.06 (21.06; 19.95) | 7.41 (7.14; 7.41) |
| CPU, tab Khởi động (% toàn máy) | 0.254 (0.254; 0.23) | 0.06 (0.06; 0.057) |
| CPU theo GetProcessTimes, tab Khởi động (%) | 0 (0; 0) | 0 (0; 0) |
| RAM riêng, tab Khởi động (MB) | 21.3 (21.3; 19.97) | 7.09 (6.64; 7.09) |
| CPU, khi thu nhỏ (% toàn máy) | 0.287 (0.287; 0.276) | 0 (0; 0) |
| CPU theo GetProcessTimes, khi thu nhỏ (%) | 0 (0; 0) | 0 (0; 0) |
| CPU, tab Vì sao chậm (% toàn máy) | Chưa có | 0.049 (0.049; 0.047) |
| CPU theo GetProcessTimes, tab Vì sao chậm (%) | Chưa có | 0 (0; 0) |
| RAM riêng, tab Vì sao chậm (MB) | Chưa có | 7.34 (7.34; 7.33) |
| File exe (MB) | 1.29 | 0.97 |

QCTaskManager thắng 15 chỉ số, thua 0.

## Máy đích, giai đoạn 9

### Lần mở đầu tiên sau khi bật máy

- **Thua:** thời gian hiện cửa sổ, 157 ms so với 92 ms, mỗi app một lần. Mục B3 không bắt buộc chỉ số này, nhưng chủ dự án yêu cầu tốc độ mở phải thắng.
- **Thắng:** danh sách có dữ liệu, 259 ms so với 606 ms.
- **Cách đo chưa công bằng:** script luôn mở QCTaskManager trước. Trên máy ảo, sau khi xóa bộ nhớ đệm file, app nào mở trước cũng chậm hơn nhiều lần app mở ngay sau đó. Script mới đo hai lượt bật máy, mỗi lượt một app được mở trước.
- **App đã sửa sau lần đo này:** luồng đọc số liệu và biểu tượng chỉ nạp sau khi cửa sổ đã hiện.

Kết quả đo 26/12/2026 16:16 (chỉ tốc độ mở)
Windows build 19044, 2 nhân, 4 luồng, RAM 7.9 GB, 124 tiến trình
Máy đã bật 1 phút. Số lượt: 2, mỗi lần đo CPU 60 giây. Số đầu là số giữa, trong ngoặc là từng lượt.

| Chỉ số | Task Manager | QCTaskManager 1.0.0 |
|---|---|---|
| Lần đầu sau khi bật máy: hiện cửa sổ (ms) | 92 (92) | 157 (157) |
| Lần đầu sau khi bật máy: danh sách có dữ liệu (ms) | 606 (606) | 259 (259) |
| Lần đầu sau khi bật máy: danh sách có dữ liệu, sớm nhất có thể (ms) | 92 (92) | 157 (157) |
| Lần đầu sau khi bật máy: riêng một lần dò khi đã mở xong (ms) | 124 (124) | Chưa có |
| Mở lại: hiện cửa sổ (ms) | 51 (50; 51) | 34 (33; 34) |
| Mở lại: danh sách có dữ liệu (ms) | 443 (441; 443) | 118 (118; 110) |
| Mở lại: danh sách có dữ liệu, sớm nhất có thể (ms) | 51 (50; 51) | 35 (35; 35) |
| Mở lại: riêng một lần dò khi đã mở xong (ms) | 115 (115; 114) | Chưa có |
| File exe (MB) | 1.29 | 1.15 |

QCTaskManager thắng 3 chỉ số, thua 1: Lần đầu sau khi bật máy: hiện cửa sổ (ms).

### Lần mở đầu tiên, sau khi sửa app và cách đo

Đo trên bản phát hành 1.0.0. Thắng 6, thua 0. Khi mở trước, cửa sổ hiện sau 99 ms so với 213 ms, danh sách có dữ liệu sau 203 ms so với 885 ms. Mỗi app chỉ có một lần cho mỗi vị trí.

Kết quả đo 26/12/2026 17:08 (chỉ tốc độ mở)
Windows build 19044, 2 nhân, 4 luồng, RAM 7.9 GB, 129 tiến trình
Máy đã bật 1 phút. Số lượt: 2 lần bật máy, mỗi lần mở lại 2 lượt. Số đầu là số giữa, trong ngoặc là từng lượt.

| Chỉ số | Task Manager | QCTaskManager 1.0.0 |
|---|---|---|
| Lần đầu sau khi bật máy, mở trước: hiện cửa sổ (ms) | 213 (213) | 99 (99) |
| Lần đầu sau khi bật máy, mở trước: danh sách có dữ liệu (ms) | 885 (885) | 203 (203) |
| Lần đầu sau khi bật máy, mở trước: danh sách có dữ liệu, sớm nhất có thể (ms) | 213 (213) | 99 (99) |
| Lần đầu sau khi bật máy, mở sau: hiện cửa sổ (ms) | 148 (148) | 45 (45) |
| Lần đầu sau khi bật máy, mở sau: danh sách có dữ liệu (ms) | 697 (697) | 160 (160) |
| Lần đầu sau khi bật máy, mở sau: danh sách có dữ liệu, sớm nhất có thể (ms) | 148 (148) | 47 (47) |
| Lần đầu sau khi bật máy, mở sau: riêng một lần dò khi đã mở xong (ms) | 119 (119) | Chưa có |
| Mở lại: hiện cửa sổ (ms) | 51 (49; 51; 52; 49) | 31 (31; 35; 31; 31) |
| Mở lại: danh sách có dữ liệu (ms) | 473 (531; 473; 458; 462) | 106 (106; 113; 105; 103) |
| Mở lại: danh sách có dữ liệu, sớm nhất có thể (ms) | 51 (49; 51; 52; 49) | 33 (33; 37; 32; 33) |
| Mở lại: riêng một lần dò khi đã mở xong (ms) | 119 (119; 117; 118; 120) | Chưa có |
| Lần đầu sau khi bật máy, mở trước: riêng một lần dò khi đã mở xong (ms) | 119 (119) | Chưa có |
| File exe (MB) | 1.29 | 1.15 |

QCTaskManager thắng 6 chỉ số, thua 0.

### Các chỉ số khi máy đang dùng

Thắng 15, thua 0. Bản đo ngắn: 2 lượt, mỗi lần đo CPU 5 giây.

Kết quả đo 26/12/2026 16:21
Windows build 19044, 2 nhân, 4 luồng, RAM 7.9 GB, 125 tiến trình
Máy đã bật 6 phút. Số lượt: 2, mỗi lần đo CPU 5 giây. Số đầu là số giữa, trong ngoặc là từng lượt.

| Chỉ số | Task Manager | QCTaskManager 1.0.0 |
|---|---|---|
| Mở lại: hiện cửa sổ (ms) | 55 (52; 55) | 34 (34; 33) |
| Mở lại: danh sách có dữ liệu (ms) | 462 (462; 418) | 119 (119; 104) |
| Mở lại: danh sách có dữ liệu, sớm nhất có thể (ms) | 55 (52; 55) | 35 (35; 34) |
| Mở lại: riêng một lần dò khi đã mở xong (ms) | 118 (116; 118) | Chưa có |
| CPU, tab Tiến trình (% toàn máy) | 0.562 (0.562; 0.301) | 0.119 (0.119; 0.101) |
| CPU theo GetProcessTimes, tab Tiến trình (%) | 0.39 (0.39; 0.078) | 0 (0; 0) |
| RAM riêng, tab Tiến trình (MB) | 18.41 (16.05; 18.41) | 6.35 (6.35; 6.3) |
| CPU, tab Hiệu năng (% toàn máy) | 0.5 (0.5; 0.479) | 0.248 (0.248; 0.246) |
| CPU theo GetProcessTimes, tab Hiệu năng (%) | 0.391 (0.391; 0.389) | 0 (0; 0) |
| RAM riêng, tab Hiệu năng (MB) | 18.38 (16.42; 18.38) | 6.56 (6.56; 6.46) |
| CPU, tab Người dùng (% toàn máy) | 0.139 (0.139; 0.135) | 0.071 (0.069; 0.071) |
| CPU theo GetProcessTimes, tab Người dùng (%) | 0 (0; 0) | 0 (0; 0) |
| RAM riêng, tab Người dùng (MB) | 18.51 (16.57; 18.51) | 7.2 (7.2; 7.15) |
| CPU, tab Chi tiết (% toàn máy) | 0.423 (0.271; 0.423) | 0.116 (0.109; 0.116) |
| CPU theo GetProcessTimes, tab Chi tiết (%) | 0.156 (0; 0.156) | 0 (0; 0) |
| RAM riêng, tab Chi tiết (MB) | 19.82 (17.1; 19.82) | 7.38 (7.38; 5.19) |
| CPU, tab Dịch vụ (% toàn máy) | 0.206 (0.206; 0.192) | 0.127 (0.127; 0.119) |
| CPU theo GetProcessTimes, tab Dịch vụ (%) | 0 (0; 0) | 0 (0; 0) |
| RAM riêng, tab Dịch vụ (MB) | 19.86 (17.26; 19.86) | 7.18 (7.18; 5.29) |
| CPU, tab Khởi động (% toàn máy) | 0.218 (0.218; 0.187) | 0.053 (0.053; 0.047) |
| CPU theo GetProcessTimes, tab Khởi động (%) | 0 (0; 0) | 0 (0; 0) |
| RAM riêng, tab Khởi động (MB) | 19.89 (17.29; 19.89) | 7.15 (7.15; 7.1) |
| CPU, khi thu nhỏ (% toàn máy) | 0.417 (0.417; 0.235) | 0 (0; 0) |
| CPU theo GetProcessTimes, khi thu nhỏ (%) | 0.078 (0.078; 0) | 0 (0; 0) |
| CPU, tab Vì sao chậm (% toàn máy) | Chưa có | 0.045 (0.045; 0.043) |
| CPU theo GetProcessTimes, tab Vì sao chậm (%) | Chưa có | 0 (0; 0) |
| RAM riêng, tab Vì sao chậm (MB) | Chưa có | 7.32 (7.32; 5.28) |
| CPU, tab Tăng tốc (% toàn máy) | Chưa có | 0.063 (0.063; 0.042) |
| CPU theo GetProcessTimes, tab Tăng tốc (%) | Chưa có | 0 (0; 0) |
| RAM riêng, tab Tăng tốc (MB) | Chưa có | 7.52 (7.52; 5.28) |
| File exe (MB) | 1.29 | 1.15 |

QCTaskManager thắng 15 chỉ số, thua 0.
