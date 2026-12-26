# <img src="assets/phimmoc.png" width="40" alt=""> Phím Mộc

Bộ gõ tiếng Việt cho Windows, viết bằng Rust, dựa trên **Text Services Framework (TSF)**.

Tên viết không dấu: **PhimMoc** (dùng cho crate, file và registry). "Mộc" là mộc mạc: gọn, nhẹ, không quảng cáo, không thu thập dữ liệu. Nó cũng gợi tới những phím gỗ làm cẩn thận, gõ êm.

**Tác giả:** Mai Mỹ Toàn. Phát triển cùng Claude, trợ lý AI của Anthropic. Mã nguồn mở theo giấy phép MIT hoặc Apache-2.0.

> Trạng thái: **bản 2.1.0**. Đã thử gõ trong Notepad, Notepad++, Word, Excel, PowerPoint, LibreOffice Writer, Edge, Chrome, Firefox, File Explorer, Windows Terminal, Obsidian, trình soạn thảo kiểu VS Code, ứng dụng Qt, ứng dụng Tk (như IDLE của Python), GTK, Java Swing và các ô nhập Win32 kiểu cũ.

## In English

**Phím Mộc** (PhimMoc) is a free, open-source Vietnamese input method (IME) for Windows 10/11, written in Rust on the Text Services Framework. It supports Telex and VNI typing, spell checking, text macros, a Vietnamese/English mode remembered per app, and conversion of text (legacy Vietnamese encodings, letter case, removing diacritics).

- **Download:** `phimmoc-setup.exe` on the [releases page](https://github.com/toanmai84/phim-moc/releases). Uninstall from *Settings → Apps → Installed apps*.
- **What the installer changes:** installs into `Program Files\PhimMoc`, registers the input method, adds it to your Vietnamese keyboards, turns off the Windows Ctrl+Shift layout hotkey, which clashes with the Vietnamese/English toggle, and adds a scheduled task that runs a small helper (about 3 MB of memory) while you are signed in. Windows tends to switch keyboards when the screen is unlocked; the helper remembers which one you were using and selects it again. It only asks Windows for the current keyboard and never reads what you type. Uninstalling restores that hotkey and removes the task and the helper.
- **Code signing:** see the [code signing policy](#chính-sách-ký-số-code-signing-policy).
- **License:** MIT or Apache-2.0, at your option.

### Privacy

This program will not transfer any information to other networked systems. It contains no networking code, no telemetry and no advertising. What you type is never stored. To tell an English sentence from a Vietnamese one, the input method looks at the few words just before the caret in the box you are typing in; they stay in that app's memory and go nowhere else. When you press the toggle key twice to fix a sentence, it reads at most 1000 characters before the caret (or the selected text) in the same way. English words you had to correct are remembered only in that app's memory, until you close it. If the input method hits an internal error, it writes the time, its version, the application name and the place in the source code to your own registry (the last 5 at most); this leaves your PC only if you copy the text from the About window and send it yourself. The *Xem bản mới…* (see new versions) button in the About window only opens the releases page in your web browser.

## Cài đặt

Chạy `phimmoc-setup.exe` (Windows 10/11 x64) rồi bấm **Cài đặt**. Muốn tự build thì dùng `.\scripts\build-setup.ps1`, file nằm ở `dist\phimmoc-setup.exe`. Bộ cài là một file duy nhất, không cần thư viện nào khác. Nó làm các việc sau:

- Chép DLL x64, x86 và cửa sổ cài đặt vào `Program Files\PhimMoc`, đăng ký với Windows (cần quyền quản trị).
- Thêm Phím Mộc vào ngôn ngữ Tiếng Việt của bạn và đặt làm bàn phím mặc định của Tiếng Việt. Bấm **Alt+Shift** hoặc **Win+Space** để chọn.
- Tắt phím nóng Ctrl+Shift của Windows (đổi bàn phím), vì trùng với phím đổi V/E.
- Thêm tác vụ *PhimMoc* vào Task Scheduler, chạy một chương trình nhỏ (khoảng 3 MB bộ nhớ) khi bạn đăng nhập. Nó **nhớ bàn phím bạn đang chọn**, Phím Mộc hay tiếng Anh, và chọn lại đúng cái đó sau khi khoá màn hình (Win+L) hay khởi động lại, vì Windows hay tự đổi sang bàn phím khác đúng lúc mở khoá. Nó chỉ hỏi Windows đang dùng bàn phím nào, không đọc chữ bạn gõ. Nhật ký lần gần nhất (chỉ có giờ và mã bàn phím) nằm trong thông tin ở phần *Giới thiệu*. Nếu bạn bật "mỗi cửa sổ một bàn phím" của Windows thì nó không can thiệp.
- Thêm *Cài đặt Phím Mộc* và *Ô gõ nhanh Phím Mộc* vào menu Start.

Chạy bản mới đè lên bản cũ là nâng cấp; ứng dụng đang mở cần mở lại để dùng bản mới. Gỡ trong **Settings → Apps → Installed apps**: phím nóng của Windows được trả lại như cũ, cài đặt của Phím Mộc được xoá, trừ khi bạn chọn *Gỡ, giữ lại gõ tắt và cài đặt*.

Phím Mộc không tự cập nhật. Muốn xem có bản mới không, bấm *Xem bản mới…* trong cửa sổ *Giới thiệu*.

**Máy có nhiều tài khoản Windows:** bộ cài chỉ thêm bàn phím cho tài khoản đang cài. Ở tài khoản khác, mở *Cài đặt Phím Mộc* trong menu Start, bấm *Kiểm tra bộ gõ…* rồi đồng ý sửa. Gỡ cũng chỉ dọn cài đặt của tài khoản đang gỡ.

Chạy không hỏi: `phimmoc-setup.exe --install --silent` hoặc `--uninstall --silent` (mã thoát 0 là xong); thêm `--keep-settings` khi gỡ để giữ cài đặt.

Bộ cài hiện **chưa có chữ ký số được Windows tin cậy**, nên Windows có thể báo "không rõ nhà phát hành". Máy bật **Smart App Control** (Windows 11, trong *Windows Security → App & browser control*) thì không chỉ báo: Windows chặn luôn bộ cài, và nếu bật sau khi đã cài thì ứng dụng mở mới không nạp được bộ gõ. Trên máy đó hiện chưa dùng được Phím Mộc. Xem [Chính sách ký số](#chính-sách-ký-số-code-signing-policy).

## Cách dùng

- **Ctrl+Shift** (bấm rồi thả) hoặc click nút **V/E** trên taskbar: đổi tiếng Việt / tiếng Anh. Mỗi ứng dụng nhớ chế độ của riêng nó, kể cả sau khi mở lại.
- **Quên đổi V/E mà gõ nhầm cả câu**: bấm Ctrl+Shift **hai lần liền**, hoặc bấm đúp nút V/E trên taskbar, câu vừa gõ được chữa ngay tại chỗ và bộ gõ chuyển sang chế độ đúng để bạn gõ tiếp. `hoom nay ddi hocj` → hôm nay đi học; "Thí í the bét" → This is the best; "gửi em cái lít" → gửi em cái list. Bộ gõ tự nhận ra từ nào hỏng, từ đã đúng thì để yên. Không vừa ý thì bấm hai lần nữa, chữ trở lại như cũ. Bôi đen một đoạn trong dòng rồi bấm thì chỉ chữa đoạn đó. Cũng có trong menu của nút V/E: *Chữa câu vừa gõ*. Không dùng được ở nơi không cho bộ gõ sửa chữ đã gõ: Excel, Windows Terminal, Google Docs, ứng dụng Qt, GTK, Java, Tk.
- **Phím gỗ V/E cạnh con trỏ**: mỗi lần bạn đổi V/E, một phím gỗ nhỏ hiện ngay dưới con trỏ chưa tới một giây, khỏi phải liếc xuống taskbar. Nó không nhận chuột, không lấy focus và không hiện trong game. Cả hai thứ trên tắt được trong cửa sổ cài đặt.
- **Đổi phím tắt**: trong *Gõ tắt và cài đặt…*, mục *Phím tắt đổi V/E* cho chọn Ctrl+Shift, Ctrl+Space, hoặc không dùng phím tắt (chỉ bấm nút V/E) nếu nó vướng game hay phần mềm khác. Chọn Ctrl+Space thì ứng dụng không nhận tổ hợp này nữa (gợi ý mã trong trình soạn thảo, xoá định dạng trong Word…).
- **Chuột phải vào nút V/E**: chọn Telex, Telex đơn giản hoặc VNI, và kiểu đặt dấu (oà, uý hay òa, úy). Áp dụng cho mọi ứng dụng.
- **Xoá lùi** bỏ đúng chữ cuối đang thấy: "tiếng" thành "tiến", dấu thanh giữ nguyên.
- **Quay lại sửa từ vừa gõ**: lỡ bấm dấu cách hay dấu câu thì xoá lùi về rồi gõ tiếp, ví dụ `Vieet`, dấu cách, xoá lùi, `j` → Việt. Windows Terminal và phần mềm cũ (Notepad++…) không cho bộ gõ đọc chữ đã gõ nên không làm được việc này.
- **Gõ tắt**: chuột phải vào nút V/E, chọn *Gõ tắt và cài đặt…* rồi thêm chữ tắt (ví dụ `ko` → không). Khi gõ, bấm dấu cách, Enter hoặc dấu câu thì chữ tắt được thay; `Ko` ra Không, `KO` ra KHÔNG. Không thay trong địa chỉ hay đường dẫn (`vnexpress.vn`). Nội dung có `{ngày}`, `{giờ}` thì ra ngày giờ lúc gõ (24/12/2026, 17:45). Muốn giữ nguyên một từ tiếng Anh hay bị bỏ dấu (`mix` → mĩ), thêm chữ tắt giống hệt nội dung: `mix` → mix. Chữ tắt viết liền, tối đa 16 ký tự, có thể chứa chữ số và ký hiệu: `t7` → thứ Bảy, `g.h` → GitHub, `->` → →. Loại có số, ký hiệu chỉ chạy ở nơi cho bộ gõ đọc chữ đứng trước con trỏ, nên không dùng được trong Windows Terminal và phần mềm cũ (Notepad++…).
- **Bật/tắt gõ tắt**: chuột phải vào nút V/E, chọn *Dùng gõ tắt* (cửa sổ cài đặt cũng có ô này). Tắt thì mọi chữ được giữ nguyên như đã gõ, còn bảng gõ tắt vẫn nằm đó, bật lại là dùng tiếp.
- **Nhập file… / Xuất file…** (cùng cửa sổ): sao lưu bảng gõ tắt hoặc chuyển sang máy khác. File chữ UTF-8, mỗi dòng một mục `chữ tắt:nội dung`, cùng kiểu với file gõ tắt của UniKey. Dòng có chữ tắt dài quá 16 ký tự hoặc chứa dấu cách bị bỏ qua và được báo lại.
- **Kiểm tra bộ gõ…** (cùng cửa sổ): dùng khi Phím Mộc không hiện hoặc Ctrl+Shift không đổi được V/E. Tìm lỗi thường gặp trong cài đặt của Windows (mất khỏi danh sách bàn phím, Tiếng Việt mặc định bàn phím khác, Windows giành Ctrl+Shift) và hỏi trước khi sửa.
- **Ô mật khẩu**: mặc định phím được gõ thẳng, không bỏ dấu. Bỏ chọn *Không gõ tiếng Việt trong ô mật khẩu* trong cửa sổ cài đặt nếu mật khẩu của bạn có dấu. Nhiều trình duyệt và ứng dụng tự khoá bộ gõ ở ô mật khẩu, chỗ đó thì tuỳ chọn này không đổi được.
- **Giới thiệu…** (menu của nút V/E hoặc cửa sổ cài đặt): phiên bản, tác giả, bảng cách gõ, quyền riêng tư; có nút chép thông tin để [báo lỗi](https://github.com/toanmai84/phim-moc/issues/new/choose).
- **Trình soạn VBA của Office và phần mềm kiểu cũ** (viết bằng VB6, MFC đời trước): các cửa sổ này chỉ chứa được chữ trong bảng mã cũ của Windows, "Việt" gõ vào thành "Vi?t". Ở đó Phím Mộc để phím đi thẳng dù đang bật V, để mã và tên biến bạn viết không bị hỏng. Cần chuỗi có dấu trong VBA thì viết vào ô tính rồi đọc từ ô.
- **Công thức Excel** và bảng tính khác: tên hàm, tên ô giữ nguyên khi dòng bắt đầu bằng dấu `=` (`=if(`, `=as5+2`, `=sum(as1:ax5)`). Chữ trong ngoặc kép vẫn gõ tiếng Việt như thường.
- Cũng trong cửa sổ đó: bật/tắt **kiểm tra chính tả**. Bật (mặc định) thì từ không phải tiếng Việt giữ nguyên phím đã gõ. Chữ viết tắt có đ (`ddc` → đc, `DDHQG` → ĐHQG, `SDDT` → SĐT, `QDD` → QĐ) vẫn gõ được; cần viết HDD thì gõ `HDDD`. Cũng gõ được zô, zậy, dzô, địa danh Tây Nguyên (Plông, Prông, Păh, Đrắk) và từ mượn viết liền (ôtô, kilômét, bêtông, vắcxin, axít, Kitô, Lênin).
- **Phím [ ra ơ, phím ] ra ư** (Telex, mặc định tắt): `n][cs` → nước. Gõ đúp `[[` thì ra dấu `[`. Đừng bật nếu bạn hay viết mã.
- **Gõ nhanh phụ âm** (mặc định tắt): đầu từ `cc` ch, `gg` gi, `kk` kh, `nn` ng, `pp` ph, `qq` qu, `tt` th, `f` ph, `j` gi; cuối từ `g` ng, `h` nh, `k` ch. Ví dụ `ccaof` → chào, `nhah` → nhanh, `cagf` → càng. Gõ đủ như thường vẫn được. Chỉ đổi khi ra âm tiết đúng, nên cc, ok, file vẫn nguyên; nhưng tag, fan thì thành tang, phan.
- **Gõ lỡ tay thì tự sửa** (khi bật kiểm tra chính tả): giữ Shift hơi lâu (`VIeetj` → Việt, `THanh` → Thanh), cả Telex lẫn VNI. Riêng Telex còn sửa: quên dấu mũ (`vietj` → việt, `nhieuf` → nhiều, `benhj` → bệnh), phím `w` tới sớm một nhịp (`chwua` → chưa, `giwof` → giờ), thừa một phím dấu (`looxix` → lỗi, `tieesngs` → tiếng), hai phím cạnh nhau bị lộn thứ tự (`khoogn` → không, `hagnf` → hàng). Bộ gõ sửa lúc gõ xong từ, và chỉ khi có đúng một cách hiểu: `muons` có thể là muốn hay mướn nên để nguyên. Muốn giữ đúng các phím đã gõ thì xoá từ đó rồi gõ lại y như vậy.
- **Từ tiếng Anh**: password, office, error, message, horror, offload, Russia, www giữ đủ chữ; data, keep, root, more, does, down, soon, taxi trở lại nguyên chữ khi gõ xong từ. Tên ghép như test1, test_case, và đơn vị như 65w cũng giữ nguyên. Từ trùng với chữ Việt có nghĩa (now → nơ, see → sê) mà đứng riêng thì không đoán được: đổi sang E, thêm vào bảng gõ tắt như trên, hoặc sửa nó một lần (xoá rồi gõ lại cho ra đúng từ tiếng Anh, hay bấm Ctrl+Shift hai lần): từ đó tới khi đóng ứng dụng, bộ gõ nhớ và giữ nguyên từ ấy. Gõ đúp để huỷ dấu vẫn dùng được: `carr` → car, `tesst` → test.
- **Tên và chữ viết tắt nước ngoài** trong câu tiếng Việt giữ đủ chữ: Vietjet, NASA, Moscow, Luffy, Mississippi, thế kỷ XIX, 30 kW, pin AAA. Vài cụm quen dùng cũng vậy: pro max, xe bus, sale off, check var, quán bar. Tên hay gặp viết hoa giữa câu cũng vậy: cô Mary, Los Gatos, thẻ Visa. Chữ W viết tắt tên đệm cũng còn nguyên: George W. Bush. Bộ gõ nhìn từ đứng cạnh để phân biệt, nên "nhờ vả", "cho con bú", "bánh tét" vẫn là chữ Việt.
- **Câu tiếng Anh**: quên đổi sang E mà gõ cả câu tiếng Anh thì is, of, this, now, list… vẫn đúng chữ, nhờ bộ gõ để ý các từ nối như the, with, for đứng trước. Câu tiếng Việt chen từ Anh ("team bên em", "cái app í") không bị đụng tới. Lỡ có từ bị giữ nguyên phím oan thì xoá đi gõ lại đúng từ đó, chữ Việt sẽ ra. Từ đầu tiên của câu thì chưa có gì để đoán, nên có thể ra dấu, nhưng gõ xong từ sau là bộ gõ quay lại sửa: "Thí option" thành "This option", giữa câu cũng vậy, "music ò the" thành "music of the", kể cả khi hai từ liền nhau cùng chưa chắc (phần mềm không cho đọc lại chữ đã gõ, như Excel, Telegram, Notepad++, LibreOffice, ứng dụng Java, cửa sổ dòng lệnh, thì không sửa được). Chỉ dùng cho kiểu Telex, khi đang bật kiểm tra chính tả.
- **Mã và ký hiệu khi gõ VNI**: A4, B5, CO2, H2O, U23, lớp A2 giữ nguyên chữ số. Kể tên chữ cái ("chữ a4", "a1, a2, a3") thì vẫn ra chữ có dấu.
- **Phím Esc bỏ dấu** (mặc định tắt): từ đang gõ lỡ bị bỏ dấu thì bấm Esc để lấy lại các phím đã gõ, `tét` → test, rồi gõ tiếp bình thường. Từ không có dấu thì Esc vẫn là của ứng dụng. Đừng bật nếu bạn dùng Vim.
- **V/E của từng ứng dụng**: bảng bên phải cửa sổ cài đặt cho xem và đổi chế độ của mỗi ứng dụng, hoặc đặt sẵn E cho ứng dụng chưa dùng (chọn trong danh sách đang mở hoặc nhập tên, ví dụ `code.exe`). *Quên* thì lần mở sau ứng dụng bắt đầu bằng V.
- **Ô gõ nhanh**: cho game và phần mềm không nhận bộ gõ. Bấm **Ctrl+Alt+G** (hoặc mở trong menu Start), gõ tiếng Việt, Enter thì chữ được gửi sang cửa sổ vừa dùng, Esc để đóng. Đổi phím nóng trong *Properties* của lối tắt. Không dùng được khi game chạy toàn màn hình độc quyền; game chạy bằng quyền quản trị thì ô báo cho biết và giữ nguyên chữ. Chữ được gửi bằng phím giả lập, nên với game có chống gian lận thì bạn tự cân nhắc.
- **Chuyển mã văn bản cũ**: chép đoạn chữ lỗi font (`ViÖt`, `Vieät`), chuột phải vào nút V/E, chọn *Chuyển mã văn bản cũ…*. Cửa sổ tự nhận ra TCVN3 (.VnTime, ABC), VNI (VNI-Times) hoặc Unicode tổ hợp, cho ra Unicode, và chuyển ngược lại được. Hộp *Kiểu chữ* đổi luôn cả đoạn sang CHỮ HOA, chữ thường, Hoa Đầu Mỗi Từ, hoặc bỏ dấu tiếng Việt (tiện đặt tên file). Chỉ chuyển chữ, không giữ định dạng. TCVN3 không phân biệt chữ hoa có dấu nên từ chỉ có một chữ hoa ("Hµ") được hiểu là Hà, trừ khi cả dòng viết hoa.
- Đổi cài đặt xong, ứng dụng đang mở dùng theo khi bạn quay lại nó.
- Cài đặt nằm ở `HKCU\Software\PhimMoc`: khoá con `Config` là lựa chọn chung, `Macros` là bảng gõ tắt. Khoá con `Modes` chỉ có tên file chạy của ứng dụng mà bạn từng đổi V/E, kèm số 0 (V) hoặc 1 (E).

## Quyền riêng tư

Phím Mộc không gửi bất kỳ thông tin nào tới hệ thống nối mạng khác. Trong mã nguồn không có phần nào kết nối mạng. Chữ bạn gõ không được lưu lại. Để nhận ra câu tiếng Anh, bộ gõ xem vài từ ngay trước con trỏ trong ô bạn đang gõ; chúng chỉ nằm trong bộ nhớ của ứng dụng đó, không đi đâu khác. Khi bạn bấm phím đổi V/E hai lần để chữa câu, bộ gõ đọc tối đa 1000 ký tự trước con trỏ (hoặc đoạn đang bôi đen), cũng theo cách đó. Từ tiếng Anh bạn từng phải sửa chỉ được nhớ trong bộ nhớ của ứng dụng đó, đóng ứng dụng là mất. Nếu bộ gõ gặp lỗi bên trong, nó ghi vào registry trên máy bạn ngày giờ, phiên bản, tên ứng dụng và vị trí lỗi trong mã nguồn (tối đa 5 lỗi gần nhất); phần này chỉ rời máy khi chính bạn chép thông tin trong cửa sổ *Giới thiệu* rồi gửi đi. Nút *Xem bản mới…* chỉ mở trang tải bằng trình duyệt của bạn. ([English](#privacy))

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
.\scripts\nho-ban-phim.ps1    # thử nhớ VIE/ENG qua khoá màn hình, bằng Win+Space thật (hơn một phút; chạy cargo build -p phimmoc-settings trước)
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

Bộ cài phát hành được build tự động trên GitHub Actions (`.github/workflows/build.yml`). Ở đó bộ cài còn được cài, gõ thử bằng phím thật, nâng cấp từ bản đang phát hành, gỡ và cài lại trên hai máy Windows sạch: Windows Server 2022 (cùng đời với Windows 10) và Windows Server 2025 (cùng đời với Windows 11). Các bài gõ trong ứng dụng thật (`real-apps`, `o-nhap`, `noi-khac`…) chạy trên máy của người phát triển.

## Giấy phép

Cấp phép kép, tuỳ bạn chọn một trong hai:

- Apache License 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT License ([LICENSE-MIT](LICENSE-MIT))

Trừ khi bạn nói rõ khác đi, mọi đóng góp gửi vào dự án đều được cấp phép kép như trên, không kèm điều khoản bổ sung.

Khi tham khảo các bộ gõ khác (nhiều bộ dùng GPL), chỉ đọc để hiểu hành vi, không chép mã hay bảng dữ liệu của họ.
