# Changes

Newest first. Each release gets a short note for coworkers (Mongolian) and one for the repo (English).

## 0.5.2 (2026-12-28)

**Хамт олонд:**
- Аюулгүй байдлын жижиг засвар. Виджетийн ажиллагаа өөрчлөгдөөгүй.

**Repo:**
- The `key=` test action (`CRMW_TEST_ACTIONS`, new in 0.5.1) wrote the token to error.log. The log now hides it, and the action only works in debug builds. It never ran unless someone set that variable by hand.

## 0.5.1 (2026-12-28)

**Хамт олонд:**
- CRM-д холбогдохгүй үед виджет хоосон болохгүй: сүүлд уншсан мэдээллээ цагтай нь харуулна.
- Холболт сэргэмэгц хурдан шинэчлэгдэнэ.
- Зорилтын төлөв CRM-д хадгалагдаагүй бол виджет дээр буцаад хуучнаараа болно.
- Виджет асаах, унтраахад толгой дээр нь гардаг байсан зураас арилсан.
- Өөр токен оруулахад өмнөх хүний мэдээлэл үлдэхгүй.

**Repo:**
- Last data: what was read from the CRM is kept in `last-data.dat` (DPAPI, tied to the token) and shown until the CRM answers. Parts that are no longer true are dropped: today's log on a new day, this week's numbers in a new week, anything after 7 days.
- Retry: after a refresh that could not reach the CRM (HTTP 502 to 504 count too) it tries again in 30 s, then 1, 2 and 4 minutes, never less often than the chosen interval.
- Goal status: a change the CRM did not take is undone in the widget. It used to stay until the next good refresh.
- Fade: the card's background starts below the header, not behind it, so no line shows across the header while a widget fades in or out.
- Another token clears the last one's data and employee id. A dev log count the CRM did not give is unknown, not 0.
- First tests: `cargo test`. Debug builds can be pointed at a stand-in server with `CRMW_TEST_URL=http://127.0.0.1:port`.

## 0.5.0 (2026-12-28)

**Хамт олонд:**
- Шинэ логотой болсон.
- Виджет хураагдах, дэлгэгдэх хөдөлгөөн зөөлөн болсон: дүрс, гарчиг үсрэхгүй.
- Windows харанхуй горимтой үед Тохиргооны сонголт, товчнууд харагдахгүй байсныг зассан.

**Repo:**
- Settings, token and welcome windows: standard controls use the `fluent-light` style. They followed Windows' dark mode and drew white on the windows' fixed white background.
- Shrink and expand: one header for both states, driven by a `fold` value (0 open, 1 bar) that moves with the window's height. The two header layouts swapped at the end of the animation, so the icon and title jumped. A click midway turns around from where it is; the easing is gentler (0.28 s).
- New logo, drawn for the app: `assets/logo.svg`, app.ico (now up to 256 px) and icon-64.png. Inside the windows it is drawn as shapes (`Logo`), sharp at any size. The Fluent "Clipboard Task" icon is gone; the menu icons are still Fluent (MIT).

## 0.4.2 (2026-12-27)

**Хамт олонд:**
- Виджетийн булан гөлгөр болсон, шаталсан ирмэггүй.

**Repo:**
- Corners: the card draws its own rounded shape on a transparent window. The window region is gone (it can't blend edges), and Windows' own rounding is off for the widgets.
- The app's own alert popup, used when Windows notifications fail, gets the same corners.

## 0.4.1 (2026-12-20)

**Хамт олонд:**
- Шинэ хувилбарыг програм ажиллаж байхад суулгаж болно: хуучин нь өөрөө хаагдаж шинэ нь асна. (0.4.0 болон түүнээс өмнөхөөс шилжихдээ нэг удаа «Гарах» дарна.)
- Хуучин exe шинэ суусан хувилбарыг дарж бичихгүй.
- Давхарга солиход тунгалаг байдал алдагдахгүй болсон.
- Explorer дахин асахад виджетүүд ширээн дээрээ хэвээр үлдэнэ.
- Шинэчлэх давтамжийг солиход шууд хэрэгжинэ.
- Тохиргооны файлд алдаа гарвал бүх тохиргоо арилахгүй.
- Бусад жижиг алдаа засагдсан.

**Repo:**
- Install: version.txt next to the installed exe; a newer (or same-version, different) exe asks the running copy to quit via a named event, waits for the mutex, copies, restarts; an older exe only starts the installed one.
- Opacity re-applied when Slint rewrites window styles (layer change); widgets re-owned by the new Progman after Explorer restarts; restart if widget windows are gone.
- Refresh wakes on an interval change and on a new day; count alerts skip unknown counts; per-window DPI scale; monitor-aware off-screen check and snapping; drag uses MK_LBUTTON.
- Prefs: per-field fallback instead of a full reset, values snapped to the offered choices, atomic save.
- Views/meetings: English "X of Y done", status names in English, Up next cleared after the last meeting, 15-minute default meeting length, reminder-aware colour, Month message when goals can't be read, no fallback to another employee, opened rows remembered.
- Smaller: ShellExecuteW for links, notepad by full path, rsplit_once for status ids, region freed on failure, key save errors shown, compact restored when a scale change cancels its animation.

## 0.4.0 (2026-12-20)

**Хамт олонд:**
- Ямар мэдэгдэл авахаа сонгоно: шинэ мэдэгдэл, төлөвлөгөөний төлөв, зорилтын төлөв, хурлын сануулга.
- Хурлаас хэдэн минутын өмнө сануулахаа сонгоно: 5, 10 эсвэл 15.
- Лог бичих сануулгыг унтрааж болно.
- Виджетүүдийг аль буланд эгнүүлэхээ сонгоно.

**Repo:**
- Prefs: alert_messages, alert_plan, alert_goals, alert_meetings, meeting_min, log_reminder, corner (defaults keep today's behaviour).
- Settings: per-kind alert switches (shown when alerts are on), meeting reminder dropdown, dev log reminder switch, arrange-corner dropdown.
- arrange() works from any corner; bottom corners stack upward.

## 0.3.2 (2026-12-20)

**Хамт олонд:**
- Хэмжээ солиход програм унадаг алдааг зассан.
- Тохиргооны «Загвар» хэсэг дугуй өнгөнүүдтэй болсон.

**Repo:**
- Fix: a size change could crash the app (software renderer assert: buffer smaller than the window). The window now gets its new size in the same step as the new scale factor.
- Panics are written to error.log ("CRASH ...") before the app ends.
- Settings theme picker: one row of circles (header / background halves), the selected one ringed in its accent, name at the right; the click area covers the circle.

## 0.3.1 (2026-12-20)

**Хамт олонд:**
- Мэдэгдэл одоо Windows-ийн жинхэнэ мэдэгдлээр ирнэ: мэдэгдлийн төвд үлдэнэ, «Бүү саад бол» горимыг дагана. Хурлын сануулга хаах хүртэл харагдана.
- Зорилт нээх, дууссан зорилтыг харуулахад виджет зөөлөн томорч, жижгэрнэ.
- Виджетийг унтрааж асаахад доод булан нь бөөрөнхий хэвээр үлдэнэ.
- Alt+F4 дарахад виджет хаагдахгүй.
- Тохиргоо: тунгалаг байдлын дүрс нэмэгдсэн, сонголтууд ижил өргөнтэй, токен солих цонх энгийн болсон.

**Repo:**
- Alerts are Windows toasts (notify.rs): AUMID CrmWidgets.App registered under HKCU with name and icon; buttons and the toast body open the CRM page by protocol activation; meeting alerts use the reminder scenario. The app's own toast window stays as a fallback.
- Content height changes animate (changed pref-h -> resize_one); re-shown widgets are set up and re-shaped.
- Widgets keep their window on a close request (Alt+F4).
- Settings: opacity icon, 230 px dropdowns; token dialog without the certificate field, worded as a token, centered.

## 0.3.0 (2026-12-20)

**Хамт олонд:**
- Виджетүүдийн харагдах байдал цэвэрхэн болсон: том үсгийн гарчиг, «·»-ээр холбосон мөр, товруу тэмдэг арилсан.
- «Сарын зорилт»: зорилтын биелэлт ба сарын явцыг нэг зурваст харуулна. Зорилт дээр дарахад бүтэн нэр, хугацаа нь нээгдэнэ.
- «Мэдэгдэл ба лог»: юу ч хүлээгдээгүй бол нэг мөр, ирсэн зүйлсийг тоотой нь жагсаана.
- Жижигрүүлсэн виджет нэг мөрөнд гарчиг ба гол тоогоо харуулна.
- Холболт тасарвал гарчиг саарал болж, хэдэн цагийн мэдээлэл болохыг хэлнэ. Мэдээлэл огт байхгүй бол «Дахин оролдох» товч гарна.
- Мэдэгдэл Windows-ийн мэдэгдэл шиг болсон, товч нь зөв хуудсыг нээнэ.

**Repo:**
- Widget restyle: header with two quiet buttons (shrink, menu; refresh moved to the menu), no status dot; sentence-case sections with grey counts; plain status text instead of chips.
- Month: one goal bar with a month-gone mark; rows open in place (full name, system, due, status, Open in CRM via /items?item=).
- Inbox & log: all-clear line or rows for non-zero counts; Today and log rows use hollow dots for not started.
- Shrunk bar: title plus key value (highlighted when something waits).
- Offline: grey header and offline text, faded body; no data: reason plus Try again. Thin loading line under the header.
- Alerts: Windows-style toast (app line with time, dot, title, body, one action) with a page per kind; goal alerts name the goal; rounded corners.

## 0.2.0 (2026-12-19)

**Хамт олонд:**
- Шинэ «Тохиргоо» цонх: харагдах байдал, виджетүүд, мэдэгдэл, систем, тухай гэсэн хэсэгтэй.
- Баруун товчны цэс богино болсон: Шинэчлэх, CRM нээх, Цэгцлэх, Тохиргоо, Гарах.
- Хэмжээ солиход програм дахин ачаалахгүй, шууд өөрчлөгдөнө.
- Програмын хувилбар болон шинэчлэлтийн жагсаалт «Тухай» хэсэгт харагдана.

**Repo:**
- Windows-style Settings window (Look, Widgets, Alerts & refresh, System, About) with dropdowns and switches in the theme's color; replaces the long tray menu.
- Short native right-click / tray menu with Fluent menu icons (resources 2-6).
- Size changes live: each widget window gets its own scale (ScaleFactorChanged) instead of SLINT_SCALE_FACTOR plus a restart; widget width is set by the app.
- Version in the menu, the tooltip, the exe's file info and About.

## 0.1.0 (2026-12-19)

**Хамт олонд:**
- 5 виджет: Сарын зорилт, Өнөөдөр, Энэ долоо хоног, Удахгүй, Мэдэгдэл ба лог.
- «Өнөөдөр» виджет дээрх зорилт дээр дарж Дууссан, Хагас гэх мэт төлөвийг шууд солино.
- Анх асаахад токеноо оруулахад л болно. Програм өөрөө суугдаж, Windows асахад автоматаар эхэлнэ.
- Win+D дарахад виджетүүд ширээн дээр үлдэнэ.
- Дээд цэнхэр хэсгээс нь чирж зөөнө, ойртуулахад бусадтайгаа эгнээд наалдана. Байрлал хадгалагдана.
- 2 дарж жижигрүүлнэ, дахин 2 дарж томруулна.
- Загвар, хэл (Монгол / English), хэмжээ, тунгалаг байдлыг цэснээс сольно.
- Шинэ мэдэгдэл, удахгүй болох хурлын сануулга гаргана.

**Repo:**
- First release of the Rust + Slint rewrite of the PowerShell widgets (~9 MB RAM instead of ~130 MB).
- Five widgets, tray menu, themes, Mongolian/English, size, opacity, desktop / normal / always-on-top layer.
- Daily goal status from the Today widget (`record_daily_progress`, one existing line only).
- First start: welcome window with a live token check; built-in CRM root certificate; installs itself to `%LOCALAPPDATA%\Programs\CrmWidgets` and starts with Windows.
- Stays on the desktop with Win+D; clicks never raise a widget over other windows; snap on drop; saved positions.
- App icon: Fluent "Clipboard Task" (MIT).
