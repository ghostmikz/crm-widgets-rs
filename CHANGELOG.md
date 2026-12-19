# Changes

Newest first. Each release gets a short note for coworkers (Mongolian) and one for the repo (English).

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
