# Thay đổi

## 1.0.0
- Bản chính thức đầu tiên, gồm mọi phần của các bản 0.x.
- Cửa sổ hiện sớm hơn ở lần mở đầu tiên sau khi bật máy: app chỉ đọc số liệu và nạp biểu tượng sau khi cửa sổ đã hiện.
- Bộ đo lần mở đầu tiên chạy hai lượt, mỗi lượt một app được mở trước, vì app mở trước luôn chậm hơn. Bộ đo đặt tạm tab mở đầu của app về Tiến trình và trả lại sau khi đo.

## 0.9.0
- Tab Tăng tốc với năm mục: nguồn hiệu năng cao, giảm hiệu ứng hình ảnh, tắt ghi hình game, tạm dừng Windows Update 7 hoặc 35 ngày, tắt bảo vệ nhân. Mỗi mục ghi rõ được gì, mất gì và trạng thái đọc từ Windows. Không mục nào bật sẵn.
- App nhớ cài đặt cũ trước khi đổi. Nút Hoàn tác trả lại đúng như trước, kể cả khi trước đó Windows chưa có cài đặt đó. Nơi khác đã đổi tiếp thì app hỏi, không tự trả lại.
- Hai mục giảm bảo mật nằm riêng, luôn hỏi trước. Khi đang bật, tab Vì sao chậm nhắc kèm nút Hoàn tác.
- Mục máy không có, đang tắt sẵn hoặc do chính sách khác quản lý thì app ghi rõ và không đổi gì.
- Thực đơn Tùy chọn > Tab khi mở app: chọn tab luôn hiện đầu tiên, hoặc tab dùng lần cuối.
- Sửa chữ và nút bị vẽ chồng khi cuộn, và đường kẻ bị đứt dưới hàng tab.
- Khi gỡ app, app hỏi có hoàn tác luôn các mục Tăng tốc không.

## 0.8.0
- Thực đơn Tùy chọn > Thay Task Manager của Windows: Ctrl+Shift+Esc, thanh tác vụ, nút Start, ô Run và ô tìm đều mở QCTaskManager. Mặc định tắt, tắt lại lúc nào cũng được.
- App chỉ được dùng thay sau khi bản chép vào Program Files tự kiểm tra đạt. Nếu app khác đang thay Task Manager thì QCTaskManager không ghi đè.
- Mục riêng để xóa hẳn file Task Manager của Windows và mục lấy lại. App kiểm tra trước là Windows còn bản dự phòng, và lỗi giữa chừng thì để lại như cũ. Nếu bản cập nhật Windows đưa Task Manager trở lại, app báo một dòng, không tự xóa.
- Có mục cập nhật bản đã cài và mục gỡ. Khi gỡ, Task Manager của Windows trở lại trước rồi app mới bị xóa.
- File Khoi-phuc-Task-Manager.bat trong thư mục cài để lấy lại Task Manager khi app không mở được.
- Mở app lần nữa thì cửa sổ đang có được đưa lên, kể cả khi cửa sổ đó có quyền quản trị.

## 0.7.0
- Tab Vì sao chậm: nói bằng câu dễ hiểu máy đang chậm vì gì, app nào gây ra và nên làm gì. Nhận ra app bị treo, thiếu RAM, sắp hết bộ nhớ, app chiếm CPU, CPU đầy, ổ đĩa bận hoặc phản hồi chậm, và driver ngốn CPU.
- Nút Xem tiến trình đưa thẳng tới app đó trong tab Tiến trình.
- Kết luận nặng nhất hiện ở dòng cuối cửa sổ tại mọi tab. Bấm vào đó để mở tab Vì sao chậm.
- Một chuyện phải kéo dài khoảng 10 giây mới được báo, để không báo nhầm. Số nào không đọc được thì app nói rõ và không kết luận.
- Sửa cột Mạng: có lúc số liệu đến trễ vài giây, hiện 0 rồi vọt lên.
- Giải thích 30 tiến trình hay gặp của Windows theo tài liệu Microsoft. Tên khác thì app nói "Chưa rõ", không đoán.

## 0.6.0
- Tab Khởi động: xem, tắt và bật app tự chạy khi đăng nhập. Chưa gồm app cài từ Microsoft Store.
- Tab Dịch vụ: xem, chạy, dừng và khởi động lại dịch vụ. App luôn hỏi trước, kể tên dịch vụ sẽ dừng theo và không đổi kiểu khởi động.
- Tab Người dùng: ai đang đăng nhập, app của họ dùng bao nhiêu CPU, RAM; ngắt kết nối hoặc đăng xuất.
- Nút Ít chi tiết hơn: cửa sổ nhỏ chỉ có các app đang mở và nút Đóng app.
- Thực đơn Xem có thêm hai cột cho từng app: Mạng (cần quyền quản trị) và Card đồ họa. Mặc định tắt, khi tắt thì app không đọc phần này.
- App nhớ tab mở lần cuối, cỡ cửa sổ, cột đã bật và mục Luôn ở trên cùng.

## 0.5.0
- Tab Hiệu năng: biểu đồ 60 giây của CPU, RAM, từng ổ đĩa (ghi rõ SSD hay HDD), card mạng và card đồ họa.
- Tab Chi tiết: mỗi tiến trình một dòng, có trạng thái, tên người dùng và mô tả.
- Trong tab Chi tiết, chuột phải để kết thúc cả cây tiến trình, đổi mức ưu tiên hoặc chọn nhân CPU.
- Ctrl+Tab để đổi tab. Rời tab nào thì app thôi đọc số liệu của tab đó.

## 0.4.0
- Đóng app bằng nút Đóng app, phím Delete hoặc chuột phải. App được đóng nhẹ trước, như bấm X, nên vẫn hỏi lưu file.
- Chỉ mời buộc đóng khi app bị treo hoặc không có cửa sổ, và luôn hỏi lại trước khi làm.
- Khóa các tiến trình mà Windows cần, kèm lý do. Nếu app đã tự đóng thì không đóng nhầm app khác.
- Thực đơn Tệp: chạy tác vụ mới, khởi động lại Explorer, mở lại với quyền quản trị.
- Chuột phải: mở thư mục chứa file, thuộc tính, chép dòng.

## 0.3.0
- Tab Tiến trình: chia ba nhóm Ứng dụng, Chạy nền và Windows; gộp các tiến trình cùng app; hiện CPU, RAM, tốc độ đọc/ghi và tô màu theo mức dùng.
- Bấm đầu cột để sắp xếp, gõ vào ô tìm để lọc (Ctrl+F), F5 để làm mới ngay, chọn tốc độ làm mới trong thực đơn Xem.
- Thu nhỏ cửa sổ thì app dừng đọc hẳn. Mở app lần nữa thì cửa sổ đang có được đưa lên.
- Bản này chỉ xem, chưa đóng được app.
- Cửa sổ hiện sớm hơn: danh sách được đọc trong lúc dựng cửa sổ, phần nặng của Windows chỉ nạp khi cần.
- Bộ đo ghi thêm số chỉ số thắng, thua ở cuối file kết quả.

## 0.2.0
- Đọc được danh sách tiến trình, CPU, RAM, ổ đĩa, dịch vụ và cửa sổ đang mở. Chưa có giao diện cho phần này.
- Thêm `3-xuat-so-lieu.bat`: ghi số liệu ra file để đối chiếu với Task Manager.

## 0.1.0
- Cửa sổ trống đầu tiên, chưa có tính năng nào.
- Bộ đo tốc độ mở, RAM và CPU của Task Manager trên máy bạn, để có con số app phải vượt qua.
