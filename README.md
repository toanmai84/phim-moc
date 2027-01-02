# <img src="assets/phimmoc.png" width="40" alt=""> Phím Mộc

Bộ gõ tiếng Việt cho Windows, viết bằng Rust, dựa trên **Text Services Framework (TSF)**.

Tên viết không dấu: **PhimMoc** (dùng cho crate, file và registry). "Mộc" là mộc mạc: gọn, nhẹ, không quảng cáo, không thu thập dữ liệu. Nó cũng gợi tới những phím gỗ làm cẩn thận, gõ êm.

**Tác giả:** Mai Mỹ Toàn. Phát triển cùng Claude, trợ lý AI của Anthropic. Mã nguồn mở theo giấy phép MIT hoặc Apache-2.0.

> Trạng thái: **bản 2.3.0**. Đã thử gõ trong Notepad, Notepad++, Word, Excel, PowerPoint, LibreOffice Writer, Edge, Chrome, Firefox, File Explorer, Windows Terminal, Obsidian, trình soạn thảo kiểu VS Code, ứng dụng Qt, ứng dụng Tk (như IDLE của Python), GTK, Java Swing và các ô nhập Win32 kiểu cũ.

## In English

**Phím Mộc** (PhimMoc) is a free, open-source Vietnamese input method (IME) for Windows 10/11, written in Rust on the Text Services Framework. It supports Telex and VNI typing, spell checking, correction of common misspellings (such as mixed-up hỏi and ngã tones), a customisable toggle shortcut, text macros, a Vietnamese/English mode remembered per app, and conversion of text (legacy Vietnamese encodings, letter case, removing diacritics).

- **Download:** `phimmoc-setup.exe` on the [releases page](https://github.com/toanmai84/phim-moc/releases). Uninstall from *Settings → Apps → Installed apps*.
- **What the installer changes:** installs into `Program Files\PhimMoc`, registers the input method, adds it to your Vietnamese keyboards, turns off the Windows Ctrl+Shift layout hotkey, which clashes with the Vietnamese/English toggle, and adds a scheduled task. Windows tends to switch keyboards when you sign in or unlock the screen; the task runs a small helper that selects Phím Mộc again, watches for about a minute and exits. If you pick another keyboard meanwhile, it stops. It asks Windows for the current keyboard and for the time of the last key press or mouse action, never which key it was, and records nothing. It does nothing if Vietnamese is not the first language in your list. Uninstalling restores that hotkey and removes the task and the helper.
- **Code signing:** see the [code signing policy](#chính-sách-ký-số-code-signing-policy).
- **License:** MIT or Apache-2.0, at your option.

### Privacy

This program will not transfer any information to other networked systems. It contains no networking code, no telemetry and no advertising. What you type is never stored. To tell an English sentence from a Vietnamese one, the input method looks at the few words just before the caret in the box you are typing in; they stay in that app's memory and go nowhere else. When you press the toggle key twice to fix a sentence, it reads at most 1000 characters before the caret (or the selected text) in the same way. English words you had to correct are remembered only in that app's memory, until you close it. To correct misspellings it also looks at the neighbouring words, and remembers the last 16 corrections with a few characters before each (to know when to take one back) and up to 16 words you did not want corrected; these too stay only in that app's memory until you close it. If you turn on automatic capitalisation (off by default), it looks at most 128 characters before the caret when you start a word, in English mode too, and keeps none of them. If the input method hits an internal error, it writes the time, its version, the application name and the place in the source code to your own registry (the last 5 at most); this leaves your PC only if you copy the text from the About window and send it yourself. The *Xem bản mới…* (see new versions) button in the About window only opens the releases page in your web browser.

## Cài đặt

Chạy `phimmoc-setup.exe` (Windows 10/11 x64, Windows 11 ARM64) rồi bấm **Cài đặt**. Muốn tự build thì dùng `.\scripts\build-setup.ps1`, file nằm ở `dist\phimmoc-setup.exe`. Bộ cài là một file duy nhất, không cần thư viện nào khác. Nó làm các việc sau:

- Chép DLL x64, x86 (máy ARM64: thêm DLL ARM64) và cửa sổ cài đặt vào `Program Files\PhimMoc`, đăng ký với Windows (cần quyền quản trị).
- Thêm Phím Mộc vào ngôn ngữ Tiếng Việt của bạn và đặt làm bàn phím mặc định của Tiếng Việt. Bấm **Alt+Shift** hoặc **Win+Space** để chọn.
- Tắt phím nóng Ctrl+Shift của Windows (đổi bàn phím), vì trùng với phím đổi V/E.
- Chỉ khi bạn đánh dấu vào ô hỏi: ẩn bàn phím Telex, VNI có sẵn của Windows, vì chúng cũng hiện "VIE" nên hay bị chọn nhầm. Ô này chỉ hiện khi bạn đang có chúng trong danh sách bàn phím. Gỡ Phím Mộc thì chúng được trả lại.
- Thêm tác vụ *PhimMoc* vào Task Scheduler. Khi bạn đăng nhập hay mở khoá màn hình, Windows hay tự đổi sang bàn phím khác; tác vụ này chạy một chương trình nhỏ **chọn lại Phím Mộc**, canh khoảng một phút rồi thoát. Bạn đổi sang bàn phím khác trong lúc đó thì nó thôi. Nó hỏi Windows đang dùng bàn phím nào và lần cuối có ai chạm vào bàn phím hay chuột là lúc nào, không biết phím nào được bấm, không ghi lại gì. Nếu Tiếng Việt không đứng đầu danh sách ngôn ngữ của bạn, hoặc bạn bật "mỗi cửa sổ một bàn phím" của Windows, thì nó không can thiệp.
- Thêm *Cài đặt Phím Mộc* và *Ô gõ nhanh Phím Mộc* vào menu Start.

Chạy bản mới đè lên bản cũ là nâng cấp; ứng dụng đang mở cần mở lại để dùng bản mới. Gỡ trong **Settings → Apps → Installed apps**: phím nóng và bàn phím của Windows được trả lại như cũ, cài đặt của Phím Mộc được xoá, trừ khi bạn chọn *Gỡ, giữ lại gõ tắt và cài đặt*.

Phím Mộc không tự cập nhật. Muốn xem có bản mới không, bấm *Xem bản mới…* trong cửa sổ *Giới thiệu*.

**Máy có nhiều tài khoản Windows:** bộ cài chỉ thêm bàn phím cho tài khoản đang cài. Ở tài khoản khác, mở *Cài đặt Phím Mộc* trong menu Start, bấm *Kiểm tra bộ gõ…* rồi đồng ý sửa. Gỡ cũng chỉ dọn cài đặt của tài khoản đang gỡ.

Chạy không hỏi: `phimmoc-setup.exe --install --silent` hoặc `--uninstall --silent`; thêm `--hide-windows-keyboards` khi cài để ẩn bàn phím Telex, VNI của Windows, `--keep-settings` khi gỡ để giữ cài đặt. Mã thoát: 0 là xong; 3 là đã xong nhưng Windows không cho tạo hay xoá tác vụ *PhimMoc*, hoặc không ẩn được hai bàn phím kia; số khác là chưa xong.

Với bộ cài MSI: `msiexec /i phimmoc.msi /qn` hoặc `msiexec /x phimmoc.msi /qn`; thêm `HIDEWINDOWSKEYBOARDS=1` khi cài, `KEEPSETTINGS=1` khi gỡ.

Bộ cài hiện **chưa có chữ ký số được Windows tin cậy**, nên Windows có thể báo "không rõ nhà phát hành". Máy bật **Smart App Control** (Windows 11, trong *Windows Security → App & browser control*) thì không chỉ báo: Windows chặn luôn bộ cài, và nếu bật sau khi đã cài thì ứng dụng mở mới không nạp được bộ gõ. Trên máy đó hiện chưa dùng được Phím Mộc. Xem [Chính sách ký số](#chính-sách-ký-số-code-signing-policy).

## Cách dùng

- **Ctrl+Shift** (bấm rồi thả) hoặc click nút **V/E** trên taskbar: đổi tiếng Việt / tiếng Anh. Mỗi ứng dụng nhớ chế độ của riêng nó, kể cả sau khi mở lại; phần web nằm trong một ứng dụng thì theo ứng dụng đó, cửa sổ dòng lệnh thì theo chương trình chạy trong đó.
- **Quên đổi V/E mà gõ nhầm cả câu**: bấm Ctrl+Shift **hai lần liền**, hoặc bấm đúp nút V/E trên taskbar, câu vừa gõ được chữa ngay tại chỗ và bộ gõ chuyển sang chế độ đúng để bạn gõ tiếp. `hoom nay ddi hocj` → hôm nay đi học; "Thí í the bét" → This is the best; "gửi em cái lít" → gửi em cái list. Bộ gõ tự nhận ra từ nào hỏng, từ đã đúng thì để yên. Không vừa ý thì bấm hai lần nữa, chữ trở lại như cũ. Bôi đen một đoạn trong dòng rồi bấm thì chỉ chữa đoạn đó. Cũng có trong menu của nút V/E: *Chữa câu vừa gõ*. Không dùng được ở nơi không cho bộ gõ sửa chữ đã gõ: Excel, Windows Terminal, Google Docs, ứng dụng Qt, GTK, Java, Tk.
- **Phím gỗ V/E cạnh con trỏ**: mỗi lần bạn đổi V/E, một phím gỗ nhỏ hiện ngay dưới con trỏ chưa tới một giây, khỏi phải liếc xuống taskbar. Nó không nhận chuột, không lấy focus và không hiện trong game. Cả hai thứ trên tắt được trong cửa sổ cài đặt.
- **Phím tắt đổi V/E tự ghép**: trong *Gõ tắt và cài đặt…*, trang *Phím tắt V/E*, đánh dấu Ctrl, Alt, Shift tuỳ ý rồi chọn thêm một phím (Space, F1–F12, chữ cái, chữ số, `~`…), hoặc để *(không)* nếu chỉ dùng các phím kia: Alt+Z, Ctrl+~, F9, Alt+Shift, một mình Ctrl hay một mình Shift (bấm rồi thả nhanh) đều được. Bỏ trống hết thì chỉ đổi bằng nút V/E, hợp với người chơi game. Dòng chữ bên dưới cho biết phím nào đang dùng, và vì sao một tổ hợp không dùng được (Ctrl+C, Alt+F4…). Phím đã chọn thì ứng dụng không nhận nữa, ví dụ Ctrl+Space để gợi ý mã. Phần mềm khác giữ phím ở mức hệ thống (lớp phủ của NVIDIA giữ Alt+Z) thì bộ gõ không thấy phím đó: hãy chọn phím khác.
- **Chuột phải vào nút V/E**: chọn Telex, Telex đơn giản hoặc VNI, và kiểu đặt dấu (oà, uý hay òa, úy). Áp dụng cho mọi ứng dụng.
- **Xoá lùi** bỏ đúng chữ cuối đang thấy: "tiếng" thành "tiến", dấu thanh giữ nguyên.
- **Quay lại sửa từ vừa gõ**: lỡ bấm dấu cách hay dấu câu thì xoá lùi về rồi gõ tiếp, ví dụ `Vieet`, dấu cách, xoá lùi, `j` → Việt. Windows Terminal và phần mềm cũ (Notepad++…) không cho bộ gõ đọc chữ đã gõ nên không làm được việc này.
- **Gõ tắt**: chuột phải vào nút V/E, chọn *Gõ tắt và cài đặt…*, mở trang *Gõ tắt* rồi thêm chữ tắt (ví dụ `ko` → không). Khi gõ, bấm dấu cách, Enter hoặc dấu câu thì chữ tắt được thay; `Ko` ra Không, `KO` ra KHÔNG. Không thay trong địa chỉ hay đường dẫn (`vnexpress.vn`). Nội dung có `{ngày}`, `{giờ}` thì ra ngày giờ lúc gõ (24/12/2026, 17:45). Muốn giữ nguyên một từ tiếng Anh hay bị bỏ dấu (`mix` → mĩ), thêm chữ tắt giống hệt nội dung: `mix` → mix. Chữ tắt viết liền, tối đa 16 ký tự, có thể chứa chữ số và ký hiệu: `t7` → thứ Bảy, `g.h` → GitHub, `->` → →. Loại có số, ký hiệu chỉ chạy ở nơi cho bộ gõ đọc chữ đứng trước con trỏ, nên không dùng được trong Windows Terminal và phần mềm cũ (Notepad++…).
- **Bật/tắt gõ tắt**: chuột phải vào nút V/E, chọn *Dùng gõ tắt* (cửa sổ cài đặt cũng có ô này). Tắt thì mọi chữ được giữ nguyên như đã gõ, còn bảng gõ tắt vẫn nằm đó, bật lại là dùng tiếp.
- **Nhập file… / Xuất file…** (cùng cửa sổ): sao lưu bảng gõ tắt hoặc chuyển sang máy khác. File chữ UTF-8, mỗi dòng một mục `chữ tắt:nội dung`, cùng kiểu với file gõ tắt của UniKey. Dòng có chữ tắt dài quá 16 ký tự hay chứa dấu cách, hoặc nội dung dài quá 500 ký tự hay có phím Tab, thì bị bỏ qua; nhập xong bộ gõ báo bỏ mấy dòng và vì sao.
- **Kiểm tra bộ gõ…** (cùng cửa sổ): dùng khi Phím Mộc không hiện hoặc phím tắt không đổi được V/E. Tìm lỗi thường gặp trong cài đặt của Windows (mất khỏi danh sách bàn phím, Tiếng Việt mặc định bàn phím khác, Windows giành phím đổi V/E) và hỏi trước khi sửa.
- **Ô mật khẩu, ô email**: mặc định phím được gõ thẳng, không bỏ dấu, dù đang bật V. Gõ tắt vẫn dùng được ở ô email, ví dụ `mail` → địa chỉ của bạn. Bỏ chọn *Không gõ tiếng Việt trong ô mật khẩu, ô email* trong cửa sổ cài đặt nếu mật khẩu của bạn có dấu. Bộ gõ nhận ra ô email khi trang web hay ứng dụng khai báo ô đó là ô email; ô tên đăng nhập trên web thường không khai báo nên vẫn là ô thường. Cửa sổ ẩn danh của Chrome, Edge và mọi cửa sổ Brave không nói cho bộ gõ biết ô nào là ô email: ở đó hãy đổi sang E trước khi gõ. Nhiều trình duyệt và ứng dụng tự khoá bộ gõ ở ô mật khẩu, chỗ đó thì tuỳ chọn này không đổi được.
- **Giới thiệu…** (menu của nút V/E hoặc cửa sổ cài đặt): phiên bản, tác giả, bảng cách gõ, quyền riêng tư; có nút chép thông tin để [báo lỗi](https://github.com/toanmai84/phim-moc/issues/new/choose).
- **Trình soạn VBA của Office và phần mềm kiểu cũ** (viết bằng VB6, MFC đời trước): các cửa sổ này chỉ chứa được chữ trong bảng mã cũ của Windows, "Việt" gõ vào thành "Vi?t". Ở đó Phím Mộc để phím đi thẳng dù đang bật V, để mã và tên biến bạn viết không bị hỏng. Cần chuỗi có dấu trong VBA thì viết vào ô tính rồi đọc từ ô.
- **Công thức Excel** và bảng tính khác: tên hàm, tên ô giữ nguyên khi dòng bắt đầu bằng dấu `=` (`=if(`, `=as5+2`, `=sum(as1:ax5)`). Chữ trong ngoặc kép vẫn gõ tiếng Việt như thường.
- Cũng trong cửa sổ đó: bật/tắt **kiểm tra chính tả**. Bật (mặc định) thì từ không phải tiếng Việt giữ nguyên phím đã gõ. Chữ viết tắt có đ (`ddc` → đc, `DDHQG` → ĐHQG, `SDDT` → SĐT, `QDD` → QĐ, `DDKKD` → ĐKKD) vẫn gõ được; có D đứng ngay trước Đ thì gõ ba chữ D (`GDDDT` → GDĐT). Chữ viết tắt có nguyên âm thì viết hoa hết (`NHDDA` → NHĐA, `HDDBA` → HĐBA). Cần viết HDD thì gõ `HDDD`. Cũng gõ được zô, zậy, dzô, địa danh Tây Nguyên (Plông, Prông, Păh, Đrắk) và từ mượn viết liền (ôtô, alô, balô, kilômét, bêtông, vắcxin, axít, Kitô, Lênin).
- **Phím [ ra ơ, phím ] ra ư** (Telex, mặc định tắt): `n][cs` → nước. Gõ đúp `[[` thì ra dấu `[`. Đừng bật nếu bạn hay viết mã.
- **Gõ nhanh phụ âm** (mặc định tắt): đầu từ `cc` ch, `gg` gi, `kk` kh, `nn` ng, `pp` ph, `qq` qu, `tt` th, `f` ph, `j` gi; cuối từ `g` ng, `h` nh, `k` ch. Ví dụ `ccaof` → chào, `nhah` → nhanh, `cagf` → càng. Gõ đủ như thường vẫn được. Chỉ đổi khi ra âm tiết đúng, nên cc, ok, file vẫn nguyên; nhưng tag, fan thì thành tang, phan.
- **Gõ lỡ tay thì tự sửa** (khi bật kiểm tra chính tả): giữ Shift hơi lâu (`VIeetj` → Việt, `THanh` → Thanh), cả Telex lẫn VNI. Riêng Telex còn sửa: quên dấu mũ (`vietj` → việt, `nhieuf` → nhiều, `benhj` → bệnh), phím `w` tới sớm một nhịp (`chwua` → chưa, `giwof` → giờ), thừa một phím dấu (`looxix` → lỗi, `tieesngs` → tiếng), hai phím cạnh nhau bị lộn thứ tự (`khoogn` → không, `hagnf` → hàng). Bộ gõ sửa lúc gõ xong từ, và chỉ khi có một cách hiểu hơn hẳn: `muons` → muốn, còn `thuocs` có thể là thuốc hay thước nên để nguyên. Muốn giữ đúng các phím đã gõ thì xoá từ đó rồi gõ lại y như vậy.
- **Sửa chữ viết sai chính tả** (mặc định bật, tắt được trong cửa sổ cài đặt; chạy khi bật kiểm tra chính tả): lẫn hỏi với ngã (suy nghỉ → suy nghĩ, nghĩ ngơi → nghỉ ngơi, sữa chữa → sửa chữa, củng vậy → cũng vậy), s với x (sử lý → xử lý, bổ xung → bổ sung), ch với tr (câu truyện → câu chuyện), d với gi (dải quyết → giải quyết), thiếu hay thừa chữ cuối (khôn biết → không biết, cảnh sác → cảnh sát), ng với ngh, g với gh, c với k (nghành → ngành, ngề → nghề). Bộ gõ nhìn từ đứng cạnh rồi mới sửa, nên "đang nghỉ ở nhà", "củng cố", "một nửa", "chim sẻ" vẫn nguyên; chỗ nào hai cách viết đều có lý thì để yên. Có chữ phải đợi gõ xong từ sau mới biết là sai. Muốn giữ chữ của mình thì xoá đi gõ lại y như vậy: chữ đó không bị sửa nữa cho tới khi đóng ứng dụng. Tên riêng như Nguyễn Trãi không bị đụng tới. Sửa cả khi gõ Telex lẫn VNI.
- **Tự viết hoa đầu câu** (mặc định tắt): đánh dấu *Tự viết hoa chữ đầu câu* trong cửa sổ cài đặt thì chữ đầu ô, đầu dòng và sau dấu `.` `!` `?` tự thành chữ hoa, cả khi để E. Bộ gõ dựa vào chữ thật đứng trước con trỏ, nên không viết hoa sau chữ viết tắt (TP., v.v., e.g.), sau dấu ba chấm, trong địa chỉ web, email, đường dẫn, và ở ô khai là để nhập địa chỉ, tên file, mật khẩu, tên đăng nhập, tìm kiếm. Không muốn viết hoa thì bấm xoá lùi ngay sau chữ đó: chữ thường trở lại. VS Code, Visual Studio, Windows Terminal và vài trình viết mã khác được loại sẵn; muốn loại thêm hay cho lại ứng dụng nào thì chọn nó ở trang *Từng ứng dụng*. Nơi không cho bộ gõ đọc chữ đã gõ (Google Docs, Excel, Notepad++, cửa sổ dòng lệnh) thì chữ để nguyên như bạn gõ.
- **Từ tiếng Anh**: password, office, error, message, horror, offload, Russia, www giữ đủ chữ; data, keep, root, more, does, down, soon, taxi trở lại nguyên chữ khi gõ xong từ. Tên ghép như test1, test_case, và đơn vị như 65w cũng giữ nguyên. Từ trùng với chữ Việt có nghĩa (now → nơ, see → sê) mà đứng riêng thì không đoán được: đổi sang E, thêm vào bảng gõ tắt như trên, hoặc sửa nó một lần (xoá rồi gõ lại cho ra đúng từ tiếng Anh, hay bấm Ctrl+Shift hai lần): từ đó tới khi đóng ứng dụng, bộ gõ nhớ và giữ nguyên từ ấy. Gõ đúp để huỷ dấu vẫn dùng được: `carr` → car, `tesst` → test.
- **Tên và chữ viết tắt nước ngoài** trong câu tiếng Việt giữ đủ chữ: Vietjet, NASA, Moscow, Luffy, Mississippi, các CEOs, thế kỷ XIX, 30 kW, pin AAA. Vài cụm quen dùng cũng vậy: pro max, xe bus, sale off, check var, quán bar. Tên hay gặp viết hoa giữa câu cũng vậy: cô Mary, Los Gatos, thẻ Visa. Chữ W viết tắt tên đệm cũng còn nguyên: George W. Bush. Bộ gõ nhìn từ đứng cạnh để phân biệt, nên "nhờ vả", "cho con bú", "bánh tét" vẫn là chữ Việt.
- **Câu tiếng Anh**: quên đổi sang E mà gõ cả câu tiếng Anh thì is, of, this, now, list… vẫn đúng chữ, nhờ bộ gõ để ý các từ nối như the, with, for đứng trước. Câu tiếng Việt chen từ Anh ("team bên em", "cái app í") không bị đụng tới. Lỡ có từ bị giữ nguyên phím oan thì xoá đi gõ lại đúng từ đó, chữ Việt sẽ ra. Từ đầu tiên của câu thì chưa có gì để đoán, nên có thể ra dấu, nhưng gõ xong từ sau là bộ gõ quay lại sửa: "Thí option" thành "This option", giữa câu cũng vậy, "music ò the" thành "music of the", kể cả khi hai từ liền nhau cùng chưa chắc (phần mềm không cho đọc lại chữ đã gõ, như Excel, Telegram, Notepad++, LibreOffice, ứng dụng Java, cửa sổ dòng lệnh, thì không sửa được). Chỉ dùng cho kiểu Telex, khi đang bật kiểm tra chính tả.
- **Mã và ký hiệu khi gõ VNI**: A4, B5, H2O, U23, khí CO2, lớp A2 giữ nguyên chữ số (CO2, A2 phải đứng sau một từ viết thường; A1, A3 thì sau "giấy", "lái", "lớp", "phòng"… vì "châu Á", "tiếng Ả Rập" cũng viết hoa). Kể tên chữ cái ("chữ a4", "a1, a2, a3") thì vẫn ra chữ có dấu.
- **Phím Esc bỏ dấu** (mặc định tắt): từ đang gõ lỡ bị bỏ dấu thì bấm Esc để lấy lại các phím đã gõ, `tét` → test, rồi gõ tiếp bình thường. Từ không có dấu thì Esc vẫn là của ứng dụng. Đừng bật nếu bạn dùng Vim.
- **V/E của từng ứng dụng**: trang *Từng ứng dụng* của cửa sổ cài đặt cho xem và đổi chế độ của mỗi ứng dụng, hoặc đặt sẵn E cho ứng dụng chưa dùng (chọn trong danh sách đang mở hoặc nhập tên, ví dụ `code.exe`). *Quên* thì lần mở sau ứng dụng bắt đầu bằng V, gõ như thường.
- **Gõ thẳng trong game và phần mềm tắt bộ gõ** (mặc định không ứng dụng nào dùng): có nơi chat của game chỉ ra chữ không dấu dù đang bật V. Ở trang *Từng ứng dụng*, thêm game đó, chọn *Cách gõ* là *Gõ thẳng*. Chơi thì để E: phím tới game nguyên vẹn, W A S D không bị đổi gì. Muốn chat thì đổi sang V, xong đổi lại E. Chữ có dấu được thay bằng phím xoá lùi rồi gửi chữ mới trong hàng đợi của chính cửa sổ đó, Phím Mộc không theo dõi phím của ứng dụng khác. Không phải game nào cũng nhận: game đọc phím theo cách riêng hay tắt hẳn bộ gõ thì dùng ô gõ nhanh bên dưới. Trên Windows 10, phần mềm tắt bộ gõ ngay từ lúc mở cũng vậy, vì Windows không nạp bộ gõ nào vào đó. Trong ô mật khẩu mà game tự vẽ, bộ gõ không biết đó là ô mật khẩu: hãy để E. Game có chống gian lận thì bạn tự cân nhắc.
- **Gõ bảng mã cũ** (mặc định không ứng dụng nào dùng): bản vẽ, văn bản cũ dùng font .VnTime (ABC) hay VNI-Times thì chữ gõ bằng Unicode hiện ra sai. Ở trang *Từng ứng dụng*, chọn *Cách gõ* của ứng dụng đó là *Bảng mã TCVN3* hoặc *Bảng mã VNI Windows*; sửa chính tả, gõ tắt, xoá lùi sửa từ, chữa câu và ô gõ nhanh đều chạy như thường. Xong việc thì trả về *Như thường*, vì chữ gõ ra theo bảng mã cũ chỉ đọc được với font cũ. Chữ đang có trong ô mà không chắc thuộc bảng mã đã chọn thì bộ gõ không sửa. TCVN3 không có mã riêng cho chữ hoa có dấu thanh (Ế, Ộ…): phải dùng font chữ hoa như .VnTimeH. Phần mềm kiểu cũ (VB6, Delphi, MFC đời trước) cũng gõ được, khi Windows đặt bảng mã hệ thống là Tây Âu như mặc định của bản tiếng Anh.
- **Ô gõ nhanh**: cho game và phần mềm không nhận bộ gõ. Bấm **Ctrl+Alt+G** (hoặc mở trong menu Start), gõ tiếng Việt, Enter thì chữ được gửi sang cửa sổ vừa dùng, Esc để đóng. Đổi phím nóng trong *Properties* của lối tắt. Không dùng được khi game chạy toàn màn hình độc quyền; game chạy bằng quyền quản trị thì ô báo cho biết và giữ nguyên chữ. Chữ được gửi bằng phím giả lập, nên với game có chống gian lận thì bạn tự cân nhắc.
- **Chuyển mã văn bản cũ**: chép đoạn chữ lỗi font (`ViÖt`, `Vieät`), chuột phải vào nút V/E, chọn *Chuyển mã văn bản cũ…*. Cửa sổ tự nhận ra TCVN3 (.VnTime, ABC), VNI (VNI-Times) hoặc Unicode tổ hợp, cho ra Unicode, và chuyển ngược lại được. Hộp *Kiểu chữ* đổi luôn cả đoạn sang CHỮ HOA, chữ thường, Hoa Đầu Mỗi Từ, hoặc bỏ dấu tiếng Việt (tiện đặt tên file). Chỉ chuyển chữ, không giữ định dạng. TCVN3 không phân biệt chữ hoa có dấu nên từ chỉ có một chữ hoa ("Hµ") được hiểu là Hà, trừ khi cả dòng viết hoa.
- Đổi cài đặt xong, ứng dụng đang mở dùng theo khi bạn quay lại nó.
- Cài đặt nằm ở `HKCU\Software\PhimMoc`: khoá con `Macros` là bảng gõ tắt của bạn; khoá con `Modes` chỉ có tên file chạy của ứng dụng mà bạn từng đổi V/E, kèm số 0 (V) hoặc 1 (E); khoá con `Output` chỉ có tên file chạy của ứng dụng mà bạn đã chọn *Cách gõ* khác thường, kèm số 1 (gõ thẳng), 2 (TCVN3) hoặc 3 (VNI Windows); khoá con `Capitals` chỉ có tên file chạy của ứng dụng mà bạn đã tự chọn có (1) hay không (0) viết hoa đầu câu; khoá con `Config` là các lựa chọn, mỗi giá trị là một số: `InputMethod`, `OldToneStyle`, `SpellCheck`, `FixSpelling`, `Capitalize`, `BracketVowels`, `QuickConsonants`, `EscUndoesMarks`, `UseMacros`, `TwiceRescues`, `ShowModeAtCaret`, `ToggleKey`, `VietnameseInPassword`, `Trace`.
- Ngay trong khoá đó: `PreviousLayoutHotkey`, `PreviousStartup`, `HiddenKeyboards` (cài đặt bàn phím của Windows trước khi cài, để trả lại lúc gỡ); `Faults` (5 lỗi gần nhất của bộ gõ: ngày giờ, phiên bản, tên ứng dụng, vị trí trong mã nguồn). Bản 2.1.0 trở về trước còn ghi `LastKeyboard`, `LastSignIn`, `LastUnlock`; nâng cấp thì chúng bị xoá.
- Tệp ghi vết `%LOCALAPPDATA%\phimmoc-trace.log` chỉ có khi bạn tự đặt `Trace` bằng 1 để tìm lỗi. Nó ghi tên sự kiện và tên loại cửa sổ, không ghi phím hay chữ bạn gõ. Gỡ bộ gõ thì tệp này bị xoá.

## Quyền riêng tư

Phím Mộc không gửi bất kỳ thông tin nào tới hệ thống nối mạng khác. Trong mã nguồn không có phần nào kết nối mạng. Chữ bạn gõ không được lưu lại. Để nhận ra câu tiếng Anh, bộ gõ xem vài từ ngay trước con trỏ trong ô bạn đang gõ; chúng chỉ nằm trong bộ nhớ của ứng dụng đó, không đi đâu khác. Khi bạn bấm phím đổi V/E hai lần để chữa câu, bộ gõ đọc tối đa 1000 ký tự trước con trỏ (hoặc đoạn đang bôi đen), cũng theo cách đó. Từ tiếng Anh bạn từng phải sửa chỉ được nhớ trong bộ nhớ của ứng dụng đó, đóng ứng dụng là mất. Để sửa chữ viết sai chính tả, bộ gõ cũng xem các từ đứng cạnh chữ đó, và nhớ 16 lần sửa gần nhất kèm vài chữ đứng trước (để biết khi nào phải trả lại) cùng tối đa 16 chữ bạn không cho sửa, cũng chỉ trong bộ nhớ của ứng dụng đó tới khi đóng. Nếu bạn bật tự viết hoa đầu câu (mặc định tắt), lúc bạn bắt đầu một từ, bộ gõ xem tối đa 128 ký tự trước con trỏ, cả khi để E, và không nhớ lại chúng. Nếu bộ gõ gặp lỗi bên trong, nó ghi vào registry trên máy bạn ngày giờ, phiên bản, tên ứng dụng và vị trí lỗi trong mã nguồn (tối đa 5 lỗi gần nhất); phần này chỉ rời máy khi chính bạn chép thông tin trong cửa sổ *Giới thiệu* rồi gửi đi. Nút *Xem bản mới…* chỉ mở trang tải bằng trình duyệt của bạn. ([English](#privacy))

## Chính sách ký số (Code signing policy)

Các bản phát hành hiện **chưa có chữ ký số** do tổ chức cấp chứng chỉ xác nhận. Khi có chứng chỉ, chỉ file build tự động từ mã nguồn trong kho này mới được ký, và mỗi bản đều do người duyệt xác nhận trước khi ký.

Muốn kiểm file tải về có đúng là được build từ kho này không: so SHA-256 ghi ở trang phát hành, hoặc từ bản 1.0.1 chạy `gh attestation verify phimmoc-setup.exe -R toanmai84/phim-moc`.

*Releases are not yet signed with a trusted certificate. Once we have one, only files built by GitHub Actions from this repository will be signed, and every release will be approved manually. Until then you can check a download against the SHA-256 on the releases page or, from 1.0.1 on, with the `gh attestation verify` command above.*

- **Committers and reviewers:** [Mai Mỹ Toàn](https://github.com/toanmai84)
- **Approvers:** [Mai Mỹ Toàn](https://github.com/toanmai84)
- **Privacy policy:** xem mục [Quyền riêng tư](#quyền-riêng-tư) ở trên.

## Cấu trúc

```
crates/engine   Lõi gõ tiếng Việt (Rust thuần, không phụ thuộc Windows)
crates/config   Cài đặt trong registry, dùng chung cho bộ gõ, cửa sổ cài đặt và bộ cài
crates/settings Cửa sổ cài đặt (phimmoc-settings.exe): kiểu gõ, chính tả, gõ tắt, V/E từng ứng dụng; cửa sổ chuyển mã; ô gõ nhanh; giới thiệu
crates/tsf      DLL bộ gõ TSF (phimmoc_tsf.dll)
crates/keyboard Danh sách bàn phím và phím nóng của Windows: thêm, gỡ, kiểm tra, sửa
crates/setup    Bộ cài một file (phimmoc-setup.exe): cài, nâng cấp, gỡ
tools/msi       Trình dựng bộ cài MSI (phimmoc.msi), chỉ chạy lúc đóng gói; việc cài là của Windows Installer
crates/resource Dùng khi build: nhúng biểu tượng, thông tin phiên bản, manifest
assets/         Biểu tượng (vẽ bằng scripts\ve-bieu-tuong.ps1) và manifest
crates/e2e      Kiểm thử đầu-cuối qua TSF thật: .\scripts\e2e.ps1 (cần DLL đã đăng ký)
```

## Build

Cần: Rust stable + Visual Studio Build Tools (workload *Desktop development with C++* + Windows SDK).

```powershell
.\scripts\check.ps1          # fmt + clippy + test + build x64/x86 + cargo-deny
.\scripts\check.ps1 -Quick   # nhanh: fmt + clippy + test
.\scripts\e2e.ps1            # thay DLL trong dist\ rồi gõ qua TSF vào ô RichEdit của bộ kiểm thử
.\target\x86_64-pc-windows-msvc\release\phimmoc-e2e.exe stress  # tải nặng: độ trễ mỗi phím, rò bộ nhớ và handle (khoảng 1 phút, sau khi chạy e2e.ps1)
.\scripts\real-apps.ps1      # gõ phím thật vào Notepad, Edge, Chrome, Word, Windows Terminal (tự mở, tự đóng); -Apps Word để thử riêng, -Only để lọc ca
.\scripts\settings-ui.ps1    # thử cửa sổ cài đặt trên khoá registry riêng (vài giây)
.\scripts\nho-ban-phim.ps1    # thử việc chọn lại Phím Mộc khi mở khoá, bằng Win+Space thật (khoảng một phút; chạy cargo build -p phimmoc-settings trước)
.\scripts\khay.ps1           # thử nút V/E trên thanh tác vụ và menu của nó
.\scripts\o-nhap.ps1         # gõ phím thật vào WinForms, WPF, Settings, Excel, PowerPoint, Edge, Chrome (hồ sơ tạm, không lưu gì)
.\scripts\noi-khac.ps1       # gõ phím thật vào nơi không phải ô nhập: cửa sổ kiểu game, menu, ô tự vẽ, cửa sổ lệnh cổ điển
.\scripts\cham.ps1            # gõ vào ô nhập của ứng dụng đang khựng: chữ, Enter và phím lệnh phải giữ đúng thứ tự
.\scripts\khung-khac.ps1     # gõ phím thật vào ô nhập Qt và Tk; cần -Python <python.exe có PySide6 hoặc PyQt6>
.\scripts\dll-thu.ps1        # tạm dùng DLL trong dist\ thay cho bản đã cài; -Off để trả lại
.\scripts\quick-ui.ps1       # thử ô gõ nhanh
.\scripts\tao-chung-chi.ps1  # một lần: tạo chứng chỉ tự ký để ký bộ cài
.\scripts\build-setup.ps1    # đóng gói và ký bộ cài dist\phimmoc-setup.exe
.\scripts\dong-goi-nguon.ps1 # nén mã nguồn vào dist\
.\scripts\sandbox.ps1        # thử bộ cài trên Windows sạch trong Windows Sandbox: cài, gõ, cài đè, gỡ, cài lại (~4 phút)
.\scripts\them-ban-phim.ps1     # khi phát triển: thêm Phím Mộc vào danh sách bàn phím (bộ cài tự làm việc này); -Undo để bỏ
.\scripts\tat-phim-nong-windows.ps1  # tắt phím nóng Ctrl+Shift của Windows (trùng với phím đổi V/E); -Undo để hoàn tác
```

Bộ cài phát hành được build tự động trên GitHub Actions (`.github/workflows/build.yml`). Ở đó bộ cài còn được cài, gõ thử bằng phím thật, nâng cấp từ bản đang phát hành, gỡ và cài lại trên ba máy Windows sạch: Windows Server 2022 (cùng đời với Windows 10), Windows Server 2025 (cùng đời với Windows 11) và Windows 11 ARM64. Các bài gõ trong ứng dụng thật (`real-apps`, `o-nhap`, `noi-khac`…) cũng chạy ở đó với Notepad, Notepad++, Edge, Chrome, Firefox, LibreOffice và các ô nhập Java, GTK, Qt, Tk; Word, Excel, PowerPoint và Windows Terminal thì thử trên máy của người phát triển.

## Giấy phép

Cấp phép kép, tuỳ bạn chọn một trong hai:

- Apache License 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT License ([LICENSE-MIT](LICENSE-MIT))

Trừ khi bạn nói rõ khác đi, mọi đóng góp gửi vào dự án đều được cấp phép kép như trên, không kèm điều khoản bổ sung.

Khi tham khảo các bộ gõ khác (nhiều bộ dùng GPL), chỉ đọc để hiểu hành vi, không chép mã hay bảng dữ liệu của họ.
