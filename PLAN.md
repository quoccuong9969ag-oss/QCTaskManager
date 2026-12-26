# QCTaskManager: kế hoạch kỹ thuật

"App trước" trong file này là một app Windows khác của chủ dự án, viết cùng công nghệ; code cần dùng được chép sang đây.
Các mục A nhắc trong file là phần dành cho chủ dự án, chỉ mục A4 và A8 được chép vào repo.

## Mục A4: lựa chọn của chủ dự án

| Việc | Lựa chọn |
|---|---|
| Tên app | QCTaskManager |
| Yêu cầu số 1 | Nhẹ và nhanh hơn Task Manager |
| Thay Task Manager | Thay hẳn, giao diện tương tự, xóa `taskmgr.exe` gốc |
| Tab Lịch sử ứng dụng | Bỏ |
| Tab Tăng tốc | Có, gồm: nguồn hiệu năng cao, giảm hiệu ứng hình ảnh, tắt ghi hình game, tạm dừng Windows Update, tắt bảo vệ nhân Windows |
| Nơi build | GitHub, repo public |
| Giấy phép | GPL-2.0-or-later |
| Phạm vi 1.0.0 | Làm đủ, có nút đóng app |

## A8. Cách cứu khi không mở được Task Manager nào

Bấm phím Windows, gõ `cmd`, chuột phải **Command Prompt**, chọn **Run as administrator**, dán lần lượt hai dòng, mỗi dòng một lần Enter:

```
reg delete "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe" /v Debugger /f
sfc /scanfile=C:\Windows\System32\taskmgr.exe
```

Dòng đầu bỏ việc chuyển hướng (báo không tìm thấy thì bỏ qua). Dòng sau lấy lại file gốc từ kho của Windows. Cách này phải thử đạt trên máy ảo trước khi có nút xóa.

Taskbar cũng chết thì bấm Ctrl+Alt+Delete, chọn biểu tượng nguồn để khởi động lại máy. Nên chép hai dòng trên ra điện thoại.

---

# PHẦN B. DÀNH CHO AI VIẾT CODE

Người dùng gọi là "chủ dự án", không biết lập trình. Ký hiệu: **[WR]** là học từ WinRust, **[ĐX]** là đề xuất của kế hoạch này và đổi được, **[ĐO]** là mục tiêu cần đo, chưa phải kết quả.

## B1. Luật

0. **Nhẹ và nhanh hơn Task Manager là yêu cầu cao nhất, đứng trên mọi tính năng.** Tiêu chí ở mục B3. Tính năng làm rớt một dòng "bắt buộc" thì tối ưu, chuyển sang mặc định tắt, hoặc bỏ và báo chủ dự án. Không nới tiêu chí để cho qua. Không báo "nhẹ hơn" khi chưa có số đo trên máy đích.
1. Mỗi phiên làm **một** giai đoạn ở mục B9. Đạt hết tiêu chí mới sang giai đoạn sau.
2. App **chỉ đọc**, trừ đúng ba nhóm: các hành động liệt kê ở mục B6, thay và xóa Task Manager ở mục B8a, năm mục Tăng tốc ở mục B8b. Không tự làm việc nào trong đó khi người dùng chưa bấm. Không kết nối mạng, không chạy ngầm. Không thêm mục Tăng tốc mới khi chủ dự án chưa đồng ý, đặc biệt là loại trừ Defender, sửa hosts, chặn menu Start.
3. Mọi lệnh đóng tiến trình nằm trong `src/act/`. Thêm bài thử quét mã nguồn, báo lỗi nếu nơi khác gọi `TerminateProcess` hoặc gửi `WM_CLOSE` cho app khác (mẫu: `tests/delete_guard.rs` của app trước). Bài thử tương tự cho ghi registry và đổi cài đặt: chỉ được ở `src/tweak/`, `src/replace/` và `src/act/`.
4. Khi phát triển, chỉ đóng tiến trình do chính bài thử mở ra. Không thử trên app của chủ dự án. Việc xóa hay thay `taskmgr.exe` chỉ được thử trên máy ảo. Bài thử ghi registry chỉ chạy trên máy ảo GitHub, hoặc trên một khóa thử riêng trong `HKCU\Software\QCTaskManager\Test`; không đổi cài đặt thật của máy chủ dự án.
5. Không đoán API hay ý nghĩa một tiến trình. Tra tài liệu Microsoft; không tra được thì ghi `// CHƯA XÁC MINH`, không bật, và báo. Ngoại lệ duy nhất: hai lệnh `NtQuerySystemInformation` nêu ở mục B5, được bật khi bài thử đối chiếu ở đó đạt.
6. Đọc lỗi thì hiện "Không đọc được", **không hiện 0**. Số 0 giả làm kết luận sai.
7. Không `unwrap()`/`expect()` trên dữ liệu hệ thống. Mỗi `unsafe` có `// SAFETY:`. Handle bọc để tự đóng.
8. Chỉ thêm thư viện khi chủ dự án đồng ý. Bản đầu chỉ dùng crate `windows`.
9. Giao diện, thông báo và CHANGELOG bằng tiếng Việt dễ hiểu.
10. Chỉ báo "xong" khi có kết quả kiểm tra thật. Phần nào chưa thử thì nói rõ.
11. Phát hành theo `CLAUDE.md` ở gốc repo (version, CHANGELOG, tag, Release, dọn thư mục tạm). Kế hoạch này không thay quy tắc đó.
12. **Repo public.** Trước mỗi lần đẩy, rà cả code, `PLAN.md`, ảnh, file kết quả đo và lịch sử commit: không có tên thật, email, đường dẫn `C:\Users\...`, token, tên repo private. Commit bằng email `noreply` của GitHub. Code chép từ app trước cũng phải rà như vậy. Tạo repo public hoặc chuyển sang public là việc phải hỏi chủ dự án ngay trước khi làm.

## B2. Máy đích

| Mục | Giá trị |
|---|---|
| Windows | Windows 10 IoT Enterprise LTSC 2021 (21H2), 64-bit. Tối thiểu bản 2004, giống app trước |
| CPU | 2 nhân, 4 luồng, không có Turbo |
| RAM | 8 GB |
| Loại ổ đĩa | SSD (chủ dự án cho biết). App vẫn tự đọc loại ổ, không ghi cứng |

Hệ quả cần nhớ: CPU có 4 luồng nên một app đơn luồng chạy hết sức chỉ hiện **25%**. Ngưỡng CPU phải tính theo số luồng, không đặt cứng 50% hay 80%.

Ổ là SSD nên luật 7 (phản hồi chậm) mà hiện thường xuyên thì đáng chú ý, không coi là bình thường như HDD.

## B3. Hiệu năng: phải thắng Task Manager [ĐO]

| Chỉ số | Bắt buộc | Mục tiêu |
|---|---|---|
| Từ lúc gọi tới lúc danh sách có dữ liệu | Nhanh hơn Task Manager | ≤ 0,5 giây khi mở lại, ≤ 1 giây ở lần đầu sau khi bật máy |
| RAM riêng, tab Tiến trình | Ít hơn Task Manager | ≤ 50% của Task Manager và ≤ 15 MB |
| CPU khi mở, làm mới 1 giây, tab Tiến trình | Ít hơn Task Manager | ≤ 50% của Task Manager và ≤ 1% toàn máy |
| CPU khi mở, tab Hiệu năng và Chi tiết | Ít hơn cùng tab của Task Manager | ≤ 1% toàn máy |
| CPU khi thu nhỏ | Không nhiều hơn Task Manager | 0%, vì dừng đọc hẳn |
| Cuộn, đổi tab, sắp xếp | Không giật | Mỗi lần ≤ 50 ms |
| File exe | | ≤ 2 MB |

Mục tiêu là đích phấn đấu, chưa có số đo nào chứng minh. Cột "Bắt buộc" là điều kiện phát hành 1.0.0 và điều kiện bật thay Task Manager ở giai đoạn 7.

**Cách đo cho công bằng** (`scripts/so-voi-taskmgr.ps1`):
- Cùng máy đích, cùng cỡ cửa sổ, cùng tab, cùng tốc độ làm mới 1 giây (mức Normal của Task Manager), cùng lúc có số tiến trình như nhau.
- Đo xen kẽ hai app, mỗi app 5 lần, lấy số giữa. Lần đầu sau khi bật máy đo riêng.
- CPU lấy hiệu `QueryProcessCycleTime` trong 60 giây, ghi kèm số của `GetProcessTimes` để đối chiếu. Thử trên máy ảo ngày 25/12/2026: `GetProcessTimes` cho Task Manager 0% ở mọi tab trong 5 giây, vì nó đếm theo nấc 15,6 ms. RAM lấy `Working Set - Private`. Không lấy số do chính app hiển thị.
- Lúc mở: cả hai app đều tính tới khi danh sách có từ 5 dòng. Task Manager đếm bằng UI Automation, QCTaskManager đếm bằng `LVM_GETITEMCOUNT` rồi đợi vẽ xong, vì PowerShell không đọc được `SysListView32` qua UI Automation. Ghi kèm mốc sớm nhất có thể, để biết cách dò có làm Task Manager trông chậm hơn thật không. Không tính cửa sổ trống là đã mở xong.
- Task Manager chạy quyền cao nên script cũng phải chạy quyền quản trị. Phải đo Task Manager khi chưa bật thay thế.
- Máy ảo GitHub chỉ dùng để phát hiện bản mới nặng hơn bản cũ, không dùng để kết luận thắng Task Manager.
- Ghi mọi số vào `docs/do-hieu-nang.md`, kể cả lần thua.

**Cách làm cho nhẹ (bắt buộc theo):**
1. **Mỗi tab chỉ đọc thứ nó cần.** Rời tab thì đóng bộ đếm của tab đó. Dịch vụ, Khởi động, Người dùng không đọc theo nhịp nếu không đang mở.
2. **Mở là hiện ngay:** vẽ cửa sổ và danh sách tên, RAM từ lần đọc đầu; CPU hiện sau khi có lần đọc thứ hai (khoảng 0,3 giây). PDH, icon, tên hãng, tên dịch vụ nạp sau ở luồng đọc.
3. **Chỉ vẽ lại ô đổi số.** So chuỗi hiển thị mới và cũ, chỉ `LVM_REDRAWITEMS` dòng đang nhìn thấy. `LVM_SETITEMCOUNT` kèm `LVSICF_NOINVALIDATEALL | LVSICF_NOSCROLL`.
4. **Icon và tên file chỉ đọc cho dòng đang nhìn thấy**, một lần cho mỗi đường dẫn.
5. **Không cấp phát lại mỗi nhịp:** dùng lại vùng nhớ đọc tiến trình, bảng và chuỗi.
6. Biểu đồ vẽ GDI vào một ảnh đệm, mỗi nhịp vẽ một lần, không hoạt ảnh.
7. Thu nhỏ hoặc bị che hết thì dừng vẽ; thu nhỏ thì dừng cả đọc.
8. Mỗi giai đoạn dán bảng so với giai đoạn trước. RAM hoặc CPU tăng trên 10% thì phải giải thích.

## B4. Công nghệ và cấu trúc

- Rust edition 2024, crate `windows` 0.101 (cùng bản với app trước), Win32 thuần với control có sẵn (ListView ảo, Tab), phần tô màu và biểu đồ vẽ bằng GDI. Không Tauri, không egui, không vẽ bằng GPU.
- Một file exe, chạy được ngay không cần cài. Chỉ khi bật thay Task Manager thì app mới tự chép vào Program Files (mục B8a). Cấu hình build, manifest và `.cargo/config.toml` chép từ app trước, **trừ** một chỗ: manifest để `asInvoker` thay cho `requireAdministrator` (lý do ở mục B7).
- Không dùng crate `sysinfo` như WinRust: nó mở từng tiến trình để hỏi, và cột bộ nhớ của nó là working set gồm cả phần dùng chung, cộng nhiều tiến trình sẽ đếm trùng.

```
src/
  main.rs      khởi động, một cửa sổ duy nhất
  read/        đọc số liệu từ Windows, chỉ đọc
    process.rs   danh sách tiến trình
    counters.rs  PDH: ổ đĩa, RAM, driver
    system.rs    CPU, RAM, thời gian mở máy, dung lượng ổ C
    window.rs    cửa sổ đang mở, cửa sổ treo
    service.rs   dịch vụ và tên theo PID
    net.rs, gpu.rs, startup.rs, session.rs   chỉ chạy khi tab hoặc cột của nó đang mở
  model/       tính %, gộp nhóm, sắp xếp (không gọi Windows)
  diagnose/    luật "vì sao chậm" (không gọi Windows)
  act/         nơi DUY NHẤT được đóng tiến trình, đổi dịch vụ, app khởi động
  replace/     bật, tắt việc thay Task Manager
  tweak/       năm mục Tăng tốc và hoàn tác
  ui/          cửa sổ, 8 tab, biểu đồ, hộp thoại
  win/         bọc handle, đọc phiên bản file, icon
data/tien-trinh.txt   giải thích tiến trình thường gặp
tests/
```

`model` và `diagnose` nhận dữ liệu vào, trả kết quả ra, nên thử được trên Linux mà không cần Windows.

**Luồng chạy:** một luồng đọc, một luồng giao diện. Tốc độ làm mới như Task Manager: Nhanh 0,5 giây, Thường 1 giây (mặc định), Chậm 4 giây, Tạm dừng, và F5 để làm mới ngay. Luồng đọc chờ bằng `WaitForSingleObject` trên một event, đọc xong thì gửi kết quả qua `PostMessageW`. Thu nhỏ cửa sổ thì dừng đọc. Mở lại thì đọc ngay để làm mốc mới, xóa bộ đếm nhịp cũ và hiện "Đang đo, còn N giây" cho tới khi đủ 5 nhịp chẩn đoán; không hiện lại kết luận cũ và không nói "Không thấy gì" khi chưa đo xong. Đọc trong luồng giao diện làm cuộn bị giật [WR `data/gather.rs`].

**Build.** Chính: GitHub Actions trên máy Windows, repo public. Dự phòng khi GitHub từ chối chạy: build trên Linux, đích `x86_64-pc-windows-gnu` với `gcc-mingw-w64-x86-64`. Cấu hình của app trước có thể viết riêng cho MSVC (cờ link, nhúng manifest và icon), nên giai đoạn 0 phải kiểm tra exe có đủ icon, manifest, thông tin phiên bản, và chỉ nạp DLL từ System32. Bài thử Windows: `cargo test --no-run` tạo exe thử, gửi kèm một file `.bat` chạy hết và ghi kết quả ra file văn bản. Không coi kết quả chạy trên Wine là đạt.

**Không lưu lịch sử ra đĩa.** Chỉ giữ 60 giây gần nhất trong RAM.

## B5. Lấy từng con số ở đâu

| Số | Cách đọc | Lưu ý |
|---|---|---|
| Danh sách tiến trình, PID, tiến trình cha, giờ tạo, CPU, RAM, đọc ghi | Một lần gọi `NtQuerySystemInformation(SystemProcessInformation)` | Xem khung bên dưới |
| CPU toàn máy | `GetSystemTimes`, lấy hiệu hai lần đọc | Kernel đã gồm idle: bận = kernel + user − idle |
| % CPU một tiến trình | Hiệu (kernel + user) ÷ (thời gian trôi × số luồng CPU) | Khóa theo PID **và** giờ tạo, vì Windows dùng lại PID |
| RAM còn trống | `GlobalMemoryStatusEx` | |
| Mức cam kết bộ nhớ | `GetPerformanceInfo` | Dùng cho luật 10. Gần giới hạn thì app dễ bị tắt đột ngột |
| Đọc trang nhớ từ ổ đĩa | PDH `\Memory\Pages Input/sec` | Dấu hiệu máy đang lấy ổ đĩa bù RAM |
| Ổ đĩa bận bao nhiêu % | PDH `\PhysicalDisk(*)\% Idle Time`, lấy 100 trừ đi | Không dùng `% Disk Time`, số này vượt quá thực tế khi có nhiều yêu cầu cùng lúc [WR `perf/disk.rs`]. Lấy ổ bận nhất, bỏ `_Total` |
| Ổ đĩa là SSD hay HDD | `DeviceIoControl` với `IOCTL_STORAGE_QUERY_PROPERTY`, `StorageDeviceSeekPenaltyProperty`, mở `\\.\PhysicalDriveN` với quyền truy cập 0 | Đọc một lần. Số N và chữ ổ lấy từ tên bộ đếm PDH (ví dụ `0 C:`). Ổ không trả lời thì ghi "Không rõ loại ổ" |
| Ổ đĩa phản hồi chậm | PDH `\PhysicalDisk(*)\Avg. Disk sec/Transfer` × 1000 | Đơn vị ms |
| Driver ngốn CPU | PDH `\Processor Information(_Total)\% DPC Time` và `\% Interrupt Time` | Chỉ có tổng, không có tên driver |
| Cửa sổ treo | `EnumWindows` + `IsHungAppWindow` | Windows coi là treo sau 5 giây không phản hồi |
| Dịch vụ trong `svchost` | `EnumServicesStatusExW`, đọc 10 giây một lần | Chỉ xem |
| Đường dẫn file | `QueryFullProcessImageNameW`, nhớ theo PID + giờ tạo | Không đọc lại mỗi nhịp. Tiến trình hệ thống bị từ chối khi không có quyền quản trị, xem "Về đường dẫn" bên dưới |
| Tên app, hãng | Thông tin phiên bản trong exe | Dùng lại `win/file_info.rs` của app trước, thêm `FileDescription` |
| CPU trên tab Hiệu năng | PDH `\Processor Information(_Total)\% Processor Utility`, chặn ở 100% | Để gần số của Task Manager. Các luật ở mục B8 vẫn dùng `GetSystemTimes` |
| Tốc độ CPU hiện tại | Xung cơ bản × PDH `\Processor Information(_Total)\% Processor Performance` | |
| Bộ nhớ đệm, đã sửa đổi, cam kết | `GetPerformanceInfo`, PDH nhóm `\Memory\` | Chỉ khi mở mục RAM |
| Mạng theo card | `GetIfTable2`, hiệu byte hai lần đọc | Bỏ card ảo và card ngắt |
| Card đồ họa | PDH `\GPU Engine(*)\Utilization Percentage` | Có rất nhiều bộ đếm con nên nặng: chỉ đọc khi mở mục Card đồ họa hoặc bật cột |
| Mạng theo app | Phiên ETW nhân Windows, sự kiện TCP/UDP | Cần quyền quản trị. Chỉ khi bật cột. Đóng app phải dừng phiên ETW, kể cả khi app bị tắt ngang thì lần mở sau dọn |
| Người đang đăng nhập | `WTSEnumerateSessionsW` | Chỉ khi mở tab Người dùng |
| App khởi động | Khóa `Run`, thư mục Startup, trạng thái ở `StartupApproved`; đối chiếu với Task Manager thật ở mỗi lượt CI | Chỉ khi mở tab Khởi động, 10 giây một lần. App cài từ Microsoft Store: // CHƯA XÁC MINH nơi lưu, chưa hiện |
| Dung lượng ổ C | `GetDiskFreeSpaceExW`, 60 giây một lần | |

**Về `NtQuerySystemInformation`.** Một lần gọi đủ số cho mọi tiến trình, không phải mở từng cái, và có cả tiến trình mà app không đủ quyền mở. Đổi lại Microsoft ghi rằng hàm này có thể thay đổi ở bản Windows sau, và một số trường không có trong tài liệu: byte 8 là RAM riêng, byte 16 là số lần lỗi trang cứng, byte 32, 40, 48 là giờ tạo, thời gian user, thời gian kernel, byte 232 và 240 là số byte đọc và ghi (theo khai báo của crate `ntapi`, bản 64-bit). Vì vậy bắt buộc:
- Tự khai báo struct `repr(C)` và kiểm tra kích thước phần đầu là 256 byte lúc biên dịch.
- Kiểm tra cả vị trí từng trường dùng tới lúc biên dịch (`offset_of!`).
- Có bài thử đối chiếu tiến trình của chính mình: giờ với `GetProcessTimes`, đọc ghi với `GetProcessIoCounters`, bộ nhớ cam kết (byte 200) với `PrivateUsage` của `GetProcessMemoryInfo`.
- Riêng RAM riêng (byte 8) đối chiếu với PDH `\Process(*)\Working Set - Private`, cho lệch 10%. Không đối chiếu được bằng `GetProcessMemoryInfo`: trường `PrivateWorkingSetSize` chỉ có từ Windows 10 22H2, còn máy đích là 21H2.
- Kiểm tra `NextEntryOffset` nằm trong vùng nhớ trước khi đọc tiếp. Vùng nhớ thiếu thì xin lớn hơn rồi gọi lại, tối đa 5 lần.
- Đối chiếu lệch thì dùng cách dự phòng: `CreateToolhelp32Snapshot` cộng ba hàm trên, RAM lấy từ bộ đếm PDH vừa nêu. Ở cách này tiến trình hệ thống hiện "Không đọc được".
- **Bỏ PID 0 (Idle)** khỏi danh sách, tổng và mọi luật. Thời gian CPU của nó là lúc máy rảnh, để sót thì app báo "Idle chiếm CPU".

**Về đường dẫn.** Tiến trình chạy bằng tài khoản SYSTEM (Defender, `TiWorker`, `SearchIndexer`...) từ chối `QueryFullProcessImageNameW` khi app chạy quyền thường, mà đây lại là các thủ phạm hay gặp nhất. Thử lần lượt:
1. `QueryFullProcessImageNameW`.
2. Tiến trình là dịch vụ: lấy PID từ `EnumServicesStatusExW`, đường dẫn từ `QueryServiceConfigW`.
3. `NtQuerySystemInformation(SystemProcessIdInformation)`, lớp số 88, không cần mở tiến trình. Không có tài liệu Microsoft, nên chỉ bật khi bài thử cho kết quả trùng cách 1 trên các tiến trình đọc được. Kết quả dạng `\Device\HarddiskVolumeN\...`, đổi sang chữ ổ bằng `QueryDosDeviceW`.
4. Vẫn không có: ghi "Chưa kiểm tra được vị trí file".

**Về cửa sổ.** App từ Microsoft Store có khung cửa sổ thuộc `ApplicationFrameHost.exe`. Phải tìm cửa sổ con `Windows.UI.Core.CoreWindow` để lấy PID thật, không thì app báo sai thủ phạm và đóng nhầm. Bỏ qua cửa sổ lớp `Ghost` mà Windows dựng thay cho cửa sổ treo (// CHƯA XÁC MINH, kiểm tra ở giai đoạn 2).

**Về PDH.** Dùng `PdhAddEnglishCounterW` để chạy được ở Windows mọi ngôn ngữ. Lần thu đầu tiên chỉ làm mốc. Mở PDH lần đầu có thể mất vài trăm ms nên phải làm ở luồng đọc. Bộ đếm hỏng thì hiện "Không đọc được số ổ đĩa" và bỏ qua luật liên quan.

**Đọc ghi không phải lúc nào cũng là ổ đĩa.** Số byte của một tiến trình gồm cả đọc từ bộ nhớ đệm và thiết bị khác. Đặt tên cột là **"Đọc/ghi"**, không phải "Ổ đĩa", và khi chỉ thủ phạm thì viết "Đọc ghi nhiều nhất", không viết "Do".

**Gộp nhóm:** theo đường dẫn exe đầy đủ, để hai file trùng tên ở hai nơi không bị gộp. Không đọc được đường dẫn thì theo tên. Riêng `svchost.exe` không gộp, mỗi dòng ghi tên dịch vụ bên trong.

## B6. Các hành động được phép

1. **Đóng app:** gửi `WM_CLOSE` tới các cửa sổ của app, như bấm nút X, để app kịp hỏi lưu file. Chờ 5 giây.
   - Hết 5 giây mà app vẫn còn và **vẫn phản hồi**: thường là nó đang hỏi lưu file. Báo "App đang chờ bạn trả lời", có nút **Chuyển tới app**, không mời buộc đóng.
2. **Buộc đóng:** chỉ mời khi app đang treo hoặc không có cửa sổ. App còn phản hồi mà không chịu đóng thì lệnh này chỉ nằm trong menu chuột phải. Hộp thoại ghi rõ tên app, số tiến trình, câu "File chưa lưu sẽ mất", nút mặc định là **Hủy**.
3. **Khởi động lại Explorer:** khi taskbar hoặc Desktop bị đơ. Hỏi trước, báo rằng các cửa sổ thư mục và việc chép file đang chạy sẽ dừng.
4. **Chạy tác vụ mới:** ô nhập lệnh và ô "Chạy với quyền quản trị", dùng `ShellExecuteExW`. Bắt buộc có, vì đây là cách mở app khi taskbar chết.
5. **Kết thúc cả cây tiến trình** (tab Chi tiết): liệt kê đủ tên sẽ bị đóng trước khi hỏi. Có một tiến trình bị khóa trong cây thì từ chối cả lệnh.
6. **Đổi mức ưu tiên, chọn nhân CPU** (tab Chi tiết): `SetPriorityClass`, `SetProcessAffinityMask`. Không có mức Realtime, vì có thể làm đơ máy. Mất tác dụng khi app đó đóng.
7. **Bật, tắt app khởi động:** cách làm và hoàn tác lấy từ app trước.
8. **Chạy, dừng, khởi động lại dịch vụ:** hỏi trước, kể tên các dịch vụ phụ thuộc sẽ dừng theo. Dịch vụ không nhận lệnh dừng thì khóa nút. Không đổi kiểu khởi động của dịch vụ. Cần quyền quản trị.
9. **Ngắt kết nối, đăng xuất người dùng:** `WTSDisconnectSession`, `WTSLogoffSession`. Đăng xuất phải hỏi và báo file chưa lưu sẽ mất.

Lệnh chỉ mở thứ khác, không thay đổi gì: mở thư mục chứa file, xem thuộc tính, chép dòng.

WinRust tắt thẳng một tiến trình khi bấm "End task" và chỉ hỏi khi có nhiều tiến trình. App này cố ý làm nhẹ tay hơn [ĐX].

**Kiểm tra ngay trước khi đóng:** mở lại handle, so đường dẫn và giờ tạo (`GetProcessTimes`) với lúc hiện danh sách. Khác thì dừng và báo "App này đã tự đóng". Bắt đầu từ `win/process.rs` của app trước (đã có đóng nhẹ, buộc đóng, so đường dẫn), chỉ thêm so giờ tạo.

**Khóa, không cho đóng, không có nút bỏ khóa:**
- `IsProcessCritical` trả về đúng, vì đóng những tiến trình này làm Windows màn hình xanh. Cách này chắc hơn chỉ so tên: WinRust dùng danh sách 8 tên.
- PID 0 và 4; các tên `Registry`, `Memory Compression`, `smss`, `csrss`, `wininit`, `winlogon`, `services`, `lsass`, `svchost`, `dwm`, `fontdrvhost`, `MsMpEng`, và chính app này.
- `explorer.exe` đang giữ taskbar (`GetShellWindow`): chỉ dùng được hành động 3.
- Không mở được tiến trình để kiểm tra: khóa, ghi "Cần quyền quản trị".

**Khởi động lại Explorer** [WR `restart.rs`]: tắt đúng tiến trình giữ `GetShellWindow`, chờ tối đa 10 giây cho nó thoát, chờ thêm 2 giây xem Windows có tự mở lại không, chưa có thì mới mở `explorer.exe`, rồi chờ 15 giây để xác nhận taskbar đã về. Nếu app đang chạy quyền quản trị thì **không** tự mở Explorer, vì Explorer sẽ chạy với quyền quản trị: tắt nút và ghi lý do.

## B7. Quyền quản trị

Mở app bằng quyền thường, không hỏi UAC. Danh sách và số liệu dự kiến có đủ; đường dẫn của tiến trình hệ thống phải lấy bằng cách phụ ở mục B5 (kiểm tra cả hai ở giai đoạn 1). Chỉ cần quyền cao khi đóng app đang chạy quyền cao, đổi dịch vụ, bật cột mạng theo app, bật thay Task Manager, và ba mục Tăng tốc ghi vào HKLM. Với việc đóng app: hiện nút **Mở lại với quyền quản trị** (`ShellExecuteW` với `runas`).

Không làm theo WinRust ở điểm này: họ tạo tác vụ để app luôn chạy quyền cao mà không hỏi UAC. Cách đó tiện nhưng nếu file exe bị thay thì kẻ thay cũng có quyền cao.

## B8. Tab "Vì sao chậm"

### Nguyên tắc
- Mỗi kết luận có bốn phần: **chuyện gì**, **thủ phạm**, **nên làm gì**, **nút** (nếu có).
- **Một nhịp chẩn đoán luôn dài 2 giây**, không phụ thuộc tốc độ làm mới: làm mới 0,5 giây thì gộp 4 lần đọc, 1 giây thì gộp 2 lần, 4 giây thì một lần đọc tính là 2 nhịp. Tạm dừng thì không kết luận.
- Phần này dùng lại số đã đọc cho tab đang mở, cộng một truy vấn PDH nhẹ. Đo thấy nặng thì chỉ chạy khi mở tab Vì sao chậm và bỏ dòng tóm tắt ở cuối cửa sổ.
- Điều kiện phải đúng **5 nhịp liền** (10 giây) mới hiện, sai 3 nhịp liền (6 giây) mới tắt. Nhịp không đọc được thì đếm lại từ đầu. WinRust chỉ làm mượt CPU của tiến trình, còn ổ đĩa và driver xét theo từng nhịp nên có thể nhấp nháy [ĐX]. Riêng cửa sổ treo hiện sau 2 nhịp, vì Windows đã tự chờ 5 giây.
- Hiện tối đa 4 kết luận, theo thứ tự luật: 1, 2, 10, 4, 5, 6, 7, 8. Luật 3 và 9 là **dòng nhắc** ở dưới, không tính là nguyên nhân: chỉ có chúng thì vẫn nói "Không thấy gì đang làm chậm máy". Máy 8 GB thường xuyên dùng trên 80% RAM nên không được coi đó là lỗi.
- Tránh nói một chuyện hai lần:
  - Luật 4 có nhóm chiếm từ nửa phần CPU đang dùng trở lên thì ẩn luật 5.
  - Luật 6 và 7 cùng đúng thì gộp thành một mục.
  - Luật 2 và 6 cùng đúng thì mục ổ đĩa ghi thêm "Có thể do thiếu RAM", vì lấy ổ đĩa bù RAM cũng làm ổ bận.
- Không có gì thì nói "Không thấy gì đang làm chậm máy", kèm những thứ app không đo: mạng, nhiệt độ, card đồ họa.

### Luật ban đầu
Ngưỡng ghi [WR] là của tác giả WinRust, không phải chuẩn của Microsoft. Mọi ngưỡng để ở một file và chỉnh lại ở giai đoạn 9 theo máy thật.

| # | Chuyện gì | Điều kiện | Thủ phạm | Gợi ý cho người dùng |
|---|---|---|---|---|
| 1 | App không phản hồi | `IsHungAppWindow` đúng ở 2 nhịp liền nhau | App có cửa sổ đó | Chờ thêm hoặc đóng app |
| 2 | Thiếu RAM, máy phải dùng ổ đĩa bù | RAM trống < 10% **và** `Pages Input/sec` > 200 [ĐX] | 3 nhóm dùng RAM riêng nhiều nhất | Đóng bớt app hoặc tab |
| 3 | RAM gần đầy | RAM dùng ≥ 80% [WR], chưa tới mức luật 2 | Như trên | Chỉ nhắc, chưa cần làm gì |
| 4 | Một app chiếm CPU | ≥ 80% **của một luồng**; máy này là 20% [ĐX] | Nhóm đó; `svchost` thì ghi tên dịch vụ | Theo bảng tiến trình bên dưới |
| 5 | CPU đầy | Toàn máy ≥ 90% [WR] | 3 nhóm cao nhất | Chờ, hoặc đóng app không cần |
| 6 | Ổ đĩa bận | Bận ≥ 90% [WR] | 3 nhóm đọc ghi nhiều nhất | Chờ nếu là việc của Windows |
| 7 | Ổ đĩa phản hồi chậm | > 50 ms **và** bận > 50% [WR] | Không chỉ đích danh | HDD thì thường gặp; SSD thì nên kiểm tra sức khỏe ổ |
| 8 | Driver ngốn CPU | DPC + ngắt ≥ 5% [WR] | "Không rõ driver nào" | Khởi động lại máy; vẫn còn thì cập nhật driver Wi-Fi, âm thanh, card đồ họa |
| 9 | Ổ C sắp đầy | Trống < 10% [ĐX] | | Nút mở app trước để dọn |
| 10 | Sắp hết bộ nhớ, app có thể bị tắt đột ngột | Mức cam kết ≥ 90% giới hạn [ĐX] | 3 nhóm có bộ nhớ cam kết lớn nhất (byte 200) | Lưu file đang làm, rồi đóng bớt app |

Dòng thông tin ở cuối trang: máy đã chạy bao lâu (`GetTickCount64`). Trên 7 ngày thì nhắc khởi động lại, và ghi rằng tắt máy rồi mở lại có thể không tính là khởi động lại khi Windows bật Fast Startup.

### Bảng giải thích tiến trình
`data/tien-trinh.txt`, mỗi dòng: tên file, là gì, nên làm gì, được đóng không. Bắt đầu với khoảng 30 tên hay gặp: `MsMpEng` (Defender), `TiWorker` và `TrustedInstaller` (cập nhật Windows), `SearchIndexer`, `CompatTelRunner`, `WmiPrvSE`, `audiodg`, `spoolsv`, `RuntimeBroker`, `Memory Compression`, `System`. Mỗi dòng phải có link nguồn Microsoft trong chú thích. Không có nguồn thì để trống, app hiện "Chưa rõ tiến trình này là gì", không đoán.

Chỉ dùng lời giải thích khi exe nằm trong thư mục Windows hoặc thư mục cài đúng của nó, để file giả tên không được giới thiệu là của Windows. Không biết đường dẫn (bước 4 ở mục B5) thì vẫn hiện lời giải thích nhưng mở đầu bằng "Theo tên file, có thể là...".

### Trình bày
Mỗi kết luận là một khối: dấu (!) hoặc (i), câu nói chuyện gì, thủ phạm, nên làm gì, nút. Có nút **Xem tiến trình** để nhảy sang tab Tiến trình và chọn đúng dòng. Kết luận nặng nhất cũng hiện ở dòng cuối cửa sổ tại mọi tab.

## B8c. Giao diện: giống Task Manager

```
┌ QCTaskManager ─────────────────────────────────────────────────────────┐
│ Tệp  Tùy chọn  Xem                                                     │
│ [Tiến trình][Hiệu năng][Khởi động][Người dùng][Chi tiết][Dịch vụ]      │
│ [Vì sao chậm][Tăng tốc]                                                │
│                                       34%      77%      97%            │
│ Tên                                   CPU      RAM      Ổ đĩa / Đọc ghi│
│ Ứng dụng (3)                                                           │
│ > Google Chrome (14)                 12,1%   2.104 MB    0,3 MB/giây   │
│   Microsoft Word                      0,4%     612 MB    0 MB/giây     │
│ Chạy nền (41)                                                          │
│   Windows Defender                    9,8%     214 MB   42,0 MB/giây   │
│ Tiến trình Windows (63)                                                │
│                                                                        │
│ (!) Ổ đĩa bận 97%, đọc ghi nhiều nhất: Windows Defender   [Xem]        │
│ ^ Ít chi tiết hơn                                        [Đóng app]    │
└────────────────────────────────────────────────────────────────────────┘
```

**Giữ như Task Manager:** thứ tự tab, ba nhóm, mũi tên mở nhóm, phần trăm tổng ở đầu cột, ô đậm nhạt theo mức dùng, bấm tiêu đề để sắp xếp, chuột phải ra menu, nút đóng ở góc phải dưới, chế độ "Ít chi tiết hơn", menu Luôn ở trên cùng, tab mở lần cuối được nhớ. Phím: Delete để đóng app, F5 làm mới, Ctrl+Tab đổi tab.

**Khác có chủ ý:**
- Đóng app thì đóng nhẹ trước (mục B6), không tắt thẳng.
- Cột tổng ghi % bận của ổ đĩa, từng dòng ghi MB đọc ghi, vì hai số này không cùng nghĩa (mục B5).
- Có ô tìm nhanh trong tab Tiến trình và Chi tiết.
- Đang di chuột trên danh sách hoặc đang chọn một dòng thì giữ thứ tự, để không bấm nhầm [WR].

**Chia ba nhóm:** có cửa sổ hiện trên màn hình là Ứng dụng; `IsProcessCritical` đúng, hoặc file nằm trong thư mục Windows và chạy ở phiên 0, là Tiến trình Windows; còn lại là Chạy nền. Đây là cách xấp xỉ, có thể khác Task Manager ở vài dòng.

**Lưu ý kỹ thuật:** ListView ảo (`LVS_OWNERDATA`) không hỗ trợ chia nhóm có sẵn (`LVM_ENABLEGROUPVIEW`). Dòng tiêu đề nhóm và mũi tên phải tự làm bằng dòng đặc biệt, vẽ qua `NM_CUSTOMDRAW`. Không đổi sang ListView thường để có nhóm, vì sẽ nặng hơn. Trình đọc màn hình và bàn phím phải đi qua được các dòng này.

**Tab Hiệu năng:** cột trái liệt kê CPU, RAM, từng ổ đĩa (tên kèm chữ SSD hoặc HDD), từng card mạng, card đồ họa; bên phải là biểu đồ 60 giây và các số như Task Manager. Mỗi mục bên trái có biểu đồ nhỏ, nhìn một lần thấy cả CPU, RAM, SSD. Ổ đĩa có hai biểu đồ: % bận và MB đọc, ghi mỗi giây (PDH `\PhysicalDisk(*)\Disk Read Bytes/sec` và `Disk Write Bytes/sec`). Lịch sử chỉ được ghi khi cửa sổ đang mở.

**Không chép hình, icon hay file của Microsoft.** Giống về bố cục và cách dùng, dùng icon riêng, tên cửa sổ ghi rõ QCTaskManager. Chữ rõ ở 100 đến 150%. Màu luôn có số kèm theo.

## B8a. Thay Task Manager

**Hai lớp, dùng cùng lúc:**
- **Lớp 1, chuyển hướng (mục này):** mọi lời gọi `taskmgr.exe` chạy app. Windows có tự khôi phục file gốc thì lớp này vẫn giữ.
- **Lớp 2, thay file (cuối mục này):** xóa `taskmgr.exe` gốc, đặt app vào chỗ đó.

**Mọi đường mở phải ra app này, thử từng đường ở cả hai lớp:** Ctrl+Shift+Esc; Ctrl+Alt+Delete rồi Task Manager; chuột phải taskbar; chuột phải nút Start (Win+X); Win+R gõ `taskmgr`; tìm trong Start; gọi từ cửa sổ quyền quản trị. Chữ trong menu của Windows vẫn là "Task Manager", không sửa menu.

**Cơ chế lớp 1:** giá trị `Debugger` (REG_SZ) trong `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe`, trỏ tới exe của app, có dấu ngoặc kép. Windows sẽ chạy app và truyền đường dẫn `taskmgr.exe` làm tham số; app bỏ qua tham số này. Process Explorer của Microsoft cũng dùng cách này.

**Điều kiện bật:** các tab ở giai đoạn 2 đến 5 đã xong và cột "Bắt buộc" ở mục B3 đã đạt trên máy đích.

**Bấm Ctrl+Shift+Esc khi app đang mở:** đưa cửa sổ có sẵn lên, không mở bản thứ hai.

**Bật (công tắc trong app, mặc định tắt, hỏi UAC):**
1. Hộp thoại nêu các rủi ro ở mục A4 và lệnh cứu ở mục A8.
2. Chép exe vào `%ProgramFiles%\QCTaskManager\`. **Không bao giờ** trỏ tới exe ở Downloads, Desktop hay thư mục người dùng ghi được: phần mềm độc chỉ cần thay file đó là được chạy mỗi khi mở Task Manager, có khi với quyền quản trị.
3. Đã có giá trị `Debugger` của app khác thì dừng và báo tên app đó, không ghi đè.
4. Chạy thử bản vừa chép với `--tu-kiem-tra`; mã thoát phải là 0 mới ghi registry.
5. Đọc lại để xác nhận. Ghi thêm mục gỡ cài đặt trong `Uninstall\QCTaskManager`, và để `Khoi-phuc-Task-Manager.bat` cạnh exe.

**Tắt và gỡ:** chỉ xóa giá trị `Debugger` khi nó đang trỏ tới app này. Gỡ cài đặt phải xóa giá trị này **trước** khi xóa exe; xóa không được thì dừng gỡ.

**Cập nhật bản mới:** chép sang file tạm cùng thư mục, tự kiểm tra, rồi mới đổi tên thay bản cũ, để không có lúc nào Task Manager trỏ vào file thiếu.

**Lớp 2: xóa `taskmgr.exe` gốc.** Chủ dự án yêu cầu rõ, đã được báo rủi ro. Là nút riêng "Xóa Task Manager của Windows", không gộp với công tắc lớp 1. Chỉ hiện khi lớp 1 đang bật, app đã tự kiểm tra đạt.
1. Hộp thoại ghi: app hỏng thì không còn Task Manager dự phòng, cách cứu ở mục A8. Nút mặc định là **Hủy**.
2. Kiểm tra trước: kho `WinSxS` còn bản gốc để `sfc` khôi phục được. Không còn thì báo rõ là **không cứu lại được** và hỏi lần nữa.
3. Lưu chủ sở hữu và quyền của file vào `HKLM\SOFTWARE\QCTaskManager\HoanTac`. Lấy quyền sở hữu đúng hai file: `System32\taskmgr.exe` và `SysWOW64\taskmgr.exe` nếu có. Không đổi quyền của thư mục hay file nào khác.
4. Chép app thành file tạm cùng thư mục, kiểm tra SHA-256, đặt quyền như file gốc (người dùng thường không ghi được), rồi mới xóa file gốc và đổi tên file tạm thành `taskmgr.exe`. Lỗi giữa chừng thì trả file gốc về ngay. Task Manager đang chạy thì yêu cầu đóng trước.
5. Thử gọi `taskmgr.exe` khi tắt tạm lớp 1: phải ra app. Không ra thì khôi phục.
- App chạy từ `System32` thì làm việc như thường, không gọi lại `taskmgr.exe`, để không lặp vô hạn.
- **Không đụng tới `WinSxS`**, không tắt cơ chế bảo vệ file của Windows, không chặn Windows Update để giữ file. Không ngoại lệ.
- Mỗi lần mở, xem thông tin phiên bản của `System32\taskmgr.exe`. Thấy bản của Microsoft quay lại thì hiện một dòng báo kèm nút **Xóa lại**. Không tự xóa.
- Cập nhật app thì thay cả bản trong Program Files và bản trong `System32`.
- **Khôi phục và gỡ app:** bỏ lớp 1, chạy `sfc /scanfile` cho từng file đã thay, kiểm tra chữ ký Microsoft của file trở lại, xong mới xóa app. Khôi phục thất bại thì dừng gỡ và nói rõ.

Các bước lấy quyền, xóa và `sfc` với file này: // CHƯA XÁC MINH, chủ yếu vì chưa thử trên bản LTSC 21H2.

**Phải chạy được khi máy đang kẹt:** app không phụ thuộc Explorer để mở. Lỗi khởi động ở PDH, icon hay file cấu hình đều không được làm app thoát; vẫn phải hiện tab Tiến trình và lệnh Chạy tác vụ mới. Thử mở khi `explorer.exe` đã tắt và khi CPU đang 100%.

## B8b. Tab Tăng tốc

### Nguyên tắc
- Mỗi mục có: trạng thái **đọc từ Windows** (không phải app nhớ), được gì, mất gì, nút Bật và nút Hoàn tác. Không có nút "Bật tất cả"; có nút **Hoàn tác tất cả**.
- Trước khi đổi, lưu giá trị cũ, kể cả trường hợp "trước đó không có": mục máy lưu ở `HKLM\SOFTWARE\QCTaskManager\HoanTac`, mục người dùng lưu ở `HKCU\Software\QCTaskManager\HoanTac`. Lưu không được thì không đổi.
- Hoàn tác trả đúng giá trị cũ, và chỉ khi giá trị hiện tại vẫn là cái app đã ghi. Đã bị nơi khác đổi thì hỏi.
- Đổi xong đọc lại. Không khớp thì báo thất bại và trả về như cũ.
- Mục đang do chính sách của máy quản lý (đã có giá trị không phải do app ghi) thì khóa, ghi "Đang do chính sách khác quản lý".
- Mục HKLM chạy qua một tiến trình phụ `runas` với đúng một lệnh trong danh sách cố định, không nhận tên khóa hay giá trị từ dòng lệnh. Mục HKCU làm ở tiến trình thường, vì tiến trình nâng quyền có thể thuộc tài khoản khác.
- Gỡ app: hỏi có hoàn tác hết không, mặc định **Có**.

### Năm mục

| # | Mục | Cách làm | Quyền | Lưu ý |
|---|---|---|---|---|
| 1 | Nguồn hiệu năng cao | `PowerGetActiveScheme` để lưu, `PowerSetActiveScheme` sang GUID `8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c` | Thường | Máy không có gói này thì ẩn mục, không tự tạo. Nhắc máy nóng, tốn pin |
| 2 | Giảm hiệu ứng hình ảnh | `SystemParametersInfoW`: `SPI_SETCLIENTAREAANIMATION`, `SPI_SETANIMATION`; độ trong suốt qua `HKCU\...\Themes\Personalize\EnableTransparency` | Thường | Khóa độ trong suốt: // CHƯA XÁC MINH |
| 3 | Tắt ghi hình game | `HKLM\SOFTWARE\Policies\Microsoft\Windows\GameDVR`, `AllowGameDVR` = 0 | Quản trị | Tắt **mọi** ghi hình bằng Game Bar. Bản LTSC có thể không có Game Bar: kiểm tra, không có thì ghi "Máy này không có" |
| 4 | Tạm dừng Windows Update | Chính sách tạm dừng bản cập nhật chất lượng ở `HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate`, giá trị `PauseQualityUpdatesStartTime` | Quản trị | Windows tính 35 ngày từ ngày bắt đầu rồi tự chạy lại. Cho chọn 7 ngày (mặc định) hoặc 35 ngày; 7 ngày là ghi ngày bắt đầu lùi 28 ngày. Hiện ngày hết hạn, không tự gia hạn. Không đụng dịch vụ `wuauserv`. Tên, kiểu giá trị và việc Defender còn nhận mẫu virus: // CHƯA XÁC MINH, đối chiếu tài liệu và thử trước khi bật |
| 5 | Tắt bảo vệ nhân (Memory integrity) | `HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity`, `Enabled` = 0 | Quản trị, khởi động lại | Đọc `Win32_DeviceGuard`, `SecurityServicesRunning` có số 2 mới là đang chạy; không chạy thì ghi "Đang tắt sẵn", không ghi gì. `Locked` = 1 hoặc có chính sách thì khóa mục. Không tự khởi động lại máy |

Mục 4 và 5 nằm riêng dưới tiêu đề **"Giảm bảo mật"**, hộp thoại xác nhận nút mặc định là **Hủy**. Khi một trong hai đang bật, tab Vì sao chậm có dòng nhắc kèm nút hoàn tác, để không bị quên.

Đo trước và sau từng mục trên máy đích ở giai đoạn 9. Mục nào không thấy khác biệt thì ghi thẳng trong app là "Chưa thấy nhanh hơn trên máy đã thử".

## B9. Các giai đoạn

| GĐ | Bản | Việc | Tiêu chí xong (AI kiểm tra) | Bạn thử |
|---|---|---|---|---|
| 0 | 0.1.0 | Repo public, LICENSE, bộ phát hành, cửa sổ trống. Việc đầu tiên: thử một lần chạy GitHub Actions trên Windows. Viết script so sánh và **đo Task Manager trên máy đích** | GitHub chạy được, hoặc đã ghi rõ là chuyển sang build Linux; có bảng số của Task Manager; cửa sổ trống đạt mọi dòng "Bắt buộc" đo được | Chạy file đo, gửi lại kết quả |
| 1 | 0.2.0 | `read` và `model`, chưa có giao diện; lệnh `--xuat file.txt` | Đối chiếu ở mục B5 đạt; ghi rõ số nào không đọc được khi không có quyền quản trị; `MsMpEng` có đường dẫn khi chạy quyền thường, hoặc báo rõ là không lấy được; ghi thời gian CPU của một lần đọc | Bấm đúp file thử đi kèm, gửi lại file kết quả |
| 2 | 0.3.0 | Tab Tiến trình theo mục B8c, chỉ xem | Thắng Task Manager ở tab này theo mục B3; cuộn không giật | Để cạnh Task Manager: bố cục quen, 5 app nặng nhất gần giống nhau |
| 3 | 0.4.0 | Đóng app, buộc đóng, khởi động lại Explorer, chạy tác vụ mới, mục khóa, mở lại với quyền quản trị, lối tắt | Tiến trình khóa không đóng được kể cả gọi thẳng hàm; PID dùng lại bị chặn | Đóng Notepad có chữ chưa lưu: phải được hỏi lưu |
| 4 | 0.5.0 | Tab Hiệu năng và Chi tiết, hành động 5 và 6 ở mục B6 | Thắng Task Manager ở từng tab; rời tab thì bộ đếm của tab đó dừng | So biểu đồ với Task Manager khi chép một file lớn |
| 5 | 0.6.0 | Tab Khởi động, Dịch vụ, Người dùng, chế độ Ít chi tiết hơn; cột mạng và card đồ họa theo app | Tắt rồi bật lại app khởi động trả về y như cũ; hai cột mặc định tắt và không tốn CPU khi tắt; không sót phiên ETW | Tắt một app khởi động, khởi động lại máy, xem có hiệu lực không |
| 6 | 0.7.0 | Tab Vì sao chậm và dòng tóm tắt | Đủ bài thử ở mục B10; bảng tiến trình có nguồn; vẫn thắng Task Manager | Mở nhiều tab trình duyệt hoặc chép file lớn, xem kết luận có đúng không |
| 7 | 0.8.0 | Thay Task Manager (mục B8a), cả hai lớp, cài và gỡ | Trên máy ảo: đủ bảy đường mở ở mục B8a cho từng lớp; bật, tắt, gỡ, cập nhật, giá trị của app khác, exe tự kiểm tra hỏng, Explorer đã tắt; xóa file gốc rồi khôi phục bằng lệnh ở mục A8 được. Lệnh cứu không chạy được thì chưa phát hành nút xóa | **Chỉ bật lớp 1, chưa xóa.** Thử Ctrl+Shift+Esc, chuột phải taskbar, chuột phải nút Start; rồi tắt và bấm lại: phải ra Task Manager của Windows |
| 8 | 0.9.0 | Tab Tăng tốc (mục B8b) | Mỗi mục: bật rồi hoàn tác, registry trở lại y như cũ kể cả khi trước đó không có giá trị; mọi chỗ CHƯA XÁC MINH đã xong hoặc mục đó bị ẩn | Bật và hoàn tác hiệu ứng hình ảnh; xem mục 5 có ghi "Đang tắt sẵn" không |
| 9 | 1.0.0 | Dùng thay Task Manager vài ngày, chỉnh ngưỡng, sửa lỗi, đo lại toàn bộ | **Đạt hết cột "Bắt buộc" ở mục B3 trên máy đích.** Không có ngoại lệ. Đo xong mới bấm xóa `taskmgr.exe` | Dùng 3 ngày rồi mới bấm **Xóa Task Manager của Windows**, thử lại ba đường mở. Trong 3 ngày đó ghi lại lần nào chậm hơn, thiếu gì so với Task Manager, hoặc nói sai |

Lối tắt ở giai đoạn 3: nút "Tạo lối tắt" ghi vào Start Menu của riêng người dùng nên không cần quyền quản trị. Không đặt phím tắt riêng, vì giai đoạn 7 đã có Ctrl+Shift+Esc.

Giai đoạn 2 không thắng được Task Manager thì **dừng và báo chủ dự án**, không làm tiếp các tab sau: đây là lúc rẻ nhất để đổi cách làm.

## B10. Kiểm thử

**`diagnose` (chạy mọi nơi, dữ liệu giả):** mỗi luật có ca đúng, ca ngay dưới ngưỡng, ca chỉ đúng 4 nhịp (không được hiện), cùng dữ liệu ở bốn tốc độ làm mới phải ra cùng kết luận, ca số liệu "không đọc được" (không được kết luận), ca nhiều luật cùng lúc (đúng thứ tự, đúng quy tắc ẩn và gộp), ca chỉ có luật 3 hoặc 9 (vẫn nói không thấy gì), ca vừa mở lại cửa sổ (phải là "Đang đo"), ca máy 2, 4, 16 luồng.

**`model`:** bỏ PID 0, PID dùng lại, tiến trình biến mất giữa hai nhịp, đồng hồ đứng yên (không chia cho 0), máy ngủ rồi thức (bỏ nhịp đầu), tổng CPU không vượt 100%.

**Hiệu năng (mỗi giai đoạn):** chạy script ở mục B3; để mở 2 giờ, RAM và số handle không tăng dần; 300 tiến trình giả vẫn cuộn mượt; đổi tab 100 lần không sót bộ đếm hay luồng.

**Trên Windows:** bài thử tự mở tiến trình con của mình rồi kiểm tra
- con chạy vòng lặp: app thấy khoảng 100% ÷ số luồng;
- con có cửa sổ ngủ 20 giây: bị báo là treo;
- con chịu đóng nhẹ, con treo, và con mở hộp thoại hỏi lưu khi nhận `WM_CLOSE`: đúng ba nhánh ở mục B6, con thứ ba không được mời buộc đóng;
- thay Task Manager và từng mục Tăng tốc: đủ ca nêu ở giai đoạn 7 và 8, mục B9;
- gọi thẳng hàm đóng với PID 4, `csrss`, `svchost`, chính app: đều bị từ chối.

**Máy ảo GitHub là Windows Server**, không thay được Windows 10 thật. Trước 1.0.0 phải chạy trên máy đích.

## B11. Câu lệnh giao việc

Phiên đầu:
```
Đọc hết file kế hoạch này.
Làm theo lựa chọn ở mục A4. Chỉ làm Giai đoạn 0.
Chép phần B vào repo với tên PLAN.md, ghi bảng lựa chọn ở mục A4 lên đầu file, bỏ thông tin riêng theo luật 12 mục B1. Tạo CLAUDE.md ngắn gồm luật ở mục B1 và quy tắc phát hành.
Thấy điểm nào sai hoặc mâu thuẫn thì báo tôi trước khi viết code.
```

Các phiên sau:
```
Đọc PLAN.md mục B1 đến B7, B8c và phần của Giai đoạn [N]. Chỉ làm Giai đoạn [N].
Viết bài thử trước. Dán kết quả thật cho từng tiêu chí xong, và bảng so với Task Manager ở mục B3.
Đạt hết thì phát hành theo CLAUDE.md. Không đạt thì dừng và báo.
```

Sau giai đoạn 3, 7 và 8, mở phiên mới để kiểm tra độc lập:
```
Bạn chỉ kiểm tra, không sửa code. Đối chiếu với PLAN.md mục B6, và B8a, B8b nếu đã làm.
Tìm mọi cách khiến app đóng nhầm tiến trình hệ thống, đóng nhầm app, hoặc làm mất file chưa lưu mà không hỏi.
Tìm mọi cách khiến Task Manager của Windows không mở lại được, hoặc không khôi phục được sau khi xóa, hoặc một mục Tăng tốc không hoàn tác được về như cũ.
Mỗi lỗi: file, dòng, cách làm lại, mức nghiêm trọng.
```

## B12. Học gì, bỏ gì từ WinRust

WinRust có 11 trang trong Task Manager. Quyết định cho từng trang:

| Trang của WinRust | Ở app này | Vì sao |
|---|---|---|
| Processes | Làm | Tab chính |
| What's slow | Làm | Phần Task Manager không có |
| Performance | Làm | Cần để thay hẳn Task Manager |
| Details | Làm | Như trên |
| Services | Làm, không đổi kiểu khởi động | Như trên |
| Startup | Làm, dùng lại code app trước | Như trên. Phần đo app nào làm máy mở chậm vẫn thuộc kế hoạch riêng của app trước (file riêng) |
| Users | Làm bản đơn giản | Như trên |
| App history | Không làm | Phải chạy ngầm và ghi đĩa mỗi phút, trái yêu cầu số 1 |
| Rules (tự hạ ưu tiên) | Không làm ở bản đầu | Phải chạy ngầm suốt |
| Speed | Làm năm mục (mục B8b) | Chủ dự án chọn. Bỏ loại trừ Defender, sửa hosts, chặn menu Start |
| Settings | Không có tab; nằm trong menu Tùy chọn và Xem, app tự nhớ cỡ cửa sổ, cột và tab | |

Cũng bỏ: **cột "Suspicious"** (cộng điểm đáng ngờ cho file không có chữ ký số, trong khi các app tự làm của chủ dự án thường không có chữ ký), **treo tiến trình** (dùng hàm không có tài liệu), **"Efficiency mode"** (EcoQoS chỉ có từ Windows 11, trên Windows 10 gần như chỉ là hạ ưu tiên), **xóa bộ nhớ đệm** (Windows tự trả phần này khi app cần).

### Để sau 1.0.0, theo thứ tự đáng làm
1. Báo CPU bị giảm xung khi đang tải nặng, hữu ích cho laptop nóng.
2. Chỉ đích danh driver gây chậm. Khó nhất, cần ghi vết nhân Windows; chỉ làm khi luật 8 thật sự hay xuất hiện.

## B13. Dùng lại từ app có sẵn

| Lấy từ app trước | Dùng cho |
|---|---|
| `build.rs`, `app.manifest`, `.cargo/config.toml` | Icon, phiên bản, chỉ nạp DLL từ System32. Manifest đổi sang `asInvoker` |
| `src/ui/mod.rs`, `src/ui/view.rs` | Cửa sổ, ListView ảo, DPI, sắp xếp |
| `src/win/process.rs` | Đóng nhẹ, buộc đóng, kiểm tra lại trước khi đóng |
| `src/win/file_info.rs`, `src/win/icon.rs` | Tên hãng, icon |
| Phần quản lý app khởi động | Tab Khởi động, bật tắt và hoàn tác |
| `src/install.rs`, hàm `create_shortcut` | Lối tắt Start Menu |
| `scripts/measure.ps1`, `scripts/screenshot.ps1` | Đo RAM, CPU; chụp giao diện |
| `tests/delete_guard.rs` | Mẫu cho bài thử ở luật B1.3 |

Chép file cần dùng sang repo mới, không tạo thư viện chung. Nút "Mở app trước": tìm trong khóa `Uninstall` của Windows; chưa cài thì ẩn nút dọn.

## B14. Giấy phép

- WinRust cho chọn **MIT hoặc Apache-2.0**. Kế hoạch này mô tả cách làm bằng lời, nên AI viết code không cần mở hay chép code của họ, và khi đó không có nghĩa vụ gì thêm. Nên ghi một dòng cảm ơn trong README.
- Nếu có chép một đoạn đáng kể: chọn MIT, giữ dòng `Copyright (c) 2026 Lemxy` và toàn văn giấy phép MIT trong file `GIAY-PHEP-BEN-THU-BA.txt`, gửi kèm bản phát hành.
- Repo WinRust có thông báo từ chối cho Anthropic dùng nội dung của họ để huấn luyện AI. Thông báo nói người khác vẫn dùng được theo giấy phép, và hai file giấy phép không có điều khoản nào thêm về việc này.
- App này dùng **GPL-2.0-or-later**. Để toàn văn trong file `LICENSE` và ghi `license = "GPL-2.0-or-later"` trong `Cargo.toml`. Dùng code MIT được. Crate `windows` cho chọn MIT hoặc Apache-2.0: chọn MIT, ghi vào `GIAY-PHEP-BEN-THU-BA.txt`.

## B15. Rủi ro

| Rủi ro | Cách giảm |
|---|---|
| Đóng nhầm tiến trình làm màn hình xanh | `IsProcessCritical`, danh sách khóa, thử ở giai đoạn 3 |
| Mất file chưa lưu | Luôn đóng nhẹ trước, hỏi trước khi buộc đóng, mặc định Hủy |
| Kết luận sai làm người dùng đóng nhầm app | Chờ 10 giây, viết "đọc ghi nhiều nhất" chứ không "do", số lỗi thì không kết luận |
| Windows đổi cấu trúc dữ liệu | Bài thử đối chiếu và cách dự phòng ở mục B5 |
| Không thắng được Task Manager về độ nhẹ | Đo Task Manager từ giai đoạn 0, đo lại mỗi giai đoạn, thua ở giai đoạn 2 thì dừng và đổi cách làm |
| Nhiều tab làm app nặng dần | Tab không mở thì không đọc; tăng trên 10% phải giải thích |
| Dừng nhầm dịch vụ | Hỏi trước, kể dịch vụ phụ thuộc, không đổi kiểu khởi động nên khởi động lại máy là về như cũ |
| SmartScreen cảnh báo vì exe không có chữ ký số | Bình thường với app tự làm; ghi SHA-256 trong Release |
| GitHub không chạy được | Thử ngay đầu giai đoạn 0; bị chặn thì AI build trên Linux, bài thử Windows chạy trên máy chủ dự án |
| Đã xóa `taskmgr.exe` mà app hỏng | Xóa ở bước cuối, giữ `WinSxS`, cách cứu ở mục A8 đã thử trên máy ảo |
| Windows Update đưa file gốc trở lại | Lớp 1 vẫn giữ; app báo và có nút xóa lại |
| Task Manager không mở được vì app hỏng hoặc bị xóa | Tự kiểm tra trước khi ghi registry, thứ tự gỡ, file `.bat` và lệnh cứu ở mục A8 |
| Diệt virus báo động khi thay Task Manager | Thử với Defender ở giai đoạn 7. Bị chặn thì tôn trọng: báo người dùng, không tìm cách né |
| Người dùng quên đã tắt lớp bảo mật | Dòng nhắc ở tab Vì sao chậm, Windows Update có ngày hết hạn, gỡ app thì hỏi hoàn tác |
| Lộ thông tin cá nhân qua repo public | Luật 12 ở mục B1 |
| Bài thử Windows bị bỏ qua vì phải chạy tay | Chưa có file kết quả từ máy thật thì giai đoạn đó chưa xong |

## B16. Đã kiểm tra gì, chưa kiểm tra gì

**Đã làm (25/12/2026):**
- Đọc code Task Manager của WinRust (`plugins/rtaskmgr-win32`, bản `f16ca0e`) cùng phần cài đặt và các hàm chung mà nó dùng. Phần đọc số liệu, kết luận, đóng app, trang Speed đọc kỹ; phần vẽ giao diện chỉ xem lướt.
- Đọc code các app trước của chủ dự án.
- Biên dịch thử khai báo: các hàm Windows chính ở mục B5 và B6 có trong crate `windows` 0.101.
- Build từ Linux sang exe Windows bằng Rust 1.101, crate `windows` 0.101, đích `x86_64-pc-windows-gnu`: được. Kích thước 256 byte và vị trí các trường 8, 16, 32, 40, 48, 200, 232, 240 ở mục B5 khớp khai báo struct lúc biên dịch.

**Chưa làm:**
- Exe thử đó chưa chạy trên Windows; chạy trên Wine thì Wine bị lỗi nên không có kết quả. Chưa thử build app trước bằng cách này.
- Chưa thử lấy đường dẫn `MsMpEng` bằng bước 2 và 3 ở mục B5 trên máy đích.
- Chưa chạy WinRust, chưa đo gì trên Windows. Bảng B3 là mục tiêu; chưa đo Task Manager trên máy đích nên chưa biết phải thắng con số nào.
- Chưa biết bộ đếm PDH trên máy đích có hoạt động không.
- Chưa thử thay, xóa, khôi phục `taskmgr.exe` và năm mục Tăng tốc trên Windows. Chưa biết repo public có chạy được GitHub Actions không.
- Các ngưỡng ở mục B8 chưa thử với máy thật.

**Nguồn chính:**
- WinRust: https://github.com/HuhDept/WinRust
- `NtQuerySystemInformation`: https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntquerysysteminformation
- `IsProcessCritical`: https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-isprocesscritical
- `IsHungAppWindow`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-ishungappwindow
- Cách Task Manager tính CPU: https://learn.microsoft.com/en-us/troubleshoot/windows-client/performance/cpu-usage-exceeds-100
- EcoQoS: https://learn.microsoft.com/en-us/windows/win32/procthread/quality-of-service
- Kiểu chiếm Task Manager qua registry bị virus lợi dụng: https://attack.mitre.org/techniques/T1546/012
- Vòng đời LTSC 2021: https://learn.microsoft.com/en-us/lifecycle/products/windows-10-enterprise-ltsc-2021
- Phí GitHub Actions: https://docs.github.com/billing/managing-billing-for-github-actions/about-billing-for-github-actions
- `PROCESS_MEMORY_COUNTERS_EX2` (cần Windows 10 22H2): https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2
- Lấy đường dẫn không cần quyền quản trị (nguồn cộng đồng, không phải Microsoft): https://github.com/fafalone/ProcessPaths
- Tạm dừng Windows Update bằng chính sách: https://learn.microsoft.com/en-us/windows/deployment/update/waas-configure-wufb
- ListView ảo không hỗ trợ chia nhóm: https://learn.microsoft.com/en-us/windows/win32/controls/lvm-enablegroupview
- Memory integrity: https://learn.microsoft.com/en-us/windows/security/hardware-security/enable-virtualization-based-protection-of-code-integrity
