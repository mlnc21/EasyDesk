// Release-Builds ohne Konsolenfenster starten (Windows-Subsystem "windows").
// Im Debug-Build bleibt die Konsole für Diagnoseausgaben erhalten.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod model;

// ---------------------------------------------------------------------------
// System-Tray: kleines Versteckfenster, das die Symbole und das Menü
// verwaltet. Es läuft im selben Thread wie eframe; die Nachrichten werden
// von der normalen Win32-Message-Schleife zugestellt.
// ---------------------------------------------------------------------------
#[cfg(windows)]
mod tray {
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
    use std::sync::OnceLock;

    type Hwnd = isize;

    const WM_APP_TRAY: u32 = 0x8001;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_CONTEXTMENU: u32 = 0x007B;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_HOTKEY: u32 = 0x0312;
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    const MOD_NOREPEAT: u32 = 0x4000;
    const HOTKEY_SHOW: i32 = 1;
    const HOTKEY_TOGGLE: i32 = 2;
    const HOTKEY_SEARCH: i32 = 3;
    const NIM_ADD: u32 = 0;
    const NIM_DELETE: u32 = 2;
    const NIF_MESSAGE: u32 = 1;
    const NIF_ICON: u32 = 2;
    const NIF_TIP: u32 = 4;
    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    const TPM_RETURNCMD: u32 = 0x0100;
    const TPM_RIGHTBUTTON: u32 = 0x0002;

    static READY: AtomicBool = AtomicBool::new(false);
    static BOXES_HIDDEN: AtomicBool = AtomicBool::new(false);
    static QUIT: AtomicBool = AtomicBool::new(false);
    static FOCUS_SEARCH: AtomicBool = AtomicBool::new(false);
    static HWND: AtomicIsize = AtomicIsize::new(0);
    static MAIN: AtomicIsize = AtomicIsize::new(0);
    static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
    static REGISTERED: AtomicBool = AtomicBool::new(false);
    static CLASS: OnceLock<Vec<u16>> = OnceLock::new();

    #[repr(C)]
    struct WndClass {
        style: u32,
        wndproc: usize,
        cls_extra: i32,
        wnd_extra: i32,
        instance: isize,
        icon: isize,
        cursor: isize,
        background: isize,
        menu: *const u16,
        name: *const u16,
    }

    #[repr(C)]
    struct NotifyIconData {
        cb_size: u32,
        hwnd: isize,
        uid: u32,
        flags: u32,
        callback_message: u32,
        icon: isize,
        tip: [u16; 128],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(cls: *const WndClass) -> u16;
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: Hwnd,
            menu: isize,
            inst: isize,
            param: *mut std::ffi::c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
        fn LoadIconW(inst: isize, name: *const u16) -> isize;
        fn RegisterWindowMessageW(name: *const u16) -> u32;
        fn EnumWindows(cb: extern "system" fn(Hwnd, isize) -> i32, lp: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
        fn GetClassNameW(hwnd: Hwnd, buf: *mut u16, len: i32) -> i32;
        fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, len: i32) -> i32;
        fn IsWindow(hwnd: Hwnd) -> i32;
        fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
        fn IsIconic(hwnd: Hwnd) -> i32;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn GetCursorPos(p: *mut Point) -> i32;
        fn CreatePopupMenu() -> isize;
        fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(
            menu: isize,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            hwnd: Hwnd,
            rc: *const std::ffi::c_void,
        ) -> i32;
        fn DestroyMenu(menu: isize) -> i32;
        fn PostMessageW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> i32;
        fn RegisterHotKey(hwnd: Hwnd, id: i32, modifiers: u32, key: u32) -> i32;
        fn UnregisterHotKey(hwnd: Hwnd, id: i32) -> i32;
        fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn GetWindowLongW(hwnd: Hwnd, index: i32) -> i32;
        fn SetWindowLongW(hwnd: Hwnd, index: i32, value: i32) -> i32;
        fn SetLayeredWindowAttributes(hwnd: Hwnd, key: u32, alpha: u8, flags: u32) -> i32;
        fn CreateIconFromResourceEx(
            bits: *const u8,
            size: u32,
            icon: i32,
            version: u32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> isize;
        fn SendMessageW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(message: u32, data: *const NotifyIconData) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
        fn GetCurrentProcessId() -> u32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn class_of(hwnd: Hwnd) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn title_of(hwnd: Hwnd) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    extern "system" fn find_main_cb(hwnd: Hwnd, _lp: isize) -> i32 {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid != unsafe { GetCurrentProcessId() } {
            return 1;
        }
        let class = class_of(hwnd);
        if class == "ZonenKind" {
            return 1;
        }
        if title_of(hwnd) == "EasyDesk" {
            MAIN.store(hwnd, Ordering::Relaxed);
            return 0;
        }
        1
    }

    fn find_main() -> Hwnd {
        let cached = MAIN.load(Ordering::Relaxed);
        if cached != 0 && unsafe { IsWindow(cached) } != 0 {
            return cached;
        }
        MAIN.store(0, Ordering::Relaxed);
        unsafe { EnumWindows(find_main_cb, 0) };
        MAIN.load(Ordering::Relaxed)
    }

    fn show_main() {
        let h = find_main();
        if h != 0 {
            let sw = unsafe { GetSystemMetrics(0) };
            let sh = unsafe { GetSystemMetrics(1) };
            let w = (sw as f32 * 0.62) as i32;
            let ht = (sh as f32 * 0.68) as i32;
            unsafe {
                // Transparenz aufheben und LAYERED entfernen.
                SetLayeredWindowAttributes(h, 0, 255, 2);
                let ex = GetWindowLongW(h, -20);
                SetWindowLongW(
                    h,
                    -20,
                    ((ex & !0x0000_0080) & !0x0008_0000 & !0x0000_0020) | 0x0004_0000,
                ); // APPWINDOW an, LAYERED/TRANSPARENT aus
                ShowWindow(h, SW_RESTORE);
                SetWindowPos(
                    h,
                    0,
                    (sw - w) / 2,
                    (sh - ht) / 2,
                    w,
                    ht,
                    0x0040 | 0x0020, // SHOWWINDOW | FRAMECHANGED
                );
                ShowWindow(h, SW_SHOW);
                SetForegroundWindow(h);
            }
        }
    }

    /// Parkt das Einstellungsfenster als 1x1-Fenster in der unteren rechten
    /// Ecke. Es bleibt sichtbar (winit/DWM liefern weiter Zeichenanforderungen),
    /// ist aber praktisch unsichtbar und liegt hinter der Taskleiste. Ein
    /// minimiertes oder unsichtbares Fenster würde den eframe-Update-Loop
    /// anhalten; dann würden Drag-Drops, Sortieren und Speichern nicht mehr
    /// verarbeitet.
    pub fn park_main() {
        let h = find_main();
        if h != 0 {
            unsafe {
                let sw = GetSystemMetrics(0);
                let sh = GetSystemMetrics(1);
                let ex = GetWindowLongW(h, -20);
                // TOOLWINDOW (kein Taskbar-Eintrag), kein APPWINDOW.
                SetWindowLongW(
                    h,
                    -20,
                    (ex | 0x0000_0080)
                        & !0x0004_0000
                        & !0x0008_0000
                        & !0x0000_0020,
                );
                SetWindowPos(
                    h,
                    0,
                    (sw - 2).max(0),
                    (sh - 2).max(0),
                    1,
                    1,
                    0x0004 | 0x0010 | 0x0040, // NOZORDER|NOACTIVATE|SHOWWINDOW
                );
            }
        }
    }

    /// Entfernt den Minimieren-Knopf aus dem nativen Rahmen. Minimieren würde
    /// den Update-Loop anhalten; zum Ausblenden dient das Schließen (X), das
    /// die App parkt.
    pub fn disable_minimize() {
        let h = find_main();
        if h != 0 {
            unsafe {
                let style = GetWindowLongW(h, -16);
                if style & 0x0002_0000 != 0 {
                    SetWindowLongW(h, -16, style & !0x0002_0000);
                    SetWindowPos(
                        h,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0x0001 | 0x0002 | 0x0004 | 0x0020, // NOSIZE|NOMOVE|NOZORDER|FRAMECHANGED
                    );
                }
            }
        }
    }

    /// Wird vom Layer-Timer aufgerufen: Falls das Einstellungsfenster
    /// (z. B. über die Taskleiste) minimiert wurde, sofort wiederherstellen
    /// und als 1x1-Parkfenster ablegen. Ein minimiertes Fenster hält den
    /// eframe-Update-Loop an; dann würden Drops und Sortieren nicht
    /// verarbeitet.
    pub fn keep_awake() {
        let h = find_main();
        if h != 0 && unsafe { IsIconic(h) } != 0 {
            unsafe { ShowWindow(h, 9) }; // SW_RESTORE
            park_main();
        }
    }

    pub fn show_settings() {
        show_main();
    }

    extern "system" fn boxes_cb(hwnd: Hwnd, lp: isize) -> i32 {
        if class_of(hwnd) == "ZonenKind" {
            unsafe { ShowWindow(hwnd, lp as i32) };
        }
        1
    }

    fn apply_boxes_visibility(hidden: bool) {
        BOXES_HIDDEN.store(hidden, Ordering::Relaxed);
        let cmd = if hidden { SW_HIDE } else { SW_SHOW };
        unsafe { EnumWindows(boxes_cb, cmd as isize) };
        if hidden {
            crate::desk::show_icons();
        } else {
            crate::desk::hide_icons_if_managed();
        }
    }

    pub fn set_boxes_hidden(hidden: bool) {
        apply_boxes_visibility(hidden);
    }

    // Eigenes EasyDesk-Logo (violettes Quadrat mit weißem Diamanten).
    const APP_ICON_ICO: &[u8] = include_bytes!("../assets/easydesk.ico");

    fn app_icon_handle() -> isize {
        unsafe {
            let fallback = LoadIconW(0, 32512usize as *const u16);
            if APP_ICON_ICO.len() < 6 {
                return fallback;
            }
            let count =
                u16::from_le_bytes([APP_ICON_ICO[4], APP_ICON_ICO[5]]) as usize;
            let mut best_off = 0usize;
            let mut best_size = 0usize;
            let mut best_area = 0u32;
            for i in 0..count {
                let e = 6 + i * 16;
                if e + 16 > APP_ICON_ICO.len() {
                    break;
                }
                let w = if APP_ICON_ICO[e] == 0 {
                    256u32
                } else {
                    APP_ICON_ICO[e] as u32
                };
                let h = if APP_ICON_ICO[e + 1] == 0 {
                    256u32
                } else {
                    APP_ICON_ICO[e + 1] as u32
                };
                let size = u32::from_le_bytes([
                    APP_ICON_ICO[e + 8],
                    APP_ICON_ICO[e + 9],
                    APP_ICON_ICO[e + 10],
                    APP_ICON_ICO[e + 11],
                ]) as usize;
                let off = u32::from_le_bytes([
                    APP_ICON_ICO[e + 12],
                    APP_ICON_ICO[e + 13],
                    APP_ICON_ICO[e + 14],
                    APP_ICON_ICO[e + 15],
                ]) as usize;
                if off + size <= APP_ICON_ICO.len() && w * h > best_area {
                    best_area = w * h;
                    best_off = off;
                    best_size = size;
                }
            }
            if best_size == 0 {
                return fallback;
            }
            let icon = CreateIconFromResourceEx(
                APP_ICON_ICO.as_ptr().add(best_off),
                best_size as u32,
                1,
                0x0003_0000,
                0,
                0,
                0,
            );
            if icon != 0 {
                icon
            } else {
                fallback
            }
        }
    }

    /// Setzt das Logo als Fenster-/Taskleisten-Icon des Einstellungsfensters.
    pub fn set_main_icon() {
        let h = find_main();
        if h != 0 {
            let icon = app_icon_handle();
            if icon != 0 {
                unsafe {
                    SendMessageW(h, 0x0080, 0, icon); // WM_SETICON, ICON_SMALL
                    SendMessageW(h, 0x0080, 1, icon); // WM_SETICON, ICON_BIG
                }
            }
        }
    }

    fn add_icon() {
        let hwnd = HWND.load(Ordering::Relaxed);
        if hwnd == 0 {
            return;
        }
        let mut data = NotifyIconData {
            cb_size: std::mem::size_of::<NotifyIconData>() as u32,
            hwnd,
            uid: 1,
            flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            callback_message: WM_APP_TRAY,
            icon: app_icon_handle(),
            tip: [0; 128],
        };
        let tip: Vec<u16> = "EasyDesk - Desktop-Boxen".encode_utf16().collect();
        for (i, c) in tip.iter().take(127).enumerate() {
            data.tip[i] = *c;
        }
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
        READY.store(ok != 0, Ordering::Relaxed);
    }

    fn show_menu() {
        let hwnd = HWND.load(Ordering::Relaxed);
        if hwnd == 0 {
            return;
        }
        unsafe { SetForegroundWindow(hwnd) };
        let menu = unsafe { CreatePopupMenu() };
        if menu == 0 {
            return;
        }
        let open = wide("Öffnen");
        let toggle = if BOXES_HIDDEN.load(Ordering::Relaxed) {
            wide("Boxen einblenden")
        } else {
            wide("Boxen ausblenden")
        };
        let quit = wide("Beenden");
        unsafe {
            AppendMenuW(menu, 0, 1, open.as_ptr());
            AppendMenuW(menu, 0, 2, toggle.as_ptr());
            AppendMenuW(menu, 0x0000_0800, 0, std::ptr::null());
            AppendMenuW(menu, 0, 3, quit.as_ptr());
            let mut p = Point { x: 0, y: 0 };
            GetCursorPos(&mut p);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            PostMessageW(hwnd, 0x0000, 0, 0);
            DestroyMenu(menu);
            match cmd {
                1 => show_main(),
                2 => apply_boxes_visibility(!BOXES_HIDDEN.load(Ordering::Relaxed)),
                3 => {
                    QUIT.store(true, Ordering::Relaxed);
                    show_main();
                }
                _ => {}
            }
        }
    }

    extern "system" fn wndproc(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
        let taskbar = TASKBAR_CREATED.load(Ordering::Relaxed);
        if taskbar != 0 && msg == taskbar {
            add_icon();
            return 0;
        }
        match msg {
            WM_HOTKEY => {
                if wp as i32 == HOTKEY_SHOW {
                    show_main();
                } else if wp as i32 == HOTKEY_TOGGLE {
                    apply_boxes_visibility(!BOXES_HIDDEN.load(Ordering::Relaxed));
                } else if wp as i32 == HOTKEY_SEARCH {
                    FOCUS_SEARCH.store(true, Ordering::Relaxed);
                    show_main();
                }
                0
            }
            WM_APP_TRAY => {
                let event = (lp & 0xFFFF) as u32;
                match event {
                    WM_CONTEXTMENU | WM_RBUTTONUP => show_menu(),
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => show_main(),
                    _ => {}
                }
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        }
    }

    fn ensure_class() {
        if REGISTERED.load(Ordering::Relaxed) {
            return;
        }
        let name = CLASS.get_or_init(|| wide("EasyDeskTray"));
        let wc = WndClass {
            style: 0,
            wndproc: wndproc as *const () as usize,
            cls_extra: 0,
            wnd_extra: 0,
            instance: unsafe { GetModuleHandleW(std::ptr::null()) },
            icon: 0,
            cursor: 0,
            background: 0,
            menu: std::ptr::null(),
            name: name.as_ptr(),
        };
        unsafe { RegisterClassW(&wc) };
        REGISTERED.store(true, Ordering::Relaxed);
    }

    fn parse_key(text: &str) -> Option<u32> {
        let up = text.trim().to_ascii_uppercase();
        if up.len() == 1 {
            let c = up.chars().next()?;
            if c.is_ascii_alphanumeric() {
                return Some(c as u32);
            }
        }
        if let Some(num) = up.strip_prefix('F') {
            if let Ok(n) = num.parse::<u32>() {
                if (1..=24).contains(&n) {
                    return Some(0x70 + n - 1);
                }
            }
        }
        match up.as_str() {
            "SPACE" => Some(0x20),
            "TAB" => Some(0x09),
            "ESC" | "ESCAPE" => Some(0x1B),
            "ENTER" | "RETURN" => Some(0x0D),
            "HOME" => Some(0x24),
            "END" => Some(0x23),
            "LEFT" => Some(0x25),
            "RIGHT" => Some(0x27),
            "UP" => Some(0x26),
            "DOWN" => Some(0x28),
            _ => None,
        }
    }

    fn parse_hotkey(text: &str) -> Option<(u32, u32)> {
        if text.trim().is_empty() {
            return None;
        }
        let mut mods = 0u32;
        let mut key = None;
        for part in text.split('+') {
            let p = part.trim().to_ascii_uppercase();
            match p.as_str() {
                "" => {}
                "ALT" => mods |= MOD_ALT,
                "CTRL" | "CONTROL" | "STRG" => mods |= MOD_CONTROL,
                "SHIFT" | "UMSCHALT" => mods |= MOD_SHIFT,
                "WIN" | "WINDOWS" => mods |= MOD_WIN,
                _ => {
                    if key.is_some() {
                        return None;
                    }
                    key = Some(parse_key(&p)?);
                }
            }
        }
        key.map(|k| (mods, k))
    }

    /// Registriert die drei Hotkeys neu. Rückgabe: Anzahl erfolgreicher.
    pub fn set_hotkeys(show: &str, toggle: &str) -> usize {
        let hwnd = HWND.load(Ordering::Relaxed);
        if hwnd == 0 {
            return 0;
        }
        unsafe {
            UnregisterHotKey(hwnd, HOTKEY_SHOW);
            UnregisterHotKey(hwnd, HOTKEY_TOGGLE);
            UnregisterHotKey(hwnd, HOTKEY_SEARCH);
        }
        let mut count = 0;
        for (id, text) in [
            (HOTKEY_SHOW, show),
            (HOTKEY_TOGGLE, toggle),
            (HOTKEY_SEARCH, "ALT + F"),
        ] {
            if let Some((mods, key)) = parse_hotkey(text) {
                if unsafe { RegisterHotKey(hwnd, id, mods | MOD_NOREPEAT, key) } != 0 {
                    count += 1;
                }
            }
        }
        count
    }

    pub fn init() -> bool {
        ensure_class();
        let name = CLASS.get_or_init(|| wide("EasyDeskTray"));
        let win_name = wide("EasyDeskTray");
        // Sichtbar, aber weit außerhalb des Bildschirms: nur so kann das
        // Fenster Vordergrund für TrackPopupMenu werden, ohne aufzufallen.
        let hwnd = unsafe {
            CreateWindowExW(
                0x0000_0080, // WS_EX_TOOLWINDOW
                name.as_ptr(),
                win_name.as_ptr(),
                0x1000_0000, // WS_VISIBLE
                -32000,
                -32000,
                0,
                0,
                0,
                0,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null_mut(),
            )
        };
        if hwnd != 0 {
            HWND.store(hwnd, Ordering::Relaxed);
            let taskbar = wide("TaskbarCreated");
            TASKBAR_CREATED.store(unsafe { RegisterWindowMessageW(taskbar.as_ptr()) }, Ordering::Relaxed);
            add_icon();
            // Standard-Hotkeys: ALT+6 zeigt das Fenster, ALT+T blendet die
            // Boxen ein/aus. Schlägt die Registrierung fehl (anderes
            // Programm belegt die Kombination), bleibt der Rest nutzbar.
            unsafe {
                RegisterHotKey(hwnd, HOTKEY_SHOW, MOD_ALT | MOD_NOREPEAT, 0x36);
                RegisterHotKey(hwnd, HOTKEY_TOGGLE, MOD_ALT | MOD_NOREPEAT, 0x54);
                RegisterHotKey(hwnd, HOTKEY_SEARCH, MOD_ALT | MOD_NOREPEAT, 0x46);
            }
        }
        READY.load(Ordering::Relaxed)
    }

    pub fn remove() {
        let hwnd = HWND.load(Ordering::Relaxed);
        if hwnd != 0 {
            let data = NotifyIconData {
                cb_size: std::mem::size_of::<NotifyIconData>() as u32,
                hwnd,
                uid: 1,
                flags: 0,
                callback_message: 0,
                icon: 0,
                tip: [0; 128],
            };
            unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
        }
        let hwnd = HWND.load(Ordering::Relaxed);
        if hwnd != 0 {
            unsafe {
                UnregisterHotKey(hwnd, HOTKEY_SHOW);
                UnregisterHotKey(hwnd, HOTKEY_TOGGLE);
                UnregisterHotKey(hwnd, HOTKEY_SEARCH);
            }
        }
        READY.store(false, Ordering::Relaxed);
    }

    #[allow(dead_code)]
    pub fn ready() -> bool {
        READY.load(Ordering::Relaxed)
    }

    pub fn boxes_hidden() -> bool {
        BOXES_HIDDEN.load(Ordering::Relaxed)
    }

    pub fn take_quit() -> bool {
        QUIT.swap(false, Ordering::Relaxed)
    }

    pub fn take_focus_search() -> bool {
        FOCUS_SEARCH.swap(false, Ordering::Relaxed)
    }
}

#[cfg(not(target_os = "windows"))]
mod tray {
    pub fn init() -> bool {
        false
    }
    pub fn remove() {}
    pub fn ready() -> bool {
        false
    }
    pub fn boxes_hidden() -> bool {
        false
    }
    pub fn set_boxes_hidden(_hidden: bool) {}
    pub fn take_quit() -> bool {
        false
    }

    pub fn take_focus_search() -> bool {
        false
    }

    pub fn park_main() {}
    pub fn show_settings() {}

    pub fn set_hotkeys(_show: &str, _toggle: &str) -> usize {
        0
    }
}

// ---------------------------------------------------------------------------
// Lokale Desktop-Widgets: Uhr, iNotes und Fokus-Timer. Wetter, ChatAI und
// Quick Tools brauchen Cloud/Netz bzw. weitere Systemteile und bleiben offen.
// ---------------------------------------------------------------------------
#[cfg(windows)]
#[allow(dead_code)]
mod widgets {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    type Hwnd = isize;
    type Hdc = isize;

    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const HWND_BOTTOM: isize = 1;
    const WM_TIMER: u32 = 0x0113;

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Kind {
        Clock,
        Notes,
        Pomodoro,
    }

    pub struct Win {
        pub kind: Kind,
        pub hwnd: Hwnd,
        rect: (i32, i32, i32, i32),
        notes: String,
    }

    #[derive(Clone)]
    struct Meta {
        kind: Kind,
        notes: String,
    }

    #[derive(Clone, Copy)]
    struct Pomodoro {
        remaining: i32,
        running: bool,
        focus: bool,
    }

    static META: Mutex<Vec<(Hwnd, Meta)>> = Mutex::new(Vec::new());
    static POMODOROS: Mutex<Vec<(Hwnd, Pomodoro)>> = Mutex::new(Vec::new());
    static REGISTERED: AtomicBool = AtomicBool::new(false);
    static CLASS: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();

    #[repr(C)]
    struct WndClass {
        style: u32,
        wndproc: usize,
        cls_extra: i32,
        wnd_extra: i32,
        instance: isize,
        icon: isize,
        cursor: isize,
        background: isize,
        menu: *const u16,
        name: *const u16,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct WRect {
        l: i32,
        t: i32,
        r: i32,
        b: i32,
    }

    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(cls: *const WndClass) -> u16;
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: Hwnd,
            menu: isize,
            inst: isize,
            param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
        fn DestroyWindow(hwnd: Hwnd) -> i32;
        fn IsWindow(hwnd: Hwnd) -> i32;
        fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn SetLayeredWindowAttributes(hwnd: Hwnd, key: u32, alpha: u8, flags: u32) -> i32;
        fn GetClientRect(hwnd: Hwnd, rc: *mut WRect) -> i32;
        fn GetWindowRect(hwnd: Hwnd, rc: *mut WRect) -> i32;
        fn BeginPaint(hwnd: Hwnd, ps: *mut c_void) -> Hdc;
        fn EndPaint(hwnd: Hwnd, ps: *const c_void) -> i32;
        fn InvalidateRect(hwnd: Hwnd, rc: *const WRect, erase: i32) -> i32;
        fn SetTimer(hwnd: Hwnd, id: usize, ms: u32, cb: *const c_void) -> usize;
        fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
        fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, winini: u32) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateSolidBrush(colour: u32) -> isize;
        fn DeleteObject(obj: isize) -> i32;
        fn SelectObject(hdc: Hdc, obj: isize) -> isize;
        fn GetStockObject(i: i32) -> isize;
        fn SetTextColor(hdc: Hdc, colour: u32) -> u32;
        fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
        fn TextOutW(hdc: Hdc, x: i32, y: i32, text: *const u16, len: i32) -> i32;
        fn DrawTextW(hdc: Hdc, text: *const u16, len: i32, rc: *mut WRect, flags: u32) -> i32;
        fn CreateFontW(
            height: i32,
            width: i32,
            esc: i32,
            orient: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike: u32,
            charset: u32,
            out_precision: u32,
            clip: u32,
            quality: u32,
            pitch: u32,
            face: *const u16,
        ) -> isize;
        fn RoundRect(hdc: Hdc, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> i32;
        fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        fn CreateCompatibleBitmap(hdc: Hdc, w: i32, h: i32) -> isize;
        fn BitBlt(dst: Hdc, x: i32, y: i32, w: i32, h: i32, src: Hdc, sx: i32, sy: i32, rop: u32) -> i32;
        fn DeleteDC(hdc: Hdc) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
        fn GetLocalTime(t: *mut SystemTime);
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn colour_ref(rgb: u32) -> u32 {
        let r = (rgb >> 16) & 0xFF;
        let g = (rgb >> 8) & 0xFF;
        let b = rgb & 0xFF;
        (b << 16) | (g << 8) | r
    }

    fn meta_of(hwnd: Hwnd) -> Option<Meta> {
        META.lock()
            .ok()
            .and_then(|g| g.iter().find(|(h, _)| *h == hwnd).map(|(_, m)| m.clone()))
    }

    fn set_meta(hwnd: Hwnd, meta: Meta) {
        if let Ok(mut g) = META.lock() {
            if let Some(e) = g.iter_mut().find(|(h, _)| *h == hwnd) {
                e.1 = meta;
            } else {
                g.push((hwnd, meta));
            }
        }
    }

    fn forget_meta(hwnd: Hwnd) {
        if let Ok(mut g) = META.lock() {
            g.retain(|(h, _)| *h != hwnd);
        }
    }

    fn pomodoro_of(hwnd: Hwnd) -> Option<Pomodoro> {
        POMODOROS
            .lock()
            .ok()
            .and_then(|g| g.iter().find(|(h, _)| *h == hwnd).map(|(_, p)| *p))
    }

    fn set_pomodoro(hwnd: Hwnd, p: Pomodoro) {
        if let Ok(mut g) = POMODOROS.lock() {
            if let Some(e) = g.iter_mut().find(|(h, _)| *h == hwnd) {
                e.1 = p;
            } else {
                g.push((hwnd, p));
            }
        }
    }

    fn text_out(hdc: Hdc, x: i32, y: i32, text: &str) {
        let t: Vec<u16> = text.encode_utf16().collect();
        unsafe { TextOutW(hdc, x, y, t.as_ptr(), t.len() as i32) };
    }

    unsafe fn paint(hwnd: Hwnd) {
        let mut ps = [0u64; 9];
        let win_dc = BeginPaint(hwnd, ps.as_mut_ptr() as *mut c_void);
        let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
        GetClientRect(hwnd, &mut rc);
        // Doppelpuffer gegen das Flackern der Uhr.
        let mem = CreateCompatibleDC(win_dc);
        let bmp = CreateCompatibleBitmap(win_dc, rc.r.max(1), rc.b.max(1));
        let old_bmp = SelectObject(mem, bmp);
        let hdc = mem;
        let meta = meta_of(hwnd);

        // Gleiche Optik wie die Boxen: Hintergrundbild scheint durch den
        // Kartenkörper, Text bleibt deckend.
        crate::desk::paint_card(hdc, hwnd, rc.r, rc.b, 0x2B2B2B, 30);

        SetBkMode(hdc, 1);
        SetTextColor(hdc, colour_ref(0xFFFFFF));
        let face = wide("Segoe UI");
        let title_font = CreateFontW(
            -15, 0, 0, 0, 600, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr(),
        );
        let old_font = SelectObject(hdc, title_font);

        let kind = meta.as_ref().map(|m| m.kind).unwrap_or(Kind::Clock);
        match kind {
            Kind::Clock => {
                let mut t = SystemTime {
                    year: 0,
                    month: 0,
                    day_of_week: 0,
                    day: 0,
                    hour: 0,
                    minute: 0,
                    second: 0,
                    milliseconds: 0,
                };
                GetLocalTime(&mut t);
                text_out(hdc, 18, 12, "Uhr");
                let big = CreateFontW(
                    -(rc.b as f32 * 0.38) as i32,
                    0,
                    0,
                    0,
                    600,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    face.as_ptr(),
                );
                let old_big = SelectObject(hdc, big);
                let time = format!("{:02}:{:02}", t.hour, t.minute);
                text_out(hdc, 18, (rc.b as f32 * 0.32) as i32, &time);
                SelectObject(hdc, old_big);
                DeleteObject(big);
                SetTextColor(hdc, colour_ref(0xC8C8C8));
                let date = format!("{:02}.{:02}.{}", t.day, t.month, t.year);
                text_out(hdc, 20, rc.b - 28, &date);
            }
            Kind::Notes => {
                text_out(hdc, 18, 12, "iNotes");
                let notes = meta.as_ref().map(|m| m.notes.clone()).unwrap_or_default();
                let text: Vec<u16> = if notes.trim().is_empty() {
                    "Noch keine Notiz. Im Bereich Widgets schreiben.".encode_utf16().collect()
                } else {
                    notes.encode_utf16().collect()
                };
                let mut tr = WRect {
                    l: 18,
                    t: 40,
                    r: rc.r - 18,
                    b: rc.b - 16,
                };
                SetTextColor(hdc, colour_ref(0xE0E0E0));
                DrawTextW(
                    hdc,
                    text.as_ptr(),
                    text.len() as i32,
                    &mut tr,
                    0x0000_0010 | 0x0000_0800, // WORDBREAK|NOPREFIX
                );
            }
            Kind::Pomodoro => {
                text_out(hdc, 18, 12, "iPomodoro");
                let p = pomodoro_of(hwnd).unwrap_or(Pomodoro {
                    remaining: 25 * 60,
                    running: false,
                    focus: true,
                });
                let mins = (p.remaining / 60).max(0);
                let secs = (p.remaining % 60).max(0);
                let big = CreateFontW(
                    -(rc.b as f32 * 0.30) as i32,
                    0,
                    0,
                    0,
                    600,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    face.as_ptr(),
                );
                let old_big = SelectObject(hdc, big);
                let time = format!("{mins:02}:{secs:02}");
                text_out(hdc, 18, (rc.b as f32 * 0.30) as i32, &time);
                SelectObject(hdc, old_big);
                DeleteObject(big);
                SetTextColor(hdc, colour_ref(0xC8C8C8));
                let state = if p.focus { "Fokus" } else { "Pause" };
                text_out(hdc, 20, rc.b - 52, state);
                text_out(hdc, 20, rc.b - 30, "Klick: Start/Pause  ·  Rechtsklick: Reset");
            }
        }

        SelectObject(hdc, old_font);
        DeleteObject(title_font);
        BitBlt(win_dc, 0, 0, rc.r.max(1), rc.b.max(1), mem, 0, 0, 0x00CC_0020);
        SelectObject(mem, old_bmp);
        DeleteObject(bmp);
        DeleteDC(mem);
        EndPaint(hwnd, ps.as_ptr() as *const c_void);
    }

    extern "system" fn wndproc(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
        match msg {
            0x000F => {
                unsafe { paint(hwnd) };
                return 0;
            }
            0x0014 => return 1,
            0x0083 => {
                if wp != 0 {
                    return 0;
                }
            }
            0x0085 => return 0,
            0x0086 => return 1,
            0x0084 => return 1, // HTCLIENT: Klick für Start/Pause annehmen
            WM_TIMER => {
                if let Some(meta) = meta_of(hwnd) {
                    if meta.kind == Kind::Pomodoro {
                        if let Some(mut p) = pomodoro_of(hwnd) {
                            if p.running {
                                p.remaining -= 1;
                                if p.remaining <= 0 {
                                    p.focus = !p.focus;
                                    p.remaining = if p.focus { 25 * 60 } else { 5 * 60 };
                                    p.running = false;
                                }
                                set_pomodoro(hwnd, p);
                            }
                        }
                    }
                }
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 1) };
                return 0;
            }
            0x0201 => {
                if let Some(meta) = meta_of(hwnd) {
                    if meta.kind == Kind::Pomodoro {
                        if let Some(mut p) = pomodoro_of(hwnd) {
                            p.running = !p.running;
                            set_pomodoro(hwnd, p);
                        }
                        unsafe { InvalidateRect(hwnd, std::ptr::null(), 1) };
                    }
                }
                return 0;
            }
            0x0205 => {
                if let Some(meta) = meta_of(hwnd) {
                    if meta.kind == Kind::Pomodoro {
                        set_pomodoro(
                            hwnd,
                            Pomodoro {
                                remaining: 25 * 60,
                                running: false,
                                focus: true,
                            },
                        );
                        unsafe { InvalidateRect(hwnd, std::ptr::null(), 1) };
                    }
                }
                return 0;
            }
            0x0082 => return 3, // WM_MOUSEACTIVATE: MA_NOACTIVATE
            0x0002 => {
                // WM_DESTROY
                unsafe { KillTimer(hwnd, 1) };
                forget_meta(hwnd);
                if let Ok(mut g) = POMODOROS.lock() {
                    g.retain(|(h, _)| *h != hwnd);
                }
                return 0;
            }
            _ => {}
        }
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    fn ensure_class() {
        if REGISTERED.load(Ordering::Relaxed) {
            return;
        }
        let name = CLASS.get_or_init(|| wide("WidgetKind"));
        let wc = WndClass {
            style: 0,
            wndproc: wndproc as *const () as usize,
            cls_extra: 0,
            wnd_extra: 0,
            instance: unsafe { GetModuleHandleW(std::ptr::null()) },
            icon: 0,
            cursor: 0,
            background: 0,
            menu: std::ptr::null(),
            name: name.as_ptr(),
        };
        unsafe { RegisterClassW(&wc) };
        REGISTERED.store(true, Ordering::Relaxed);
    }

    unsafe fn create(kind: Kind, x: i32, y: i32, w: i32, h: i32, notes: &str) -> Hwnd {
        ensure_class();
        let cls = wide("WidgetKind");
        let title = wide(match kind {
            Kind::Clock => "Uhr",
            Kind::Notes => "iNotes",
            Kind::Pomodoro => "iPomodoro",
        });
        let style = 0x00CF_0000 | 0x1000_0000;
        let ex = 0x0000_0080 | 0x0800_0000;
        let hwnd = CreateWindowExW(
            ex,
            cls.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            0,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null_mut(),
        );
        if hwnd != 0 {
            set_meta(
                hwnd,
                Meta {
                    kind,
                    notes: notes.to_string(),
                },
            );
            if kind == Kind::Pomodoro {
                set_pomodoro(
                    hwnd,
                    Pomodoro {
                        remaining: 25 * 60,
                        running: false,
                        focus: true,
                    },
                );
            }
            SetWindowPos(
                hwnd,
                crate::desk::above_layer(),
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            if kind != Kind::Notes {
                SetTimer(hwnd, 1, 1000, std::ptr::null());
            }
            SetWindowPos(
                hwnd,
                crate::desk::above_layer(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        hwnd
    }

    pub fn sync(
        wins: &mut Vec<Win>,
        clock: bool,
        notes: bool,
        pomodoro: bool,
        notes_text: &str,
        scale: f32,
    ) {
        let mut desired: Vec<(Kind, i32, i32)> = Vec::new();
        if clock {
            desired.push((Kind::Clock, 280, 140));
        }
        if notes {
            desired.push((Kind::Notes, 280, 240));
        }
        if pomodoro {
            desired.push((Kind::Pomodoro, 250, 250));
        }

        wins.retain(|w| {
            let keep = desired.iter().any(|(k, _, _)| *k == w.kind);
            if !keep {
                unsafe { DestroyWindow(w.hwnd) };
            }
            keep
        });

        let mut work = WRect { l: 0, t: 0, r: 0, b: 0 };
        let ok = unsafe {
            SystemParametersInfoW(
                0x0030, // SPI_GETWORKAREA
                0,
                &mut work as *mut WRect as *mut c_void,
                0,
            )
        } != 0;
        if !ok {
            work = WRect {
                l: 0,
                t: 0,
                r: 1920,
                b: 1080,
            };
        }
        let mut offset = (20.0 * scale) as i32;
        for (kind, lw, lh) in desired {
            let w = (lw as f32 * scale) as i32;
            let h = (lh as f32 * scale) as i32;
            let x = work.r - w - (20.0 * scale) as i32;
            let y = work.t + offset;
            offset += h + (12.0 * scale) as i32;
            if let Some(win) = wins.iter_mut().find(|w| w.kind == kind) {
                if unsafe { IsWindow(win.hwnd) } == 0 {
                    continue;
                }
                let notes_changed = win.notes != notes_text;
                if notes_changed {
                    set_meta(
                        win.hwnd,
                        Meta {
                            kind,
                            notes: notes_text.to_string(),
                        },
                    );
                    win.notes = notes_text.to_string();
                }
                let rect = (x, y, w, h);
                if win.rect != rect {
                    // Nur bei echter Änderung anfassen: verhindert das
                    // Dauerflackern, das ein Neuzeichnen in jedem Frame erzeugt.
                    unsafe {
                        SetWindowPos(
                            win.hwnd,
                            crate::desk::above_layer(),
                            x,
                            y,
                            w,
                            h,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                        InvalidateRect(win.hwnd, std::ptr::null(), 1);
                    }
                    win.rect = rect;
                } else if notes_changed {
                    unsafe { InvalidateRect(win.hwnd, std::ptr::null(), 1) };
                }
            } else {
                let hwnd = unsafe { create(kind, x, y, w, h, notes_text) };
                if hwnd != 0 {
                    wins.push(Win {
                        kind,
                        hwnd,
                        rect: (x, y, w, h),
                        notes: notes_text.to_string(),
                    });
                }
            }
        }
    }

    pub fn hide_all(wins: &mut Vec<Win>) {
        for w in wins.drain(..) {
            unsafe { DestroyWindow(w.hwnd) };
        }
    }

}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
mod widgets {
    pub enum Kind {
        Clock,
        Notes,
        Pomodoro,
    }
    pub struct Win {
        pub kind: Kind,
        pub hwnd: isize,
    }
    pub fn sync(
        _wins: &mut Vec<Win>,
        _clock: bool,
        _notes: bool,
        _pomodoro: bool,
        _notes_text: &str,
        _scale: f32,
    ) {
    }
    pub fn hide_all(_wins: &mut Vec<Win>) {}
}

use eframe::egui;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke};
use model::*;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// egui-Kontext, damit die nativen Box-Fenster die Oberfläche wecken
/// können (sonst bleiben Änderungen bei verstecktem Fenster liegen).
static UI_CTX: std::sync::OnceLock<eframe::egui::Context> = std::sync::OnceLock::new();

fn wake_ui() {
    if let Some(ctx) = UI_CTX.get() {
        ctx.request_repaint();
    }
}

/// Hält die egui-Schleife am Leben, auch wenn das Einstellungsfenster
/// minimiert oder aus dem Bild geschoben ist. Ohne diesen Takt ruht die
/// Schleife, und dann würden Box-Aktionen (Verschieben, Ausblenden,
/// Symbolwechsel) nie mehr übernommen – der Desktop wirkt eingefroren.
fn start_ui_heartbeat() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::thread::spawn(|| loop {
            if let Some(ctx) = UI_CTX.get() {
                ctx.request_repaint();
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        });
    });
}

const HELP: &str = r#"EasyDesk - Desktop-Boxen (Neubau, ohne Werbung, ohne Konto)

Aufruf:
  easydesk                       normaler Start
  easydesk --screenshot <datei>  Oberfläche als PNG speichern, beenden

Bedienung:
  Boxen-Tab                     Boxen anlegen, einfärben, Regeln und Snapshots
  Desktop bearbeiten           freie Anordnung und Größe der Boxen
  Titel einer Box ziehen        Box auf dem Desktop verschieben
  Doppelklick auf Symbol        Symbol öffnen
  Rechtsklick auf Symbol        Öffnen / Speicherort
  Dateien aus dem Explorer      auf eine Box ziehen
  ALT + 6 / ALT + T / ALT + F   Fenster / Boxen ein-/ausblenden / Suche
  Schließen (X)                nur in den Tray; "Beenden" legt alle Symbole
                                zurück auf den Desktop
  Beenden / nächster Start     Beim Beenden wandern alle Box-Symbole auf den
                                Desktop, beim Start wieder in ihre Boxen.

Dateien (im Benutzerprofil):
  %APPDATA%\EasyDesk\config.ini   Aussehen je Box, DesktopIcon_<Name>
  %APPDATA%\EasyDesk\zonen.json   Boxen, Einträge, Regeln, Snapshots
"#;

// ---------------------------------------------------------------------------
// Desktop-Boxen: je Zone ein eigenständiges, rahmenloses Fenster
// ---------------------------------------------------------------------------
// Der erste Versuch, die Boxen als Kindfenster von Progman anzulegen, war auf
// Windows 11 unsichtbar: das HWND existierte, wurde aber hinter der
// Wallpaper-Ebene gezeichnet. Jetzt ist jede Box ein eigenes Top-Level-Fenster
// mit WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE. WM_NCCALCSIZE entfernt den Rahmen,
// ohne das Fenster in ein WS_POPUP zu verwandeln; nur so bleibt es sichtbar.
// HWND_BOTTOM hält die Boxen hinter normalen Fenstern und vor dem Desktop.
// Der --screenshot-Lauf betritt diesen Pfad nie.

#[cfg(windows)]
#[allow(dead_code)]
mod desk {
    use crate::ellipsize;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};
    use std::sync::{Mutex, OnceLock};

    type Hwnd = isize;
    type Hdc = isize;

    const SW_SHOW: i32 = 5;
    const SW_HIDE: i32 = 0;
    const COL_PROP: &str = "zonen_farben";
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    /// `SetWindowPos`-Sonderwert: ans Ende der Z-Ordnung, aber über dem
    /// Desktop. Damit liegen die Boxen hinter normalen Fenstern und vor
    /// Wallpaper/Symbolen.
    const HWND_BOTTOM: Hwnd = 1;

    #[derive(Clone)]
    pub struct DeskItem {
        pub name: String,
        pub path: String,
        /// Ordner erhalten in der Box ein eigenes, färbbares Symbol.
        pub folder: bool,
        /// `0x00RRGGBB`; 0 = System-Symbol des Explorers.
        pub color: u32,
    }

    /// Eine Box, wie sie die Desktop-Ebene zeichnet (physische Bildschirmpixel).
    #[derive(Clone)]
    pub struct LayerBox {
        pub zone: u64,
        pub title: String,
        pub rect: (i32, i32, i32, i32),
        pub body: u32,
        pub frame: u32,
        pub items: Vec<DeskItem>,
        pub icon: i32,
        /// Schriftgröße der Beschriftungen in physischen Pixeln.
        pub label_size: i32,
        pub cols: i32,
        pub title_h: i32,
        pub cell_h: i32,
        pub labels: bool,
        pub title_mode: u8,
        /// 0 = Umbenennen, 1 = Einklappen, 2 = Nichts.
        pub double_click: u8,
        pub collapsed: bool,
        pub border: i32,
    }

    #[derive(Clone)]
    pub struct LayerWidgets {
        pub clock: bool,
        pub notes: bool,
        pub pomodoro: bool,
        pub notes_text: String,
        pub calendar: bool,
        pub calendar_text: String,
        /// 0 = TT.MM.JJJJ, 1 = JJJJ-MM-TT, 2 = TT.MM.
        pub clock_format: u8,
        /// Freie Positionen je Widget (0 Uhr, 1 Notizen, 2 Pomodoro, 3 Termin)
        /// in Bildschirmpixeln; (0,0) = automatisch anordnen.
        pub pos: [(i32, i32); 4],
    }

    #[derive(Clone, Copy)]
    enum LayerMode {
        Idle,
        Move {
            zone: u64,
            ox: i32,
            oy: i32,
        },
        Resize {
            zone: u64,
            edge: u8,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
        },
        Icon {
            from: Option<u64>,
            index: usize,
            sx: i32,
            sy: i32,
            active: bool,
            target_box: Option<u64>,
            target_slot: usize,
            multi: bool,
        },
        Widget {
            kind: u8,
            ox: i32,
            oy: i32,
        },
        Band {
            zone: u64,
            sx: i32,
            sy: i32,
        },
    }

    /// Alles, was der WndProc zum Zeichnen und für Doppelklicks braucht.
    /// Der WndProc kann keine Rust-Daten am Fenster halten, deshalb diese
    /// Tabelle neben den Fenstern.
    #[derive(Clone)]
    struct Meta {
        zone: u64,
        title: String,
        items: Vec<DeskItem>,
        icon: i32,
        cols: i32,
        title_h: i32,
        cell_h: i32,
        labels: bool,
        /// 0 = immer, 1 = beim Überfahren, 2 = nie
        title_mode: u8,
        hovered: bool,
        group: String,
        /// (Zone, Titel) aller Boxen derselben Tab-Gruppe.
        tabs: Vec<(u64, String)>,
        border: i32,
        collapsed: bool,
    }

    static META: Mutex<Vec<(Hwnd, Meta)>> = Mutex::new(Vec::new());
    static TRACKING: Mutex<Vec<Hwnd>> = Mutex::new(Vec::new());
    static ACTIVE_GROUPS: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    static ICONS_HIDDEN: AtomicBool = AtomicBool::new(false);
    /// Laufender Ziehvorgang: (HWND, Greifversatz x, Greifversatz y).
    static MOVE: Mutex<Option<(Hwnd, i32, i32)>> = Mutex::new(None);
    /// Fertige Verschiebungen für die App: (Zone, x, y) in physischen Pixeln.
    static MOVES: Mutex<Vec<(u64, i32, i32)>> = Mutex::new(Vec::new());
    /// Läuft gerade eine native Breitenänderung?
    static RESIZING: AtomicBool = AtomicBool::new(false);
    /// Fertige Breiten: (Zone, Breite) in physischen Pixeln.
    static SIZES: Mutex<Vec<(u64, i32, i32)>> = Mutex::new(Vec::new());
    /// Abgelegte Dateien aus dem Explorer: (Zone, Pfade).
    static DROPS: Mutex<Vec<(u64, Vec<String>)>> = Mutex::new(Vec::new());
    /// Ein einzelnes Symbol wurde auf einen Ordner in einer Box gezogen.
    #[derive(Clone)]
    pub struct FolderDrop {
        /// `None` = freies Desktop-Symbol, sonst Quellbox.
        pub from_zone: Option<u64>,
        pub path: String,
        pub target_folder: String,
    }
    static FOLDER_DROPS: Mutex<Vec<FolderDrop>> = Mutex::new(Vec::new());
    /// Mehrfachauswahl wurde auf einen Ordner gezogen; das Ziel ist der Ordnerpfad.
    static MULTI_FOLDER_DROPS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    static CLASS: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    static REGISTERED: AtomicBool = AtomicBool::new(false);
    /// Globale Körper-Transparenz in Prozent (aus den Einstellungen).
    static TRANSPARENCY: AtomicU8 = AtomicU8::new(50);

    // Vollflächige Desktop-Ebene (wie iTops TMainBox): zeichnet Wallpaper
    // und alle nicht in Boxen liegenden Desktop-Symbole.
    static LAYER: AtomicIsize = AtomicIsize::new(0);
    static LAYER_STARTED: AtomicBool = AtomicBool::new(false);
    static LAYER_ITEMS: Mutex<Vec<DeskItem>> = Mutex::new(Vec::new());
    static LAYER_BOXES: Mutex<Vec<LayerBox>> = Mutex::new(Vec::new());
    static LAYER_WIDGETS: Mutex<Option<LayerWidgets>> = Mutex::new(None);
    /// Double-Buffer: (MemDC, Bitmap, Breite, Höhe)
    static LAYER_BACK: Mutex<Option<(isize, isize, i32, i32)>> = Mutex::new(None);
    static LAYER_MODE: Mutex<LayerMode> = Mutex::new(LayerMode::Idle);
    /// Aktuell überfahrenes Element (Box-Zone, Box-Element, Desktop-Symbol).
    static LAYER_HOVER_ZONE: Mutex<Option<u64>> = Mutex::new(None);
    static LAYER_HOVER_ITEM: Mutex<Option<(u64, usize)>> = Mutex::new(None);
    static LAYER_HOVER_DESK: Mutex<Option<usize>> = Mutex::new(None);
    static LAYER_TRACKING: AtomicBool = AtomicBool::new(false);
    /// Scroll-Offset pro Box, wenn die Box kleiner als ihr Inhalt ist.
    static LAYER_SCROLL: Mutex<Vec<(u64, i32)>> = Mutex::new(Vec::new());
    static LAYER_POMO: Mutex<(i32, bool, bool)> = Mutex::new((25 * 60, false, true));
    static LAYER_SCALE: Mutex<f32> = Mutex::new(1.0);
    /// (Raster an, Schrittweite in Pixeln) für Bewegen/Größe.
    static LAYER_SNAP: Mutex<(bool, i32)> = Mutex::new((false, 16));
    static LAYER_ORIGIN: Mutex<(i32, i32)> = Mutex::new((0, 0));
    static LAYER_DRAG: Mutex<Option<(usize, i32, i32, bool)>> = Mutex::new(None);
    static DESK_TO_BOX: Mutex<Vec<(String, u64, usize)>> = Mutex::new(Vec::new());
    static LAYER_KEY: Mutex<String> = Mutex::new(String::new());
    // Gerastertes Wandbild (MemDC, Bitmap, Breite, Höhe, Bild-Generation).

    pub fn take_desk_to_box() -> Vec<(String, u64, usize)> {
        DESK_TO_BOX
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }

    pub fn layer_origin() -> (i32, i32) {
        LAYER_ORIGIN
            .lock()
            .map(|g| *g)
            .unwrap_or((0, 0))
    }

    /// Fenster, hinter dem eine Box/ein Widget eingefügt wird, damit es
    /// direkt über der Desktop-Ebene liegt.
    pub fn above_layer() -> Hwnd {
        let l = LAYER.load(Ordering::Relaxed);
        if l != 0 {
            let p = unsafe { GetWindow(l, 3) }; // GW_HWNDPREV
            if p != 0 {
                return p;
            }
            return 0;
        }
        HWND_BOTTOM
    }

    pub fn set_transparency(value: u8) {
        let value = value.min(100);
        let changed = TRANSPARENCY.swap(value, Ordering::Relaxed) != value;
        if changed {
            if let Ok(g) = META.lock() {
                for (h, _) in g.iter() {
                    unsafe { InvalidateRect(*h, std::ptr::null(), 1) };
                }
            }
            let layer = LAYER.load(Ordering::Relaxed);
            if layer != 0 {
                unsafe { InvalidateRect(layer, std::ptr::null(), 0) };
            }
        }
    }

    /// Aktionen, die das native Box-Fenster auslöst und die App ausführt.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum UiAction {
        Settings(u64),
        Rename(u64),
        ToggleCollapse(u64),
        Delete(u64),
        NewBox,
        HideBoxes,
        Sort(u64, u8),
        EmptyBox(u64),
        BringToFront(u64),
        /// Ordner in einer Box anlegen.
        NewFolder(u64),
        /// Ordner in einer Box umbenennen (Zone, Index).
        RenameItem(u64, usize),
        /// Ordnerfarbe setzen (Zone, Index, 0x00RRGGBB; 0 = Standard).
        SetItemColor(u64, usize, u32),
        /// Eintrag aus einer Box entfernen (Datei/Ordner zurück auf Desktop).
        RemoveItem(u64, usize),
    }

    static ACTIONS: Mutex<Vec<UiAction>> = Mutex::new(Vec::new());
    /// (Zone, von-Index, nach-Index) für manuell verschobene Symbole.
    static ICON_MOVES: Mutex<Vec<(u64, usize, usize)>> = Mutex::new(Vec::new());
    /// Symbol wurde aus einer Box herausgezogen und soll zurück auf den Desktop.
    static EJECT: Mutex<Vec<(u64, usize)>> = Mutex::new(Vec::new());
    /// Widget verschoben: (Art, x, y) in Bildschirmpixeln.
    static WIDGET_MOVES: Mutex<Vec<(u8, i32, i32)>> = Mutex::new(Vec::new());
    /// Mehrfachauswahl: (Zone, Index).
    static SELECTION: Mutex<Vec<(u64, usize)>> = Mutex::new(Vec::new());
    /// "Auswahl entfernen" wurde im Menü gewählt.
    static REMOVE_SELECTED: AtomicBool = AtomicBool::new(false);
    /// Gummiband beim Aufziehen (x1, y1, x2, y2) in Bildschirmpixeln.
    static BAND: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);
    /// Mehrere markierte Symbole in eine andere Box ziehen.
    static MULTI_MOVE: Mutex<Vec<(u64, u64, usize)>> = Mutex::new(Vec::new());
    /// (Quell-Zone, Quell-Index, Ziel-Zone, Ziel-Index) beim Ziehen in eine
    /// andere Box.
    static ICON_TRANSFERS: Mutex<Vec<(u64, usize, u64, usize)>> = Mutex::new(Vec::new());

    #[derive(Clone, Copy)]
    struct IconDrag {
        hwnd: Hwnd,
        zone: u64,
        from: usize,
        start_x: i32,
        start_y: i32,
        active: bool,
        target: usize,
    }

    static ICON_DRAG: Mutex<Option<IconDrag>> = Mutex::new(None);

    pub fn take_actions() -> Vec<UiAction> {
        ACTIONS
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }

    pub fn take_eject() -> Vec<(u64, usize)> {
        EJECT.lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }

    pub fn take_widget_moves() -> Vec<(u8, i32, i32)> {
        WIDGET_MOVES
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }

    pub fn selection_toggle(zone: u64, index: usize) {
        if let Ok(mut g) = SELECTION.lock() {
            if let Some(pos) = g.iter().position(|(z, i)| *z == zone && *i == index) {
                g.remove(pos);
            } else {
                g.push((zone, index));
            }
        }
    }

    pub fn selection_contains(zone: u64, index: usize) -> bool {
        SELECTION
            .lock()
            .map(|g| g.iter().any(|(z, i)| *z == zone && *i == index))
            .unwrap_or(false)
    }

    pub fn selection_len() -> usize {
        SELECTION.lock().map(|g| g.len()).unwrap_or(0)
    }

    pub fn selection_clear() {
        if let Ok(mut g) = SELECTION.lock() {
            g.clear();
        }
    }

    pub fn take_selection() -> Vec<(u64, usize)> {
        match SELECTION.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => Vec::new(),
        }
    }

    pub fn mark_remove_selected() {
        REMOVE_SELECTED.store(true, Ordering::Relaxed);
    }

    pub fn take_remove_selected() -> bool {
        REMOVE_SELECTED.swap(false, Ordering::Relaxed)
    }

    pub fn take_multi_moves() -> Vec<(u64, u64, usize)> {
        match MULTI_MOVE.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => Vec::new(),
        }
    }

    pub fn band_set(x1: i32, y1: i32, x2: i32, y2: i32) {
        if let Ok(mut g) = BAND.lock() {
            *g = Some((x1, y1, x2, y2));
        }
    }

    pub fn band_take() -> Option<(i32, i32, i32, i32)> {
        BAND.lock().ok().and_then(|mut g| g.take())
    }

    pub fn take_icon_moves() -> Vec<(u64, usize, usize)> {
        ICON_MOVES
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }

    pub fn take_icon_transfers() -> Vec<(u64, usize, u64, usize)> {
        ICON_TRANSFERS
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }

    fn queue_action(action: UiAction) {
        if let Ok(mut g) = ACTIONS.lock() {
            g.push(action);
        }
        crate::wake_ui();
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct WRect {
        l: i32,
        t: i32,
        r: i32,
        b: i32,
    }

    #[repr(C)]
    struct ShFileInfo {
        icon: isize,
        i_icon: i32,
        attributes: u32,
        display_name: [u16; 260],
        type_name: [u16; 80],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct TrackMouse {
        cb_size: u32,
        flags: u32,
        hwnd: Hwnd,
        hover_time: u32,
    }

    #[repr(C)]
    struct WndClass {
        style: u32,
        wndproc: usize,
        cls_extra: i32,
        wnd_extra: i32,
        instance: isize,
        icon: isize,
        cursor: isize,
        background: isize,
        menu: *const u16,
        name: *const u16,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(cls: *const WndClass) -> u16;
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: Hwnd,
            menu: isize,
            inst: isize,
            param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
        fn FindWindowW(class: *const u16, title: *const u16) -> Hwnd;
        fn DestroyWindow(hwnd: Hwnd) -> i32;
        fn IsWindow(hwnd: Hwnd) -> i32;
        fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn GetClientRect(hwnd: Hwnd, rc: *mut WRect) -> i32;
        fn GetWindowRect(hwnd: Hwnd, rc: *mut WRect) -> i32;
        fn GetShellWindow() -> Hwnd;
        fn GetWindow(hwnd: Hwnd, cmd: u32) -> Hwnd;
        fn GetTopWindow(hwnd: Hwnd) -> Hwnd;
        fn GetClassNameW(hwnd: Hwnd, buf: *mut u16, len: i32) -> i32;
        fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
        fn ScreenToClient(hwnd: Hwnd, p: *mut Point) -> i32;
        fn TrackMouseEvent(t: *mut TrackMouse) -> i32;
        fn SetCapture(hwnd: Hwnd) -> Hwnd;
        fn ReleaseCapture() -> i32;
        fn BeginPaint(hwnd: Hwnd, ps: *mut c_void) -> Hdc;
        fn EndPaint(hwnd: Hwnd, ps: *const c_void) -> i32;
        fn InvalidateRect(hwnd: Hwnd, rc: *const WRect, erase: i32) -> i32;
        fn FillRect(hdc: Hdc, rc: *const WRect, brush: isize) -> i32;
        fn FrameRect(hdc: Hdc, rc: *const WRect, brush: isize) -> i32;
        fn SetPropW(hwnd: Hwnd, name: *const u16, data: isize) -> i32;
        fn GetPropW(hwnd: Hwnd, name: *const u16) -> isize;
        fn DrawIconEx(
            hdc: Hdc,
            x: i32,
            y: i32,
            icon: isize,
            cx: i32,
            cy: i32,
            istep: u32,
            brush: isize,
            flags: u32,
        ) -> i32;        fn DestroyIcon(icon: isize) -> i32;
        fn DrawTextW(hdc: Hdc, text: *const u16, len: i32, rc: *mut WRect, flags: u32) -> i32;
        fn GetCursorPos(p: *mut Point) -> i32;
        fn GetAsyncKeyState(key: i32) -> i16;
        fn GetKeyState(key: i32) -> i16;
        fn CreatePopupMenu() -> isize;
        fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(
            menu: isize,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            hwnd: Hwnd,
            rc: *const c_void,
        ) -> i32;
        fn DestroyMenu(menu: isize) -> i32;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn PostMessageW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> i32;
        fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostQuitMessage(code: i32);
        fn SetTimer(hwnd: Hwnd, id: usize, ms: u32, cb: *const c_void) -> usize;
        fn GetSystemMetrics(index: i32) -> i32;
        fn GetSysColor(index: i32) -> u32;
        fn SetLayeredWindowAttributes(hwnd: Hwnd, key: u32, alpha: u8, flags: u32) -> i32;
        fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, winini: u32) -> i32;
        fn Polygon(hdc: Hdc, points: *const Point, n: i32) -> i32;
        fn GetDC(hwnd: Hwnd) -> Hdc;
        fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
        fn LoadCursorW(inst: isize, name: *const u16) -> isize;
        fn SetCursor(cursor: isize) -> isize;
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
    }

    // Für den halbtransparenten Boxkörper: eine einfarbige 32-Bit-Fläche
    // mit Alpha-Kanal wird per `AlphaBlend` über das Hintergrundbild gelegt.
    // So bleiben Symbole und Text deckend, während der Körper durchscheint.
    #[link(name = "msimg32")]
    extern "system" {
        fn AlphaBlend(
            dst: Hdc,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            src: Hdc,
            sx: i32,
            sy: i32,
            sw: i32,
            sh: i32,
            blend: BlendFunction,
        ) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHGetFileInfoW(
            path: *const u16,
            attributes: u32,
            info: *mut ShFileInfo,
            size: u32,
            flags: u32,
        ) -> usize;
        fn ShellExecuteW(
            hwnd: isize,
            op: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
        fn DragAcceptFiles(hwnd: Hwnd, accept: i32);
        fn DragQueryFileW(hdrop: isize, index: u32, file: *mut u16, len: u32) -> u32;
        fn DragFinish(hdrop: isize);
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateSolidBrush(colour: u32) -> isize;
        fn DeleteObject(obj: isize) -> i32;
        fn SelectObject(hdc: Hdc, obj: isize) -> isize;
        fn GetStockObject(i: i32) -> isize;
        fn SetTextColor(hdc: Hdc, colour: u32) -> u32;
        fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
        fn TextOutW(hdc: Hdc, x: i32, y: i32, text: *const u16, len: i32) -> i32;
        fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        fn CreateCompatibleBitmap(hdc: Hdc, w: i32, h: i32) -> isize;
        fn BitBlt(hdc: Hdc, x: i32, y: i32, w: i32, h: i32, src: Hdc, sx: i32, sy: i32, rop: u32) -> i32;
        fn SetViewportOrgEx(hdc: Hdc, x: i32, y: i32, old: *mut Point) -> i32;
        fn DeleteDC(hdc: Hdc) -> i32;
        fn CreateDIBSection(
            hdc: Hdc,
            info: *const BitmapInfo,
            usage: u32,
            bits: *mut *mut c_void,
            section: isize,
            offset: u32,
        ) -> isize;
        fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> isize;
        fn SelectClipRgn(hdc: Hdc, rgn: isize) -> i32;
        fn RoundRect(hdc: Hdc, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> i32;
        fn CreatePen(style: i32, width: i32, colour: u32) -> isize;
        fn MoveToEx(hdc: Hdc, x: i32, y: i32, old: *mut Point) -> i32;
        fn LineTo(hdc: Hdc, x: i32, y: i32) -> i32;
        fn Ellipse(hdc: Hdc, l: i32, t: i32, r: i32, b: i32) -> i32;
        fn SaveDC(hdc: Hdc) -> i32;
        fn RestoreDC(hdc: Hdc, saved: i32) -> i32;
        fn IntersectClipRect(hdc: Hdc, l: i32, t: i32, r: i32, b: i32) -> i32;
        fn CreateFontW(
            height: i32,
            width: i32,
            esc: i32,
            orient: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike: u32,
            charset: u32,
            out_precision: u32,
            clip: u32,
            quality: u32,
            pitch: u32,
            face: *const u16,
        ) -> isize;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
        fn GetLocalTime(t: *mut SystemTime);
    }

    #[repr(C)]
    struct GdiplusStartupInput {
        version: u32,
        callback: usize,
        suppress_background: i32,
        suppress_codecs: i32,
    }

    #[link(name = "gdiplus")]
    extern "system" {
        fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
        fn GdipLoadImageFromFile(path: *const u16, image: *mut usize) -> i32;
        fn GdipGetImageWidth(image: usize, width: *mut u32) -> i32;
        fn GdipGetImageHeight(image: usize, height: *mut u32) -> i32;
        fn GdipDisposeImage(image: usize) -> i32;
        fn GdipCreateFromHDC(hdc: Hdc, graphics: *mut usize) -> i32;
        fn GdipDeleteGraphics(graphics: usize) -> i32;
        fn GdipSetInterpolationMode(graphics: usize, mode: i32) -> i32;
        fn GdipDrawImageRectI(graphics: usize, image: usize, x: i32, y: i32, w: i32, h: i32) -> i32;
        fn GdipSetSmoothingMode(graphics: usize, mode: i32) -> i32;
        fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut usize) -> i32;
        fn GdipDeletePen(pen: usize) -> i32;
        fn GdipDrawLinesI(graphics: usize, pen: usize, points: *const Point, count: i32) -> i32;
        fn GdipCreateSolidFill(color: u32, brush: *mut usize) -> i32;
        fn GdipDeleteBrush(brush: usize) -> i32;
        fn GdipFillEllipseI(graphics: usize, brush: usize, x: i32, y: i32, w: i32, h: i32) -> i32;
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_ppm: i32,
        y_ppm: i32,
        clr_used: u32,
        clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [u32; 3],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct BlendFunction {
        blend_op: u8,
        blend_flags: u8,
        source_constant_alpha: u8,
        alpha_format: u8,
    }

    static GDIP_TOKEN: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    static WALLPAPER: Mutex<Option<(usize, u32, u32)>> = Mutex::new(None);
    static WALLPAPER_LOADED: AtomicBool = AtomicBool::new(false);

    /// Nach einem Wallpaper-Wechsel die gepufferte Bilddatei neu laden.
    pub fn refresh_wallpaper() {
        WALLPAPER_LOADED.store(false, Ordering::Relaxed);
        clear_bg_cache();
        WALL_MODE.store(wallpaper_mode(), Ordering::Relaxed);
        if let Ok(g) = META.lock() {
            for (h, _) in g.iter() {
                unsafe { InvalidateRect(*h, std::ptr::null(), 1) };
            }
        }
        let l = LAYER.load(Ordering::Relaxed);
        if l != 0 {
            unsafe { InvalidateRect(l, std::ptr::null(), 1) };
        }
    }

    fn wallpaper_path() -> String {
        #[link(name = "user32")]
        extern "system" {
            fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, winini: u32) -> i32;
        }
        let mut buf = [0u16; 1024];
        let ok = unsafe {
            SystemParametersInfoW(
                0x0073,
                buf.len() as u32,
                buf.as_mut_ptr() as *mut c_void,
                0,
            )
        };
        if ok != 0 {
            let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
            String::from_utf16_lossy(&buf[..n])
        } else {
            String::new()
        }
    }

    fn wallpaper() -> Option<(usize, u32, u32)> {
        if !WALLPAPER_LOADED.swap(true, Ordering::Relaxed) {
            let loaded = load_wallpaper();
            if let Ok(mut g) = WALLPAPER.lock() {
                *g = loaded;
            }
        }
        WALLPAPER.lock().ok().and_then(|g| *g)
    }

    fn load_wallpaper() -> Option<(usize, u32, u32)> {
        let token = GDIP_TOKEN.get_or_init(|| {
            let input = GdiplusStartupInput {
                version: 1,
                callback: 0,
                suppress_background: 0,
                suppress_codecs: 0,
            };
            let mut token = 0usize;
            unsafe { GdiplusStartup(&mut token, &input, std::ptr::null_mut()) };
            token
        });
        if *token == 0 {
            return None;
        }
        let path = wallpaper_path();
        if path.is_empty() {
            return None;
        }
        let wide_path = wide(&path);
        let mut image = 0usize;
        if unsafe { GdipLoadImageFromFile(wide_path.as_ptr(), &mut image) } != 0 {
            return None;
        }
        let mut w = 0u32;
        let mut h = 0u32;
        unsafe {
            GdipGetImageWidth(image, &mut w);
            GdipGetImageHeight(image, &mut h);
        }
        if w == 0 || h == 0 {
            unsafe { GdipDisposeImage(image) };
            None
        } else {
            Some((image, w, h))
        }
    }

    pub unsafe fn paint_card(
        hdc: Hdc,
        hwnd: Hwnd,
        w: i32,
        h: i32,
        body: u32,
        transparency: u8,
    ) {
        let rc = WRect { l: 0, t: 0, r: w, b: h };
        let mut win = WRect { l: 0, t: 0, r: 0, b: 0 };
        GetWindowRect(hwnd, &mut win);
        let screen_w = GetSystemMetrics(0);
        let screen_h = GetSystemMetrics(1);
        let body = if body == 0 { 0x3A3A3A } else { body };
        let mut painted = false;
        if let Some((image, iw, ih)) = wallpaper() {
            let mut g = 0usize;
            if GdipCreateFromHDC(hdc, &mut g) == 0 {
                // Windows zeigt ein Bild standardmäßig füllend und
                // zentriert. Dieselbe Rechnung, nur um die Fensterposition
                // verschoben, ergibt exakt das Bild, das hinter der Karte liegt.
                let scale = (screen_w as f32 / iw as f32).max(screen_h as f32 / ih as f32);
                let dw = (iw as f32 * scale) as i32;
                let dh = (ih as f32 * scale) as i32;
                let dx = (screen_w - dw) / 2 - win.l;
                let dy = (screen_h - dh) / 2 - win.t;
                GdipSetInterpolationMode(g, 7);
                GdipDrawImageRectI(g, image, dx, dy, dw, dh);
                GdipDeleteGraphics(g);
                painted = true;
            }
        }
        if !painted {
            // Einfarbiger Desktop: Körper mit der Desktopfarbe mischen, damit
            // die Transparenz auch ohne Bilddatei stimmt.
            let a = 255u32.saturating_sub((transparency.min(100) as u32) * 255 / 100);
            let desk = GetSysColor(1) & 0x00FF_FFFF;
            let (dr, dg, db) = (desk & 0xFF, (desk >> 8) & 0xFF, (desk >> 16) & 0xFF);
            let (br, bg, bb) = (body & 0xFF, (body >> 8) & 0xFF, (body >> 16) & 0xFF);
            let r = (br * a + dr * (255 - a)) / 255;
            let g = (bg * a + dg * (255 - a)) / 255;
            let b = (bb * a + db * (255 - a)) / 255;
            let brush = CreateSolidBrush(colour_ref((r << 16) | (g << 8) | b));
            let old_pen = SelectObject(hdc, GetStockObject(8)); // NULL_PEN
            let old_brush = SelectObject(hdc, brush);
            RoundRect(hdc, 0, 0, w + 1, h + 1, 18, 18);
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            DeleteObject(brush);
            return;
        }

        // Körper als halbtransparente Fläche über das Hintergrundbild.
        // Ecken bleiben außen vor (abgerundet), damit sie wie die echte
        // Tapete durchscheinen.
        let w = rc.r.max(1);
        let h = rc.b.max(1);
        let alpha = 255u8.saturating_sub(((transparency.min(100) as u32) * 255 / 100) as u8);
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: w,
                height: -h,
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_ppm: 0,
                y_ppm: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0; 3],
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(0, &info, 0, &mut bits, 0, 0);
        if dib == 0 || bits.is_null() {
            let brush = CreateSolidBrush(colour_ref(body));
            FillRect(hdc, &rc, brush);
            DeleteObject(brush);
            return;
        }
        let br = (body & 0xFF) as u32;
        let bg = ((body >> 8) & 0xFF) as u32;
        let bb = ((body >> 16) & 0xFF) as u32;
        // AlphaBlend mit AC_SRC_ALPHA erwartet vormultiplizierte Farben.
        let a = alpha as u32;
        let pr = (br * a / 255) as u8;
        let pg = (bg * a / 255) as u8;
        let pb = (bb * a / 255) as u8;
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        let mut i = 0usize;
        while i + 3 < px.len() {
            px[i] = pb;
            px[i + 1] = pg;
            px[i + 2] = pr;
            px[i + 3] = alpha;
            i += 4;
        }
        let mem = CreateCompatibleDC(0);
        let old = SelectObject(mem, dib);
        let radius = 18;
        let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, radius, radius);
        if rgn != 0 {
            SelectClipRgn(hdc, rgn);
        }
        let blend = BlendFunction {
            blend_op: 0,          // AC_SRC_OVER
            blend_flags: 0,
            source_constant_alpha: 255,
            alpha_format: 1,      // AC_SRC_ALPHA
        };
        AlphaBlend(hdc, 0, 0, w, h, mem, 0, 0, w, h, blend);
        if rgn != 0 {
            // NULL hebt den Clip wieder auf (SelectClipRgn liefert keinen
            // alten Handle zurück, sondern nur die Komplexität).
            SelectClipRgn(hdc, 0);
            DeleteObject(rgn);
        }
        SelectObject(mem, old);
        DeleteDC(mem);
        DeleteObject(dib);
    }

    fn wide(s: &str) -> Vec<u16> {
        let mut v: Vec<u16> = s.encode_utf16().collect();
        v.push(0);
        v
    }

    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    fn text_out(hdc: Hdc, x: i32, y: i32, text: &str) {
        let t: Vec<u16> = text.encode_utf16().collect();
        unsafe { TextOutW(hdc, x, y, t.as_ptr(), t.len() as i32) };
    }

    /// `0x00RRGGBB` -> COLORREF `0x00BBGGRR`.
    fn colour_ref(rgb: u32) -> u32 {
        let r = (rgb >> 16) & 0xFF;
        let g = (rgb >> 8) & 0xFF;
        let b = rgb & 0xFF;
        (b << 16) | (g << 8) | r
    }

    fn pack(body: u32, frame: u32) -> isize {
        ((body & 0xFF_FFFF) as isize) | (((frame & 0xFF_FFFF) as isize) << 24)
    }

    fn meta_of(hwnd: Hwnd) -> Option<Meta> {
        match META.lock() {
            Ok(g) => g
                .iter()
                .find(|(h, _)| *h == hwnd)
                .map(|(_, m)| m.clone()),
            Err(_) => None,
        }
    }

    fn set_meta(hwnd: Hwnd, meta: Meta) {
        if let Ok(mut g) = META.lock() {
            if let Some(e) = g.iter_mut().find(|(h, _)| *h == hwnd) {
                e.1 = meta;
            } else {
                g.push((hwnd, meta));
            }
        }
    }

    fn forget_meta(hwnd: Hwnd) {
        if let Ok(mut g) = META.lock() {
            g.retain(|(h, _)| *h != hwnd);
        }
    }

    pub fn take_moves() -> Vec<(u64, i32, i32)> {
        match MOVES.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => Vec::new(),
        }
    }

    pub fn take_drops() -> Vec<(u64, Vec<String>)> {
        match DROPS.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => Vec::new(),
        }
    }

    pub fn take_folder_drops() -> Vec<FolderDrop> {
        match FOLDER_DROPS.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => Vec::new(),
        }
    }

    pub fn take_multi_folder_drops() -> Vec<String> {
        match MULTI_FOLDER_DROPS.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => Vec::new(),
        }
    }

    fn is_dragging() -> bool {
        MOVE.lock().map(|m| m.is_some()).unwrap_or(false) || RESIZING.load(Ordering::Relaxed)
    }

    pub fn take_sizes() -> Vec<(u64, i32, i32)> {
        match SIZES.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => Vec::new(),
        }
    }

    /// Symbol nur einmal von der Shell holen und zwischenspeichern –
    /// SHGetFileInfoW ist sonst bei jedem Neuzeichnen sehr teuer.
    fn icon_cached(path: &str) -> isize {
        static ICONS: Mutex<Option<std::collections::HashMap<String, isize>>> = Mutex::new(None);
        let mut g = match ICONS.lock() {
            Ok(g) => g,
            Err(_) => return icon_of(path),
        };
        if g.is_none() {
            *g = Some(std::collections::HashMap::new());
        }
        if let Some(map) = g.as_mut() {
            if let Some(ic) = map.get(path) {
                return *ic;
            }
            let ic = icon_of(path);
            map.insert(path.to_string(), ic);
            return ic;
        }
        0
    }

    fn icon_of(path: &str) -> isize {
        let p = wide(path);
        let mut info = ShFileInfo {
            icon: 0,
            i_icon: 0,
            attributes: 0,
            display_name: [0; 260],
            type_name: [0; 80],
        };
        let ok = unsafe {
            SHGetFileInfoW(
                p.as_ptr(),
                0,
                &mut info,
                std::mem::size_of::<ShFileInfo>() as u32,
                0x0000_0100, // SHGFI_ICON
            )
        };
        if ok != 0 {
            info.icon
        } else {
            0
        }
    }

    fn open_item(path: &str) {
        let file = wide(path);
        let op = wide("open");
        unsafe {
            ShellExecuteW(
                0,
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            );
        }
    }

    /// Rechnet einen Mausklick in den Index des Symbols um. Dieselbe
    /// Rasterrechnung wie in `paint`; deshalb liegt sie in einer Funktion.
    fn item_at(meta: &Meta, x: i32, y: i32, width: i32) -> Option<usize> {
        let pad = 10;
        let cols = meta.cols.max(1);
        let cell_w = ((width - 2 * pad) / cols).max(1);
        let cell_h = meta.cell_h.max(1);
        let rel_x = x - pad;
        let rel_y = y - meta.title_h - 8;
        if rel_x < 0 || rel_y < 0 {
            return None;
        }
        let col = rel_x / cell_w;
        let row = rel_y / cell_h;
        if col >= cols {
            return None;
        }
        let index = (row * cols + col) as usize;
        if index < meta.items.len() {
            Some(index)
        } else {
            None
        }
    }

    /// Ziel-Slot beim Ziehen eines Symbols. Leere Zellen am Ende werden auf
    /// das letzte vorhandene Symbol begrenzt, damit nichts verschwindet.
    fn slot_at(meta: &Meta, x: i32, y: i32, width: i32) -> Option<usize> {
        if meta.items.is_empty() {
            return None;
        }
        let pad = 10;
        let cols = meta.cols.max(1);
        let cell_w = ((width - 2 * pad) / cols).max(1);
        let cell_h = meta.cell_h.max(1);
        let rel_x = x - pad;
        let rel_y = y - meta.title_h - 8;
        if rel_x < 0 {
            return Some(0);
        }
        let col = (rel_x / cell_w).clamp(0, cols - 1);
        let row = (rel_y.max(0)) / cell_h;
        let slot = (row * cols + col) as usize;
        Some(slot.min(meta.items.len() - 1))
    }

    /// Ziel-Box unter einem Bildschirmpunkt, außer der Quell-Zone.
    fn zone_at_screen_except(p: Point, skip_zone: u64) -> Option<Hwnd> {
        if let Ok(g) = META.lock() {
            for (h, m) in g.iter() {
                if m.zone == skip_zone {
                    continue;
                }
                let mut r = WRect { l: 0, t: 0, r: 0, b: 0 };
                unsafe { GetWindowRect(*h, &mut r) };
                if p.x >= r.l && p.x < r.r && p.y >= r.t && p.y < r.b {
                    return Some(*h);
                }
            }
        }
        None
    }

    /// Liefert `true`, wenn das Symbol-Ziehen dieses Fenster gerade beansprucht.
    fn icon_drag_move(hwnd: Hwnd) -> bool {
        let mut p = Point { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        let mut repaint = false;
        let mut claimed = false;
        if let Ok(mut g) = ICON_DRAG.lock() {
            if let Some(d) = g.as_mut() {
                if d.hwnd == hwnd {
                    claimed = true;
                    let dx = p.x - d.start_x;
                    let dy = p.y - d.start_y;
                    if !d.active && dx * dx + dy * dy > 36 {
                        d.active = true;
                    }
                    if d.active {
                        let mut cp = p;
                        unsafe { ScreenToClient(hwnd, &mut cp) };
                        let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
                        unsafe { GetClientRect(hwnd, &mut rc) };
                        if let Some(meta) = meta_of(hwnd) {
                            if let Some(t) = slot_at(&meta, cp.x, cp.y, rc.r) {
                                d.target = t;
                            }
                        }
                        repaint = true;
                    }
                }
            }
        }
        if repaint {
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
        }
        claimed
    }

    unsafe fn paint(hwnd: Hwnd) {
        let mut ps = [0u64; 9];
        let hdc = BeginPaint(hwnd, ps.as_mut_ptr() as *mut c_void);
        let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
        GetClientRect(hwnd, &mut rc);
        let name = wide(COL_PROP);
        let v = GetPropW(hwnd, name.as_ptr());
        let body = (v & 0xFF_FFFF) as u32;
        let frame = ((v >> 24) & 0xFF_FFFF) as u32;
        let meta = meta_of(hwnd);

        let transparency = TRANSPARENCY.load(Ordering::Relaxed);
        // Hintergrundbild + halbtransparenter Körper: exakt der Eindruck
        // einer durchsichtigen Box, während Symbole und Text deckend bleiben.
        paint_card(hdc, hwnd, rc.r, rc.b, body, transparency);

        let frame_brush = CreateSolidBrush(colour_ref(if frame == 0 { 0x5C8CD6 } else { frame }));
        let title_h = meta.as_ref().map(|m| m.title_h).unwrap_or(30);
        let show_title = meta
            .as_ref()
            .map(|m| m.title_mode != 2 && (m.title_mode != 1 || m.hovered))
            .unwrap_or(true);
        if meta.as_ref().map(|m| m.border > 0).unwrap_or(false) {
            FrameRect(hdc, &rc, frame_brush);
        }

        SetBkMode(hdc, 1); // TRANSPARENT
        SetTextColor(hdc, colour_ref(0xFFFFFF));
        let old_font = SelectObject(hdc, GetStockObject(17)); // DEFAULT_GUI_FONT

        if let Some(meta) = &meta {
            if show_title && !meta.group.is_empty() && !meta.tabs.is_empty() {
                let n = meta.tabs.len() as i32;
                let tab_w = (rc.r / n).max(1);
                for (i, (zone, title)) in meta.tabs.iter().enumerate() {
                    let x0 = i as i32 * tab_w;
                    if *zone == meta.zone {
                        // Aktive Registerkarte: helle Unterkante.
                        let hi = WRect {
                            l: x0 + 2,
                            t: (title_h - 3).max(0),
                            r: (x0 + tab_w - 2).min(rc.r),
                            b: title_h.min(rc.b),
                        };
                        let brush = CreateSolidBrush(colour_ref(0xFFFFFF));
                        FillRect(hdc, &hi, brush);
                        DeleteObject(brush);
                    }
                    let label = ellipsize(title, ((tab_w - 12) / 9).max(3) as usize);
                    let t: Vec<u16> = label.encode_utf16().collect();
                    let mut tr = WRect {
                        l: x0,
                        t: 0,
                        r: (x0 + tab_w).min(rc.r),
                        b: title_h.min(rc.b),
                    };
                    DrawTextW(
                        hdc,
                        t.as_ptr(),
                        t.len() as i32,
                        &mut tr,
                        0x0000_0001 | 0x0000_0004 | 0x0000_0020 | 0x0000_8000 | 0x0000_0800,
                    );
                }
            } else if show_title && !meta.title.is_empty() {
                // Titel wie im Original: fett, zentriert, direkt oben.
                let face = wide("Segoe UI");
                let title_font = CreateFontW(
                    -((title_h as f32 * 0.52).max(12.0)) as i32,
                    0,
                    0,
                    0,
                    600,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    face.as_ptr(),
                );
                let prev = SelectObject(hdc, title_font);
                let t: Vec<u16> = meta.title.encode_utf16().collect();
                let mut tr = WRect {
                    l: 10,
                    t: 0,
                    r: (rc.r - 40).max(20),
                    b: title_h.min(rc.b),
                };
                DrawTextW(
                    hdc,
                    t.as_ptr(),
                    t.len() as i32,
                    &mut tr,
                    0x0000_0001 | 0x0000_0004 | 0x0000_0020 | 0x0000_8000 | 0x0000_0800,
                );
                // Einklapp-Pfeil rechts als gezeichnete Linien (unabhängig
                // von der Schriftart).
                let pen = CreatePen(0, 2, colour_ref(0xFFFFFF));
                let old_pen = SelectObject(hdc, pen);
                let cx = rc.r - 18;
                let cy = (title_h / 2).max(6);
                unsafe {
                    if meta.collapsed {
                        MoveToEx(hdc, cx - 5, cy - 5, std::ptr::null_mut());
                        LineTo(hdc, cx + 2, cy);
                        LineTo(hdc, cx - 5, cy + 5);
                    } else {
                        MoveToEx(hdc, cx - 5, cy - 3, std::ptr::null_mut());
                        LineTo(hdc, cx + 2, cy + 4);
                        LineTo(hdc, cx + 9, cy - 3);
                    }
                }
                SelectObject(hdc, old_pen);
                DeleteObject(pen);
                SelectObject(hdc, prev);
                DeleteObject(title_font);
            }

            if meta.labels {
                let pad = 10;
                let cols = meta.cols.max(1);
                let cell_w = ((rc.r - 2 * pad) / cols).max(1);
                let cell_h = meta.cell_h.max(1);
                let drag = ICON_DRAG
                    .lock()
                    .ok()
                    .and_then(|g| *g)
                    .filter(|d| d.active && d.hwnd == hwnd);
                if let Some(d) = drag {
                    let col = (d.target as i32) % cols;
                    let row = (d.target as i32) / cols;
                    let cx = pad + col * cell_w;
                    let cy = title_h + 8 + row * cell_h;
                    let target = WRect {
                        l: cx,
                        t: cy,
                        r: (cx + cell_w).min(rc.r),
                        b: (cy + cell_h).min(rc.b),
                    };
                    let brush = CreateSolidBrush(colour_ref(0xFFFFFF));
                    FrameRect(hdc, &target, brush);
                    DeleteObject(brush);
                }
                for (i, it) in meta.items.iter().enumerate() {
                    if drag.map_or(false, |d| d.from == i) {
                        continue;
                    }
                    let col = (i as i32) % cols;
                    let row = (i as i32) / cols;
                    let cx = pad + col * cell_w;
                    let cy = title_h + 8 + row * cell_h;
                    if cy + meta.icon > rc.b {
                        break;
                    }
                    let icon = icon_of(&it.path);
                    if icon != 0 {
                        DrawIconEx(
                            hdc,
                            cx + (cell_w - meta.icon) / 2,
                            cy,
                            icon,
                            meta.icon,
                            meta.icon,
                            0,
                            0,
                            3, // DI_NORMAL
                        );
                        DestroyIcon(icon);
                    } else {
                        // Ersatzzeichen, wenn Windows kein Icon liefert.
                        let fallback = WRect {
                            l: cx + (cell_w - meta.icon) / 2,
                            t: cy,
                            r: cx + (cell_w + meta.icon) / 2,
                            b: cy + meta.icon,
                        };
                        let brush = CreateSolidBrush(colour_ref(0xC4CAD4));
                        FillRect(hdc, &fallback, brush);
                        DeleteObject(brush);
                        let ch: Vec<u16> = it
                            .name
                            .chars()
                            .next()
                            .map(|c| c.to_uppercase().to_string())
                            .unwrap_or_else(|| "?".to_string())
                            .encode_utf16()
                            .collect();
                        SetTextColor(hdc, colour_ref(0x262A32));
                        TextOutW(
                            hdc,
                            fallback.l + meta.icon / 3,
                            fallback.t + meta.icon / 4,
                            ch.as_ptr(),
                            ch.len() as i32,
                        );
                        SetTextColor(hdc, colour_ref(0xFFFFFF));
                    }
                    let mut label = WRect {
                        l: cx + 2,
                        t: cy + meta.icon + 2,
                        r: cx + cell_w - 2,
                        b: cy + cell_h,
                    };
                    let text: Vec<u16> = it.name.encode_utf16().collect();
                    DrawTextW(
                        hdc,
                        text.as_ptr(),
                        text.len() as i32,
                        &mut label,
                        0x0000_0001 | 0x0000_0010 | 0x0000_8000 | 0x0000_0800,
                    );
                }
                // Gezogenes Symbol am Cursor anzeigen.
                if let Some(d) = drag {
                    if let Some(it) = meta.items.get(d.from) {
                        let mut p = Point { x: 0, y: 0 };
                        unsafe {
                            GetCursorPos(&mut p);
                            ScreenToClient(hwnd, &mut p);
                        }
                        let icon = icon_of(&it.path);
                        if icon != 0 {
                            DrawIconEx(
                                hdc,
                                p.x - meta.icon / 2,
                                p.y - meta.icon / 2,
                                icon,
                                meta.icon,
                                meta.icon,
                                0,
                                0,
                                3,
                            );
                            DestroyIcon(icon);
                        }
                    }
                }
            }

            if meta.items.is_empty() {
                let hint = "Datei- oder Ordnersymbole hierher ziehen. Zum Einsortieren auf einen Ordner ziehen.";
                let t: Vec<u16> = hint.encode_utf16().collect();
                let mut tr = WRect {
                    l: 24,
                    t: title_h + 20,
                    r: (rc.r - 24).max(24),
                    b: (rc.b - 16).max(title_h + 40),
                };
                SetTextColor(hdc, colour_ref(0xC8C8C8));
                DrawTextW(
                    hdc,
                    t.as_ptr(),
                    t.len() as i32,
                    &mut tr,
                    0x0000_0001 | 0x0000_0010 | 0x0000_0800,
                );
                SetTextColor(hdc, colour_ref(0xFFFFFF));
            }
        }

        SelectObject(hdc, old_font);
        DeleteObject(frame_brush);
        EndPaint(hwnd, ps.as_ptr() as *const c_void);
    }

    extern "system" fn zone_wndproc(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
        match msg {
            0x000F => {
                // WM_PAINT
                unsafe { paint(hwnd) };
                return 0;
            }
            0x0014 => return 1, // WM_ERASEBKGND: alles in WM_PAINT
            0x0083 => {
                // WM_NCCALCSIZE: Clientbereich = ganzes Fenster (kein Rahmen).
                if wp != 0 {
                    return 0;
                }
            }
            0x0085 => return 0, // WM_NCPAINT: keinen Rahmen malen
            0x0086 => return 1, // WM_NCACTIVATE: keinen Nichtclient-Bereich neu malen
            0x0082 => return 3, // WM_MOUSEACTIVATE: MA_NOACTIVATE (Klick nicht schlucken)
            0x00A2 => return 3, // WM_NCMOUSEACTIVATE: dito für Kanten/Ecken
            0x0231 => {
                // WM_ENTERSIZEMOVE
                RESIZING.store(true, Ordering::Relaxed);
                return 0;
            }
            0x0232 => {
                // WM_EXITSIZEMOVE: neue Größe und Position an die App melden.
                RESIZING.store(false, Ordering::Relaxed);
                let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
                unsafe { GetWindowRect(hwnd, &mut rc) };
                if let Some(meta) = meta_of(hwnd) {
                    if let Ok(mut g) = SIZES.lock() {
                        g.push((meta.zone, rc.r - rc.l, rc.b - rc.t));
                    }
                    if let Ok(mut g) = MOVES.lock() {
                        g.push((meta.zone, rc.l, rc.t));
                    }
                }
                crate::wake_ui();
                return 0;
            }
            0x0215 => {
                // WM_CAPTURECHANGED: angefangene Drags sauber beenden.
                if let Ok(mut g) = ICON_DRAG.lock() {
                    if g.map_or(false, |d| d.hwnd == hwnd) {
                        *g = None;
                        unsafe { InvalidateRect(hwnd, std::ptr::null(), 1) };
                    }
                }
                if let Ok(mut m) = MOVE.lock() {
                    if m.map_or(false, |(h, _, _)| h == hwnd) {
                        *m = None;
                    }
                }
                return 0;
            }
            0x0084 => {
                // WM_NCHITTEST: an den Seiten breiter/ schmaler ziehen,
                // sonst normales Klickziel für Symbole und Titelleiste.
                let mut p = Point {
                    x: (lp & 0xFFFF) as i16 as i32,
                    y: ((lp >> 16) & 0xFFFF) as i16 as i32,
                };
                let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
                unsafe {
                    ScreenToClient(hwnd, &mut p);
                    GetClientRect(hwnd, &mut rc);
                }
                let edge = 6;
                if p.y >= 0 && p.y < rc.b && p.x >= 0 && p.x < rc.r {
                    let left = p.x < edge;
                    let right = p.x >= rc.r - edge;
                    let top = p.y < edge;
                    let bottom = p.y >= rc.b - edge;
                    if left || right || top || bottom {
                        return match (left, right, top, bottom) {
                            (true, _, true, _) => 13,    // HTTOPLEFT
                            (_, true, true, _) => 14,    // HTTOPRIGHT
                            (true, _, _, true) => 16,    // HTBOTTOMLEFT
                            (_, true, _, true) => 17,    // HTBOTTOMRIGHT
                            (true, _, _, _) => 10,       // HTLEFT
                            (_, true, _, _) => 11,       // HTRIGHT
                            (_, _, true, _) => 12,       // HTTOP
                            (_, _, _, true) => 15,       // HTBOTTOM
                            _ => 0,                      // HTCLIENT
                        };
                    }
                    return 0; // HTCLIENT
                }
                return 0; // HTCLIENT
            }
            0x00A3 => {
                // WM_NCLBUTTONDBLCLK auf der Titelzeile: ein-/ausklappen.
                if let Some(meta) = meta_of(hwnd) {
                    queue_action(UiAction::ToggleCollapse(meta.zone));
                }
                return 0;
            }
            0x0203 => {
                // WM_LBUTTONDBLCLK: Titel = ein-/ausklappen, Symbol = öffnen.
                let mut pt = Point { x: 0, y: 0 };
                let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
                unsafe {
                    GetCursorPos(&mut pt);
                    ScreenToClient(hwnd, &mut pt);
                    GetClientRect(hwnd, &mut rc);
                }
                if let Some(meta) = meta_of(hwnd) {
                    if pt.y < meta.title_h.max(26) {
                        if meta.group.is_empty() {
                            queue_action(UiAction::ToggleCollapse(meta.zone));
                        }
                        return 0;
                    }
                    if let Some(index) = item_at(&meta, pt.x, pt.y, rc.r) {
                        if let Some(it) = meta.items.get(index) {
                            open_item(&it.path);
                        }
                    }
                }
                return 0;
            }
            0x0201 => {
                // WM_LBUTTONDOWN: Registerkarten, Einklapp-Pfeil, Symbol-Drag
                // oder Verschieben der Box (leere Fläche).
                let mut pt = Point { x: 0, y: 0 };
                let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
                unsafe {
                    GetCursorPos(&mut pt);
                    ScreenToClient(hwnd, &mut pt);
                    GetClientRect(hwnd, &mut rc);
                }
                let (x, y) = (pt.x, pt.y);
                if let Some(meta) = meta_of(hwnd) {
                    if !meta.group.is_empty() && y < meta.title_h && !meta.tabs.is_empty() {
                        let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
                        unsafe { GetClientRect(hwnd, &mut rc) };
                        let idx = ((x.max(0) as i64 * meta.tabs.len() as i64)
                            / rc.r.max(1) as i64)
                            .clamp(0, meta.tabs.len() as i64 - 1) as usize;
                        if let Some((target, _)) = meta.tabs.get(idx) {
                            if *target != meta.zone {
                                if let Ok(mut a) = ACTIVE_GROUPS
                                    .get_or_init(|| Mutex::new(HashMap::new()))
                                    .lock()
                                {
                                    a.insert(meta.group.clone(), *target);
                                }
                                if let Ok(g) = META.lock() {
                                    if let Some((th, _)) = g
                                        .iter()
                                        .find(|(_, m)| m.zone == *target && m.group == meta.group)
                                    {
                                        unsafe {
                                            ShowWindow(*th, SW_SHOW);
                                            ShowWindow(hwnd, SW_HIDE);
                                            InvalidateRect(*th, std::ptr::null(), 1);
                                        }
                                    }
                                }
                                return 0;
                            }
                        }
                    }
                    // Einklapp-Pfeil rechts in der Titelzeile.
                    if meta.group.is_empty()
                        && y < meta.title_h.max(26)
                        && x >= rc.r - 36
                    {
                        queue_action(UiAction::ToggleCollapse(meta.zone));
                        return 0;
                    }
                    // Klick auf ein Symbol startet das Umsortieren.
                    if let Some(index) = item_at(&meta, x, y, rc.r) {
                        let mut p = Point { x: 0, y: 0 };
                        unsafe {
                            GetCursorPos(&mut p);
                            SetCapture(hwnd);
                        }
                        if let Ok(mut d) = ICON_DRAG.lock() {
                            *d = Some(IconDrag {
                                hwnd,
                                zone: meta.zone,
                                from: index,
                                start_x: p.x,
                                start_y: p.y,
                                active: false,
                                target: index,
                            });
                        }
                        return 0;
                    }
                    // Leere Fläche: Box verschieben.
                    let mut wr = WRect { l: 0, t: 0, r: 0, b: 0 };
                    let mut p = Point { x: 0, y: 0 };
                    unsafe {
                        GetWindowRect(hwnd, &mut wr);
                        GetCursorPos(&mut p);
                        SetCapture(hwnd);
                    }
                    if let Ok(mut m) = MOVE.lock() {
                        *m = Some((hwnd, p.x - wr.l, p.y - wr.t));
                    }
                    return 0;
                }
            }
            0x02A3 => {
                // WM_MOUSELEAVE: Titel wieder ausblenden, wenn gewünscht.
                if let Ok(mut g) = META.lock() {
                    if let Some((_, m)) = g.iter_mut().find(|(h, _)| *h == hwnd) {
                        if m.hovered {
                            m.hovered = false;
                            if m.title_mode == 1 {
                                unsafe { InvalidateRect(hwnd, std::ptr::null(), 1) };
                            }
                        }
                    }
                }
                if let Ok(mut t) = TRACKING.lock() {
                    t.retain(|h| *h != hwnd);
                }
                return 0;
            }
            0x0200 => {
                // WM_MOUSEMOVE: Symbol-Ziehen, Hover-Titel oder gezogene Box.
                if icon_drag_move(hwnd) {
                    return 0;
                }
                let title_hover = if let Ok(mut g) = META.lock() {
                    if let Some((_, m)) = g.iter_mut().find(|(h, _)| *h == hwnd) {
                        let newly = !m.hovered;
                        m.hovered = true;
                        newly && m.title_mode == 1
                    } else {
                        false
                    }
                } else {
                    false
                };
                if title_hover {
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 1) };
                }
                let track = TRACKING
                    .lock()
                    .map(|mut t| {
                        if t.contains(&hwnd) {
                            false
                        } else {
                            t.push(hwnd);
                            true
                        }
                    })
                    .unwrap_or(false);
                if track {
                    let mut t = TrackMouse {
                        cb_size: std::mem::size_of::<TrackMouse>() as u32,
                        flags: 0x0002, // TME_LEAVE
                        hwnd,
                        hover_time: 0,
                    };
                    unsafe { TrackMouseEvent(&mut t) };
                }
                if wp & 0x0001 != 0 {
                    let drag = MOVE.lock().ok().and_then(|m| *m);
                    if let Some((h, ox, oy)) = drag {
                        if h == hwnd {
                            let mut p = Point { x: 0, y: 0 };
                            unsafe {
                                GetCursorPos(&mut p);
                                SetWindowPos(
                                    hwnd,
                                    0,
                                    p.x - ox,
                                    p.y - oy,
                                    0,
                                    0,
                                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | 0x0004,
                                );
                            }
                            return 0;
                        }
                    }
                }
            }
            0x0202 => {
                // WM_LBUTTONUP: Symbol-Umsortierung oder Box-Verschiebung.
                let icon = ICON_DRAG.lock().ok().and_then(|g| *g);
                if let Some(d) = icon {
                    if d.hwnd == hwnd {
                        if d.active {
                            let mut p = Point { x: 0, y: 0 };
                            unsafe { GetCursorPos(&mut p) };
                            let target_hwnd = zone_at_screen_except(p, d.zone);
                            let mut moved = false;
                            if let Some(th) = target_hwnd {
                                if let Some(target) = meta_of(th) {
                                    let mut cp = Point { x: 0, y: 0 };
                                    unsafe {
                                        GetCursorPos(&mut cp);
                                        ScreenToClient(th, &mut cp);
                                    }
                                    let mut trc = WRect { l: 0, t: 0, r: 0, b: 0 };
                                    unsafe { GetClientRect(th, &mut trc) };
                                    let to = slot_at(&target, cp.x, cp.y, trc.r)
                                        .unwrap_or(target.items.len());
                                    if let Ok(mut g) = ICON_TRANSFERS.lock() {
                                        g.push((d.zone, d.from, target.zone, to));
                                    }
                                    moved = true;
                                }
                            }
                            if !moved && d.target != d.from {
                                if let Ok(mut g) = ICON_MOVES.lock() {
                                    g.push((d.zone, d.from, d.target));
                                }
                            }
                        }
                        if let Ok(mut g) = ICON_DRAG.lock() {
                            *g = None;
                        }
                        crate::wake_ui();
                        unsafe {
                            ReleaseCapture();
                            InvalidateRect(hwnd, std::ptr::null(), 1);
                        }
                        return 0;
                    }
                }
                let drag = MOVE.lock().ok().and_then(|m| *m);
                if let Some((h, _, _)) = drag {
                    if h == hwnd {
                        let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
                        unsafe {
                            ReleaseCapture();
                            GetWindowRect(hwnd, &mut rc);
                        }
                        if let Some(meta) = meta_of(hwnd) {
                            if let Ok(mut g) = MOVES.lock() {
                                g.push((meta.zone, rc.l, rc.t));
                            }
                        }
                        if let Ok(mut m) = MOVE.lock() {
                            *m = None;
                        }
                        crate::wake_ui();
                        return 0;
                    }
                }
            }
            0x0233 => {
                // WM_DROPFILES: Dateien aus dem Explorer in die Box legen.
                let hdrop = wp as isize;
                let count = unsafe { DragQueryFileW(hdrop, 0xFFFF_FFFF, std::ptr::null_mut(), 0) };
                let mut paths = Vec::new();
                for i in 0..count {
                    let len = unsafe { DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0) };
                    if len == 0 {
                        continue;
                    }
                    let mut buf = vec![0u16; len as usize + 1];
                    let got = unsafe { DragQueryFileW(hdrop, i, buf.as_mut_ptr(), len + 1) };
                    if got > 0 {
                        paths.push(String::from_utf16_lossy(&buf[..got as usize]));
                    }
                }
                unsafe { DragFinish(hdrop) };
                if !paths.is_empty() {
                    if let Some(meta) = meta_of(hwnd) {
                        if let Ok(mut g) = DROPS.lock() {
                            g.push((meta.zone, paths));
                        }
                    }
                    crate::wake_ui();
                }
                return 0;
            }
            0x0205 => {
                // WM_RBUTTONUP: Menü für Symbol oder Box.
                let mut pt = Point { x: 0, y: 0 };
                let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
                unsafe {
                    GetCursorPos(&mut pt);
                    ScreenToClient(hwnd, &mut pt);
                    GetClientRect(hwnd, &mut rc);
                }
                if let Some(meta) = meta_of(hwnd) {
                    if let Some(index) = item_at(&meta, pt.x, pt.y, rc.r) {
                        if let Some(it) = meta.items.get(index) {
                            let menu = unsafe { CreatePopupMenu() };
                            if menu != 0 {
                                let open = wide("Öffnen");
                                let reveal = wide("Speicherort öffnen");
                                unsafe {
                                    AppendMenuW(menu, 0, 1, open.as_ptr());
                                    AppendMenuW(menu, 0, 2, reveal.as_ptr());
                                    let mut p = Point { x: 0, y: 0 };
                                    GetCursorPos(&mut p);
                                    SetForegroundWindow(hwnd);
                                    let cmd = TrackPopupMenu(
                                        menu,
                                        0x0002 | 0x0100, // TPM_RIGHTBUTTON | TPM_RETURNCMD
                                        p.x,
                                        p.y,
                                        0,
                                        hwnd,
                                        std::ptr::null(),
                                    );
                                    PostMessageW(hwnd, 0x0000, 0, 0); // WM_NULL
                                    DestroyMenu(menu);
                                    if cmd == 1 {
                                        open_item(&it.path);
                                    } else if cmd == 2 {
                                        let dir = std::path::Path::new(&it.path)
                                            .parent()
                                            .map(|p| p.to_string_lossy().to_string())
                                            .unwrap_or_else(|| it.path.clone());
                                        open_item(&dir);
                                    }
                                }
                            }
                        }
                        return 0;
                    }
                    // Box-Menü auf Titel oder leerer Fläche.
                    let menu = unsafe { CreatePopupMenu() };
                    if menu != 0 {
                        let collapse = wide(if meta.collapsed {
                            "Ausklappen"
                        } else {
                            "Einklappen"
                        });
                        let settings = wide("Einstellungen...");
                        let rename = wide("Umbenennen...");
                        let newbox = wide("Neue Box...");
                        let remove = wide("Diese Box entfernen");
                        let hide = wide("Alle Boxen ausblenden");
                        let sep = wide("");
                        unsafe {
                            AppendMenuW(menu, 0, 10, collapse.as_ptr());
                            AppendMenuW(menu, 0x0000_0800, 0, sep.as_ptr());
                            AppendMenuW(menu, 0, 11, settings.as_ptr());
                            AppendMenuW(menu, 0, 12, rename.as_ptr());
                            AppendMenuW(menu, 0, 13, newbox.as_ptr());
                            AppendMenuW(menu, 0x0000_0800, 0, sep.as_ptr());
                            AppendMenuW(menu, 0, 14, remove.as_ptr());
                            AppendMenuW(menu, 0, 15, hide.as_ptr());
                            let mut p = Point { x: 0, y: 0 };
                            GetCursorPos(&mut p);
                            SetForegroundWindow(hwnd);
                            let cmd = TrackPopupMenu(
                                menu,
                                0x0002 | 0x0100,
                                p.x,
                                p.y,
                                0,
                                hwnd,
                                std::ptr::null(),
                            );
                            PostMessageW(hwnd, 0x0000, 0, 0);
                            DestroyMenu(menu);
                            match cmd {
                                10 => queue_action(UiAction::ToggleCollapse(meta.zone)),
                                11 => queue_action(UiAction::Settings(meta.zone)),
                                12 => queue_action(UiAction::Rename(meta.zone)),
                                13 => queue_action(UiAction::NewBox),
                                14 => queue_action(UiAction::Delete(meta.zone)),
                                15 => queue_action(UiAction::HideBoxes),
                                _ => {}
                            }
                        }
                    }
                }
                return 0;
            }
            _ => {}
        }
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    fn ensure_class() {
        if REGISTERED.load(Ordering::Relaxed) {
            return;
        }
        let name = CLASS.get_or_init(|| wide("ZonenKind"));
        let wc = WndClass {
            style: 0x0008, // CS_DBLCLKS: nötig für WM_LBUTTONDBLCLK
            wndproc: zone_wndproc as *const () as usize,
            cls_extra: 0,
            wnd_extra: 0,
            instance: unsafe { GetModuleHandleW(std::ptr::null()) },
            icon: 0,
            cursor: 0,
            background: 0,
            menu: std::ptr::null(),
            name: name.as_ptr(),
        };
        // 0 heißt auch "Klasse gibt es schon" -- dann legt CreateWindowExW sie an.
        let _ = unsafe { RegisterClassW(&wc) };
        REGISTERED.store(true, Ordering::Relaxed);
    }

    fn desk_class(h: Hwnd) -> String {
        if h == 0 {
            return String::new();
        }
        let mut buf = [0u16; 64];
        let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), 64) };
        if n > 0 {
            String::from_utf16_lossy(&buf[..n as usize])
        } else {
            String::new()
        }
    }

    fn contains_class(h: Hwnd, target: &str, depth: i32) -> bool {
        if depth > 4 || h == 0 {
            return false;
        }
        let mut child = unsafe { GetWindow(h, 5) }; // GW_CHILD
        while child != 0 {
            if desk_class(child) == target {
                return true;
            }
            if contains_class(child, target, depth + 1) {
                return true;
            }
            child = unsafe { GetWindow(child, 2) }; // GW_HWNDNEXT
        }
        false
    }

    /// Nur der echte Desktop-Container ist Progman bzw. der WorkerW, der
    /// SHELLDLL_DefView enthält. Auf Windows 11 gibt es mehrere (auch
    /// versteckte) WorkerW-Fenster, die über normalen Fenstern liegen.
    fn is_desktop_container(h: Hwnd) -> bool {
        let cls = desk_class(h);
        if cls == "Progman" {
            return true;
        }
        if cls != "WorkerW" {
            return false;
        }
        contains_class(h, "SHELLDLL_DefView", 0)
    }

    fn desktop_top() -> Hwnd {
        // Fenster direkt über der Desktop-Ebene. So liegt die Ebene über den
        // Desktop-Symbolen, aber unter normalen Fenstern.
        let mut h = unsafe { GetTopWindow(0) };
        let mut prev: Hwnd = 0;
        while h != 0 {
            if is_desktop_container(h) {
                break;
            }
            prev = h;
            h = unsafe { GetWindow(h, 2) }; // GW_HWNDNEXT
        }
        if prev == 0 {
            // Kein normales Fenster über dem Desktop: dann ganz nach oben.
            // Sobald ein normales Fenster geöffnet wird, liegt es automatisch
            // darüber; die Ebene bleibt trotzdem über dem Desktop.
            0 // HWND_TOP
        } else {
            prev
        }
    }

    fn layer_above_box(l: Hwnd) -> bool {
        let mut h = unsafe { GetTopWindow(0) };
        let mut seen = false;
        while h != 0 {
            let mut buf = [0u16; 64];
            let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), 64) };
            let cls = if n > 0 {
                String::from_utf16_lossy(&buf[..n as usize])
            } else {
                String::new()
            };
            if h == l {
                seen = true;
            } else if seen && (cls == "ZonenKind" || cls == "WidgetKind") {
                return true;
            }
            if is_desktop_container(h) {
                break;
            }
            h = unsafe { GetWindow(h, 2) };
        }
        false
    }

    /// Falls das Loslassen über dem transparenten Desktop verloren ging,
    /// den Drag hier abschließen: Drop einreihen, Modus zurücksetzen und
    /// die Ebene neu zeichnen (entfernt auch den Ghost).
    unsafe fn layer_reset_mode_if_released(hwnd: Hwnd) {
        let mode = *LAYER_MODE.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(mode, LayerMode::Idle) {
            return;
        }
        let down = GetAsyncKeyState(0x01) < 0;
        if down {
            return;
        }
        if let LayerMode::Icon {
            from,
            index,
            active: true,
            multi,
            ..
        } = mode
        {
            queue_icon_drop(from, index, multi);
        }
        if let Ok(mut m) = LAYER_MODE.lock() {
            *m = LayerMode::Idle;
        }
        ReleaseCapture();
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }

    fn layer_rebottom(l: Hwnd) {
        unsafe { layer_reset_mode_if_released(l) };
        if !matches!(
            *LAYER_MODE.lock().unwrap_or_else(|e| e.into_inner()),
            LayerMode::Idle
        ) {
            return;
        }
        if l == 0 {
            return;
        }
        let mut h = unsafe { GetTopWindow(0) };
        let mut last_box: Hwnd = 0;
        while h != 0 {
            let mut buf = [0u16; 64];
            let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), 64) };
            let cls = if n > 0 {
                String::from_utf16_lossy(&buf[..n as usize])
            } else {
                String::new()
            };
            if cls == "ZonenKind" {
                last_box = h;
            }
            if is_desktop_container(h) {
                break;
            }
            h = unsafe { GetWindow(h, 2) };
        }
        let after = if last_box != 0 {
            last_box
        } else {
            desktop_top()
        };
        // GW_HWNDPREV (3): Fenster direkt über uns. Nur umordnen, wenn sich
        // die Z-Ordnung wirklich geändert hat (sonst flackert es).
        let above = unsafe { GetWindow(l, 3) };
        if after != l && above != after {
            unsafe {
                SetWindowPos(
                    l,
                    after,
                    0,
                    0,
                    0,
                    0,
                    0x0001 | 0x0002 | 0x0010 | 0x0100, // NOSIZE|NOMOVE|NOACTIVATE|NOCOPYBITS
                )
            };
        }
    }

    unsafe fn create_layer(scale: f32) -> Hwnd {
        let cls = wide("DeskLayer");
        let wc = WndClass {
            // CS_DBLCLKS: ohne dieses Flag liefert Windows nie WM_LBUTTONDBLCLK.
            style: 0x0008,
            wndproc: (layer_wndproc as unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize) as *const () as usize,
            cls_extra: 0,
            wnd_extra: 0,
            instance: GetModuleHandleW(std::ptr::null()),
            icon: 0,
            cursor: 0,
            background: 0,
            menu: std::ptr::null(),
            name: cls.as_ptr(),
        };
        let _ = RegisterClassW(&wc);
        let (vx, vy, vw, vh) = {
            // Gesamter virtueller Bildschirm (alle Monitore). Die transparenten
            // Bereiche sind klickdurchlässig, Taskleiste und Fenster liegen
            // ohnehin darüber.
            let x = GetSystemMetrics(76); // SM_XVIRTUALSCREEN
            let y = GetSystemMetrics(77);
            let w = GetSystemMetrics(78);
            let h = GetSystemMetrics(79);
            if w > 0 && h > 0 {
                (x, y, w, h)
            } else {
                (
                    0,
                    0,
                    GetSystemMetrics(0),
                    GetSystemMetrics(1),
                )
            }
        };
        if let Ok(mut o) = LAYER_ORIGIN.lock() {
            *o = (vx, vy);
        }
        let style = 0x14CF_0000u32; // OVERLAPPEDWINDOW|VISIBLE
        // WS_EX_LAYERED + Farbschlüssel: Alles außerhalb der Boxen ist
        // durchsichtig und klickdurchlässig. Die Windows-Symbole und das
        // Hintergrundbild bleiben die echten Desktop-Inhalte.
        let ex = 0x0800_0080u32 | 0x0008_0000u32; // NOACTIVATE|TOOLWINDOW|LAYERED
        let hwnd = CreateWindowExW(
            ex,
            cls.as_ptr(),
            wide("").as_ptr(),
            style,
            vx,
            vy,
            vw,
            vh,
            0,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null_mut(),
        );
        if hwnd != 0 {
            WALL_MODE.store(wallpaper_mode(), Ordering::Relaxed);
            SetLayeredWindowAttributes(hwnd, 0x00FF_00FF, 255, 1); // LWA_COLORKEY
            DragAcceptFiles(hwnd, 1);
            SetWindowPos(
                hwnd,
                desktop_top(),
                vx,
                vy,
                vw,
                vh,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | 0x0100, // + NOCOPYBITS
            );
            // Kurzer Takt: Drag-Freigabe erkennen und Uhr/Widgets aktualisieren.
            SetTimer(hwnd, 1, 200, std::ptr::null());
            if let Ok(mut s) = LAYER_SCALE.lock() {
                *s = scale;
            }
        }
        hwnd
    }

    pub fn ensure_layer(scale: f32) -> Hwnd {
        let cur = LAYER.load(Ordering::Relaxed);
        if cur != 0 && unsafe { IsWindow(cur) } != 0 {
            if let Ok(mut s) = LAYER_SCALE.lock() {
                *s = scale;
            }
            return cur;
        }
        // Nie auf den Ebenen-Thread warten: ein blockierender Warteschritt im
        // UI-Thread hat die App frieren lassen, wenn der Thread gerade beendet
        // wurde. Beim nächsten Frame ist das Fenster da (oder der Thread wird
        // neu gestartet, nachdem er sich sauber abgemeldet hat).
        if !LAYER_STARTED.swap(true, Ordering::SeqCst) {
            let s = scale;
            std::thread::spawn(move || unsafe { layer_thread(s) });
        }
        0
    }

    unsafe fn layer_thread(scale: f32) {
        let hwnd = create_layer(scale);
        if hwnd == 0 {
            LAYER_STARTED.store(false, Ordering::SeqCst);
            return;
        }
        LAYER.store(hwnd, Ordering::Relaxed);
        let mut msg = Msg {
            hwnd: 0,
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            pt: Point { x: 0, y: 0 },
        };
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        LAYER.store(0, Ordering::Relaxed);
        LAYER_STARTED.store(false, Ordering::SeqCst);
    }

    pub fn sync_layer(items: &[DeskItem], scale: f32) {
        let hwnd = ensure_layer(scale);
        if hwnd == 0 {
            return;
        }
        if layer_above_box(hwnd) {
            layer_rebottom(hwnd);
        }
        // Nur die Symbolliste setzen. Neu gezeichnet wird ausschließlich in
        // `sync_layer_model`, wenn sich das Modell wirklich geändert hat –
        // sonst entsteht eine Dauer-Schleife aus Invalidate/Paint.
        if let Ok(mut g) = LAYER_ITEMS.lock() {
            *g = items.to_vec();
        }
    }

    /// Vergleicht alle Felder, die die Darstellung einer Box beeinflussen.
    /// Fehlt hier ein Feld, ändert sich zwar der `LAYER_KEY`, aber die Box
    /// wird nicht neu gezeichnet -- sichtbar erst beim nächsten Hover.
    pub(crate) fn layer_box_visual_changed(old: &LayerBox, new: &LayerBox) -> bool {
        let items_changed = old.items.len() != new.items.len()
            || old.items.iter().zip(new.items.iter()).any(|(a, b)| {
                a.path != b.path || a.folder != b.folder || a.color != b.color
            });
        old.rect != new.rect
            || old.collapsed != new.collapsed
            || old.title != new.title
            || old.title_h != new.title_h
            || old.title_mode != new.title_mode
            || old.double_click != new.double_click
            || old.cell_h != new.cell_h
            || old.cols != new.cols
            || old.icon != new.icon
            || old.label_size != new.label_size
            || old.labels != new.labels
            || old.body != new.body
            || old.frame != new.frame
            || old.border != new.border
            || items_changed
    }

    pub fn sync_layer_model(
        boxes: &[LayerBox],
        items: &[DeskItem],
        widgets: &LayerWidgets,
        scale: f32,
        snap: (bool, i32),
    ) {
        let hwnd = ensure_layer(scale);
        if hwnd == 0 {
            return;
        }
        if let Ok(mut s) = LAYER_SNAP.lock() {
            *s = snap;
        }
        // Während eines Drags die lokale Darstellung nicht überschreiben.
        // (Ein hängender Modus wird vom Timer in layer_rebottom nach spätestens
        // einer Sekunde zurückgesetzt.)
        if !matches!(
            *LAYER_MODE.lock().unwrap_or_else(|e| e.into_inner()),
            LayerMode::Idle
        ) {
            return;
        }
        let mut key = format!("{scale}");
        for b in boxes {
            // Alle sichtbaren Eigenschaften in den Key aufnehmen, damit
            // Änderungen an Titelmodus, Beschriftungsgröße usw. sofort
            // neu gezeichnet werden (nicht erst beim nächsten Hover).
            key.push_str(&format!(
                "{}|{},{},{},{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{};",
                b.zone,
                b.rect.0,
                b.rect.1,
                b.rect.2,
                b.rect.3,
                b.title,
                b.collapsed,
                b.title_mode,
                b.title_h,
                b.cell_h,
                b.cols,
                b.icon,
                b.label_size,
                b.labels,
                b.body,
                b.frame,
                b.border,
                b.double_click
            ));
            for it in &b.items {
                key.push_str(&it.path);
                key.push('\u{2}');
                key.push_str(if it.folder { "1" } else { "0" });
                key.push('\u{2}');
                key.push_str(&format!("{}", it.color));
                key.push('\u{1}');
            }
        }
        for it in items {
            key.push_str(&it.path);
            key.push('\u{2}');
            key.push_str(if it.folder { "1" } else { "0" });
            key.push('\u{2}');
            key.push_str(&format!("{}", it.color));
            key.push('\u{1}');
        }
        key.push_str(&format!(
            "{}|{}|{}|{}|{}|{}|{}|{:?}|{}",
            widgets.clock,
            widgets.notes,
            widgets.pomodoro,
            widgets.calendar,
            widgets.notes_text,
            widgets.calendar_text,
            widgets.clock_format,
            widgets.pos,
            TRANSPARENCY.load(Ordering::Relaxed)
        ));
        let changed = match LAYER_KEY.lock() {
            Ok(mut k) => {
                if *k != key {
                    *k = key.clone();
                    true
                } else {
                    false
                }
            }
            Err(_) => true,
        };
        // Vor dem Überschreiben die Änderungen ermitteln, damit nur die
        // betroffenen Boxen neu gezeichnet werden (kein Vollbild-Flackern).
        let mut regions: Vec<WRect> = Vec::new();
        let mut full = false;
        if changed {
            let old_boxes = LAYER_BOXES.lock().map(|g| g.clone()).unwrap_or_default();
            if old_boxes.len() != boxes.len() {
                full = true;
            } else {
                let (vx, vy) = layer_origin();
                for (old, new) in old_boxes.iter().zip(boxes.iter()) {
                    if layer_box_visual_changed(old, new) {
                        let old_vh = box_visible_height(old);
                        let new_vh = box_visible_height(new);
                        let l = old.rect.0.min(new.rect.0) - vx - 2;
                        let t = old.rect.1.min(new.rect.1) - vy - 2;
                        let r = (old.rect.0 + old.rect.2).max(new.rect.0 + new.rect.2) - vx + 2;
                        let b = (old.rect.1 + old_vh).max(new.rect.1 + new_vh) - vy + 2;
                        regions.push(WRect { l, t, r, b });
                    }
                }
            }
            // Widgets ändern sich selten; dann die ganze Ebene neu zeichnen.
            let widgets_changed = LAYER_WIDGETS
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|w| {
                    w.clock != widgets.clock
                        || w.notes != widgets.notes
                        || w.pomodoro != widgets.pomodoro
                        || w.calendar != widgets.calendar
                        || w.notes_text != widgets.notes_text
                        || w.calendar_text != widgets.calendar_text
                        || w.clock_format != widgets.clock_format
                        || w.pos != widgets.pos
                }))
                .unwrap_or(true);
            if widgets_changed {
                full = true;
            }
            // Sicherheitsnetz: Ändert sich der Key, ohne dass eine
            // Box-Region erkannt wurde (z. B. nur die Skalierung), muss
            // trotzdem neu gezeichnet werden.
            if regions.is_empty() {
                full = true;
            }
        }
        if let Ok(mut g) = LAYER_BOXES.lock() {
            *g = boxes.to_vec();
        }
        if let Ok(mut g) = LAYER_ITEMS.lock() {
            *g = items.to_vec();
        }
        if let Ok(mut g) = LAYER_WIDGETS.lock() {
            *g = Some(widgets.clone());
        }
        if let Ok(mut s) = LAYER_SCALE.lock() {
            *s = scale;
        }
        if changed {
            if full {
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            } else {
                for rc in regions {
                    unsafe { InvalidateRect(hwnd, &rc, 0) };
                }
            }
        }
    }

    pub fn invalidate_layer() {
        let hwnd = LAYER.load(Ordering::Relaxed);
        if hwnd != 0 && unsafe { IsWindow(hwnd) } != 0 {
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
        }
    }

    pub fn destroy_layer() {
        let hwnd = LAYER.swap(0, Ordering::Relaxed);
        if hwnd != 0 && unsafe { IsWindow(hwnd) } != 0 {
            // Das Fenster gehört dem Ebenen-Thread: nur per Nachricht schließen.
            unsafe { PostMessageW(hwnd, 0x0010, 0, 0) };
        }
    }

    fn layer_box_rects() -> Vec<(i32, i32, i32, i32)> {
        let (vx, vy) = layer_origin();
        let mut v = Vec::new();
        if let Ok(g) = LAYER_BOXES.lock() {
            for b in g.iter() {
                v.push((
                    b.rect.0 - vx,
                    b.rect.1 - vy,
                    b.rect.0 + b.rect.2 - vx,
                    b.rect.1 + b.rect.3 - vy,
                ));
            }
        }
        v
    }

    fn layer_cells(count: usize, vw: i32, vh: i32, scale: f32) -> Vec<(i32, i32)> {
        let cell_w = (110.0 * scale) as i32;
        let cell_h = (120.0 * scale) as i32;
        let start = (20.0 * scale) as i32;
        let cols = ((vw - start) / cell_w).max(1);
        let rows = ((vh - start) / cell_h).max(1) + 3;
        let boxes = layer_box_rects();
        let mut out = Vec::new();
        'outer: for row in 0..rows {
            for col in 0..cols {
                let x = start + col * cell_w;
                let y = start + row * cell_h;
                let (r, t, rr, bb) = (x, y, x + cell_w, y + cell_h);
                if boxes
                    .iter()
                    .any(|(bl, bt, br, bb2)| r < *br && rr > *bl && t < *bb2 && bb > *bt)
                {
                    continue;
                }
                out.push((x, y));
                if out.len() >= count {
                    break 'outer;
                }
            }
        }
        out
    }

    fn layer_icon_at(x: i32, y: i32) -> Option<usize> {
        let items = LAYER_ITEMS.lock().ok()?.clone();
        let scale = LAYER_SCALE.lock().map(|g| *g).unwrap_or(1.0);
        let cell_w = (110.0 * scale) as i32;
        let cell_h = (120.0 * scale) as i32;
        let start = (20.0 * scale) as i32;
        if x < start || y < start {
            return None;
        }
        let vw = {
            let l = LAYER.load(Ordering::Relaxed);
            let mut lr = WRect { l: 0, t: 0, r: 0, b: 0 };
            if l != 0 {
                unsafe { GetClientRect(l, &mut lr) };
            }
            if lr.r > 0 {
                lr.r
            } else {
                unsafe { GetSystemMetrics(78) }
            }
        };
        let vh = {
            let l = LAYER.load(Ordering::Relaxed);
            let mut lr = WRect { l: 0, t: 0, r: 0, b: 0 };
            if l != 0 {
                unsafe { GetClientRect(l, &mut lr) };
            }
            if lr.b > 0 {
                lr.b
            } else {
                unsafe { GetSystemMetrics(79) }
            }
        };
        let col = (x - start) / cell_w;
        let row = (y - start) / cell_h;
        let cx = start + col * cell_w;
        let cy = start + row * cell_h;
        let cells = layer_cells(items.len(), vw, vh, scale);
        cells.iter().position(|(px, py)| *px == cx && *py == cy)
    }

    fn box_slot_at(p: Point) -> Option<(u64, usize)> {
        if let Ok(g) = META.lock() {
            for (h, m) in g.iter() {
                let mut r = WRect { l: 0, t: 0, r: 0, b: 0 };
                unsafe { GetWindowRect(*h, &mut r) };
                if p.x >= r.l && p.x < r.r && p.y >= r.t && p.y < r.b {
                    let mut cr = WRect { l: 0, t: 0, r: 0, b: 0 };
                    unsafe { GetClientRect(*h, &mut cr) };
                    let slot = slot_at(m, p.x - r.l, p.y - r.t, cr.r)
                        .unwrap_or(m.items.len());
                    return Some((m.zone, slot));
                }
            }
        }
        None
    }

    unsafe fn layer_body(hdc: Hdc, x: i32, y: i32, w: i32, h: i32, body: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let transparency = TRANSPARENCY.load(Ordering::Relaxed).min(90);
        let alpha = 255u8.saturating_sub(((transparency as u32) * 255 / 100) as u8);
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: w,
                height: -h,
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_ppm: 0,
                y_ppm: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0; 3],
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(0, &info, 0, &mut bits, 0, 0);
        if dib == 0 || bits.is_null() {
            return;
        }
        let br = body & 0xFF;
        let bg = (body >> 8) & 0xFF;
        let bb = (body >> 16) & 0xFF;
        let a = alpha as u32;
        let (pr, pg, pb) = (
            (br * a / 255) as u8,
            (bg * a / 255) as u8,
            (bb * a / 255) as u8,
        );
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        let mut i = 0usize;
        while i + 3 < px.len() {
            px[i] = pb;
            px[i + 1] = pg;
            px[i + 2] = pr;
            px[i + 3] = alpha;
            i += 4;
        }
        let mem = CreateCompatibleDC(0);
        let old = SelectObject(mem, dib);
        let saved = SaveDC(hdc);
        let rgn = CreateRoundRectRgn(x, y, x + w + 1, y + h + 1, 18, 18);
        if rgn != 0 {
            SelectClipRgn(hdc, rgn);
        }
        let blend = BlendFunction {
            blend_op: 0,
            blend_flags: 0,
            source_constant_alpha: 255,
            alpha_format: 1,
        };
        AlphaBlend(hdc, x, y, w, h, mem, 0, 0, w, h, blend);
        if saved != 0 {
            RestoreDC(hdc, saved);
        } else {
            SelectClipRgn(hdc, 0);
        }
        if rgn != 0 {
            DeleteObject(rgn);
        }
        SelectObject(mem, old);
        DeleteDC(mem);
        DeleteObject(dib);
    }

    /// Halbtransparenter, abgerundeter Bereich mit fester Alpha-Stufe.
    unsafe fn layer_alpha_rect(hdc: Hdc, x: i32, y: i32, w: i32, h: i32, color: u32, alpha: u8) {
        if w <= 0 || h <= 0 {
            return;
        }
        let br = (color & 0xFF) as u8;
        let bg = ((color >> 8) & 0xFF) as u8;
        let bb = ((color >> 16) & 0xFF) as u8;
        let (pr, pg, pb) = (
            (br as u32 * alpha as u32 / 255) as u8,
            (bg as u32 * alpha as u32 / 255) as u8,
            (bb as u32 * alpha as u32 / 255) as u8,
        );
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: w,
                height: -h,
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_ppm: 0,
                y_ppm: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0; 3],
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(0, &info, 0, &mut bits, 0, 0);
        if dib == 0 || bits.is_null() {
            return;
        }
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        let mut i = 0usize;
        while i + 3 < px.len() {
            px[i] = pb;
            px[i + 1] = pg;
            px[i + 2] = pr;
            px[i + 3] = alpha;
            i += 4;
        }
        let mem = CreateCompatibleDC(0);
        let old = SelectObject(mem, dib);
        // Bestehenden Clip (z. B. Boxbereich) erhalten. Vorher wurde er
        // gelöscht, wodurch Hover-Flächen und Labels aus der Box
        // herausgezeichnet werden konnten.
        let saved = SaveDC(hdc);
        let rgn = CreateRoundRectRgn(x, y, x + w + 1, y + h + 1, 10, 10);
        if rgn != 0 {
            SelectClipRgn(hdc, rgn);
        }
        let blend = BlendFunction {
            blend_op: 0,
            blend_flags: 0,
            source_constant_alpha: 255,
            alpha_format: 1,
        };
        AlphaBlend(hdc, x, y, w, h, mem, 0, 0, w, h, blend);
        if saved != 0 {
            RestoreDC(hdc, saved);
        } else {
            SelectClipRgn(hdc, 0);
        }
        if rgn != 0 {
            DeleteObject(rgn);
        }
        SelectObject(mem, old);
        DeleteDC(mem);
        DeleteObject(dib);
    }

    /// `0x00RRGGBB` heller/dunkler mischen. Wird für die Ordnerfarbe
    /// gebraucht, damit Tab und Korpus nicht wie eine flache Fläche wirken.
    fn shade_rgb(rgb: u32, factor: f32) -> u32 {
        let scale = |v: u32| ((v as f32 * factor).round().clamp(0.0, 255.0)) as u32;
        (scale((rgb >> 16) & 0xFF) << 16)
            | (scale((rgb >> 8) & 0xFF) << 8)
            | scale(rgb & 0xFF)
    }

    /// Zeichnet ein Ordnersymbol in der gewählten Farbe. Nur für Ordner mit
    /// eigener Farbe; alle anderen bekommen weiterhin das Shell-Symbol.
    unsafe fn draw_colored_folder(hdc: Hdc, x: i32, y: i32, size: i32, rgb: u32) {
        let s = size.max(12);
        let light = CreateSolidBrush(colour_ref(shade_rgb(rgb, 1.22)));
        let base = CreateSolidBrush(colour_ref(rgb));
        let edge = CreatePen(0, (s / 28).max(1), colour_ref(shade_rgb(rgb, 0.66)));
        let old_brush = SelectObject(hdc, light);
        let old_pen = SelectObject(hdc, edge);
        // Hinterer Tab, leicht heller als der Korpus.
        RoundRect(
            hdc,
            x + s / 10,
            y + s / 5,
            x + s / 2,
            y + s / 2,
            s / 4,
            s / 5,
        );
        SelectObject(hdc, base);
        // Korpus mit abgerundeten Ecken.
        RoundRect(
            hdc,
            x + s / 24,
            y + s / 3,
            x + s - s / 24,
            y + s - s / 8,
            s / 5,
            s / 5,
        );
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(light);
        DeleteObject(base);
        DeleteObject(edge);
    }

    unsafe fn draw_layer_box(hdc: Hdc, b: &LayerBox, _scale: f32) {
        let (x, y, w, h) = b.rect;
        let vh = box_visible_height(b);
        layer_bg_region(hdc, x, y, w, vh);
        layer_body(hdc, x, y, w, vh, b.body);
        if b.border > 0 {
            let brush = CreateSolidBrush(colour_ref(if b.frame == 0 { 0x5C8CD6 } else { b.frame }));
            let rc = WRect { l: x, t: y, r: x + w, b: y + vh };
            FrameRect(hdc, &rc, brush);
            DeleteObject(brush);
        }
        SetBkMode(hdc, 1);
        SetTextColor(hdc, colour_ref(0xFFFFFF));
        let title_h = b.title_h;
        // Beim Hover-Titel ein dunkles, halbtransparentes Band hinter den
        // Titel legen, damit er über den Symbolen lesbar bleibt.
        if b.title_mode == 1 && !b.collapsed && title_visible(b) {
            layer_alpha_rect(hdc, x, y, w, title_h.max(26), 0x000000, 120);
        }
        if title_h > 0 && !b.title.is_empty() && title_visible(b) {
            let face = wide("Segoe UI");
            let font = CreateFontW(
                -((title_h as f32 * 0.52).max(12.0)) as i32,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                face.as_ptr(),
            );
            let old = SelectObject(hdc, font);
            let t: Vec<u16> = b.title.encode_utf16().collect();
            let mut tr = WRect {
                l: x + 10,
                t: y,
                r: x + w - 40,
                b: y + title_h,
            };
            DrawTextW(
                hdc,
                t.as_ptr(),
                t.len() as i32,
                &mut tr,
                0x0000_0001 | 0x0000_0004 | 0x0000_0020 | 0x0000_8000 | 0x0000_0800,
            );
            // Einklapp-Pfeil: runder Button mit weichem Chevron (GDI+,
            // kantengeglättet). Eingeklappt zeigt er nach rechts, ausgeklappt
            // nach unten – wie in gängigen Baum-/Akkordeon-Ansichten.
            let btn_w = ((title_h as f32) * 0.9).max(28.0) as i32;
            let btn_h = ((title_h as f32) * 0.7).max(22.0) as i32;
            let bx = x + w - btn_w - 8;
            let by = y + (title_h - btn_h) / 2;
            let cx = bx + btn_w / 2;
            let cy = by + btn_h / 2;
            let hover = {
                let (vx, vy) = layer_origin();
                let mut p = Point { x: 0, y: 0 };
                unsafe { GetCursorPos(&mut p) };
                layer_chevron_hit(b, p.x - vx, p.y - vy)
            };
            // GDI+ zeichnet in Gerätekoordinaten; den GDI-Viewport kurz
            // zurücksetzen und danach wiederherstellen.
            let (vx0, vy0) = layer_origin();
            SetViewportOrgEx(hdc, 0, 0, std::ptr::null_mut());
            let mut gg: usize = 0;
            if GdipCreateFromHDC(hdc, &mut gg) == 0 {
                GdipSetSmoothingMode(gg, 4); // AntiAlias
                let d = (btn_h as f32 * 0.82).max(20.0) as i32;
                let mut brush: usize = 0;
                let bg = if hover { 0x66FF_FFFF } else { 0x2EFF_FFFF };
                if GdipCreateSolidFill(bg, &mut brush) == 0 {
                    GdipFillEllipseI(gg, brush, cx - d / 2, cy - d / 2, d, d);
                    GdipDeleteBrush(brush);
                }
                let mut pen: usize = 0;
                let pw = ((title_h as f32) * 0.055).max(1.8);
                if GdipCreatePen1(0xFFFF_FFFF, pw, 2, &mut pen) == 0 {
                    let ch = ((d as f32) * 0.34).max(6.0) as i32;
                    let pts = if b.collapsed {
                        [
                            Point { x: cx - ch / 3, y: cy - ch / 2 },
                            Point { x: cx + ch / 3, y: cy },
                            Point { x: cx - ch / 3, y: cy + ch / 2 },
                        ]
                    } else {
                        [
                            Point { x: cx - ch / 2, y: cy - ch / 3 },
                            Point { x: cx, y: cy + ch / 3 },
                            Point { x: cx + ch / 2, y: cy - ch / 3 },
                        ]
                    };
                    GdipDrawLinesI(gg, pen, pts.as_ptr(), 3);
                    GdipDeletePen(pen);
                }
                GdipDeleteGraphics(gg);
            }
            SetViewportOrgEx(hdc, -vx0, -vy0, std::ptr::null_mut());
            SelectObject(hdc, old);
            DeleteObject(font);
        }
        if b.collapsed {
            return;
        }
        // Alles, was zu den Symbolen/Beschriftungen gehört, auf die sichtbare
        // Boxfläche begrenzen. Sonst können bei manuell verkleinerten Boxen
        // Beschriftungen außerhalb der Box auf dem Desktop stehen bleiben.
        let saved_clip = SaveDC(hdc);
        IntersectClipRect(hdc, x, y, x + w, y + vh);
        let pad = 10;
        let cols = b.cols.max(1);
        let cell_w = ((w - 2 * pad) / cols).max(1);
        let cell_h = b.cell_h.max(1);
        let icon = b.icon.max(8);
        let items_top = box_items_top(b);
        let scroll = box_scroll(b);
        let hover_item = LAYER_HOVER_ITEM.lock().ok().and_then(|g| *g);
        // Eigene, skalierte Schrift für die Beschriftungen. Vorher wurde die
        // kleine GDI-Standardschrift benutzt, dadurch waren die Labels winzig.
        let label_face = wide("Segoe UI");
        let label_font = CreateFontW(
            -(b.label_size.max(10)),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            label_face.as_ptr(),
        );
        let old_label_font = SelectObject(hdc, label_font);
        for (i, it) in b.items.iter().enumerate() {
            let col = (i as i32) % cols;
            let row = (i as i32) / cols;
            let cx = x + pad + col * cell_w;
            let cy = y + items_top + row * cell_h - scroll;
            if cy + cell_h <= y + items_top {
                continue;
            }
            if cy + icon > y + h {
                break;
            }
            let hov = hover_item == Some((b.zone, i)) && !b.collapsed;
            if hov {
                // Hover wie bei den Desktop-Symbolen: dezente helle Fläche.
                layer_alpha_rect(hdc, cx, cy, cell_w - 1, cell_h - 1, 0xFFFFFF, 46);
            }
            let mut icon_drawn = false;
            if it.folder && it.color != 0 {
                draw_colored_folder(hdc, cx + (cell_w - icon) / 2, cy, icon, it.color);
                icon_drawn = true;
            }
            if !icon_drawn {
                let ic = icon_cached(&it.path);
                if ic != 0 {
                    DrawIconEx(
                        hdc,
                        cx + (cell_w - icon) / 2,
                        cy,
                        ic,
                        icon,
                        icon,
                        0,
                        0,
                        3,
                    );
                }
            }
            let mut tr = WRect {
                l: cx + 2,
                t: cy + icon + 2,
                r: cx + cell_w - 2,
                b: cy + cell_h,
            };
            if b.labels {
                let text: Vec<u16> = it.name.encode_utf16().collect();
                SetTextColor(hdc, colour_ref(0xFFFFFF));
                DrawTextW(
                    hdc,
                    text.as_ptr(),
                    text.len() as i32,
                    &mut tr,
                    // Zentriert, Umbruch, Wort-Ellipse: lange Namen werden
                    // sauber mit "..." abgeschnitten statt hart abgeschnitten.
                    0x0000_0001 | 0x0000_0010 | 0x0004_0000 | 0x0000_0800,
                );
            }
            if selection_contains(b.zone, i) {
                let brush = CreateSolidBrush(colour_ref(0xFFFFFF));
                let rc = WRect {
                    l: cx,
                    t: cy,
                    r: cx + cell_w - 1,
                    b: cy + cell_h - 1,
                };
                FrameRect(hdc, &rc, brush);
                DeleteObject(brush);
            }
        }
        SelectObject(hdc, old_label_font);
        DeleteObject(label_font);
        if b.items.is_empty() {
            let hint = "Ziehen Sie Datei- oder Ordnersymbole, um sie in die Box einzufügen.";
            let t: Vec<u16> = hint.encode_utf16().collect();
            let mut tr = WRect {
                l: x + 24,
                t: y + title_h + 20,
                r: x + w - 24,
                b: y + h - 16,
            };
            SetTextColor(hdc, colour_ref(0xC8C8C8));
            DrawTextW(
                hdc,
                t.as_ptr(),
                t.len() as i32,
                &mut tr,
                0x0000_0001 | 0x0000_0010 | 0x0000_0800,
            );
        }
        // Sichtbare Scrollbar, wenn der Inhalt nicht in die Box passt.
        let content = box_content_height(b);
        let max_scroll = (content - vh).max(0);
        if max_scroll > 0 && !b.collapsed {
            let track_l = x + w - 7;
            let track_w = 4;
            let track_t = y + items_top;
            let track_b = (y + vh - 6).max(track_t + 1);
            let track_h = track_b - track_t;
            layer_alpha_rect(hdc, track_l, track_t, track_w, track_h, 0x000000, 60);
            let thumb_h = ((track_h as f32) * (vh as f32 / content as f32))
                .max(24.0) as i32;
            let thumb_h = thumb_h.min(track_h);
            let range = (track_h - thumb_h).max(0);
            let thumb_t = track_t
                + if max_scroll > 0 {
                    (scroll as f32 / max_scroll as f32 * range as f32) as i32
                } else {
                    0
                };
            layer_alpha_rect(hdc, track_l, thumb_t, track_w, thumb_h, 0xFFFFFF, 150);
        }
        RestoreDC(hdc, saved_clip);
    }

    fn layer_widget_at(x: i32, y: i32) -> Option<(u8, i32, i32, i32, i32)> {
        for (kind, wx, wy, ww, wh) in layer_widget_rects(layer_scale()) {
            if x >= wx && x < wx + ww && y >= wy && y < wy + wh {
                return Some((kind, wx, wy, ww, wh));
            }
        }
        None
    }

    pub fn widget_rects(scale: f32) -> Vec<(u8, i32, i32, i32, i32)> {
        layer_widget_rects(scale)
    }

    fn layer_widget_rects(scale: f32) -> Vec<(u8, i32, i32, i32, i32)> {
        let mut work = WRect { l: 0, t: 0, r: 0, b: 0 };
        let ok = unsafe {
            SystemParametersInfoW(
                0x0030,
                0,
                &mut work as *mut WRect as *mut c_void,
                0,
            )
        } != 0;
        if !ok {
            work = WRect {
                l: 0,
                t: 0,
                r: 1920,
                b: 1080,
            };
        }
        let s = scale.max(0.5);
        let mut out: Vec<(u8, i32, i32, i32, i32)> = Vec::new();
        let mut y = work.t + (20.0 * s) as i32;
        let default_x = work.r - (280.0 * s) as i32 - (20.0 * s) as i32;
        let gap = (12.0 * s) as i32;
        let step = (16.0 * s).max(8.0) as i32;
        let boxes: Vec<(i32, i32, i32, i32)> = LAYER_BOXES
            .lock()
            .map(|g| g.iter().map(|b| b.rect).collect())
            .unwrap_or_default();
        if let Some(wg) = LAYER_WIDGETS.lock().ok().and_then(|g| g.clone()) {
            let place = |kind: u8,
                             enabled: bool,
                             w: i32,
                             h: i32,
                             out: &mut Vec<(u8, i32, i32, i32, i32)>,
                             y: &mut i32| {
                if !enabled {
                    return;
                }
                let (px, py) = wg.pos[(kind as usize).min(3)];
                let (dx, dy) = (default_x, *y);
                let mut x = if px > 0 { px } else { dx };
                let mut yy = if py > 0 { py } else { dy };
                x = x.clamp(work.l, (work.r - w).max(work.l));
                yy = yy.clamp(work.t, (work.b - h).max(work.t));
                let collides = |x: i32, yy: i32, out: &[(u8, i32, i32, i32, i32)]| {
                    let r = (x, yy, w, h);
                    boxes.iter().any(|b| layer_rects_overlap(r, *b))
                        || out
                            .iter()
                            .any(|(_, ox, oy, ow, oh)| layer_rects_overlap(r, (*ox, *oy, *ow, *oh)))
                };
                if collides(x, yy, out) {
                    // Freie Stelle suchen, damit ein Widget nicht auf einer
                    // Box oder einem anderen Widget landet.
                    let mut found = None;
                    let mut sy = work.t + gap;
                    while sy + h <= work.b - gap {
                        let mut sx = work.l + gap;
                        while sx + w <= work.r - gap {
                            if !collides(sx, sy, out) {
                                found = Some((sx, sy));
                                break;
                            }
                            sx += step;
                        }
                        if found.is_some() {
                            break;
                        }
                        sy += step;
                    }
                    if let Some((fx, fy)) = found {
                        x = fx;
                        yy = fy;
                    }
                }
                out.push((kind, x, yy, w, h));
                *y = yy + h + gap;
            };
            place(0, wg.clock, (280.0 * s) as i32, (140.0 * s) as i32, &mut out, &mut y);
            place(1, wg.notes, (280.0 * s) as i32, (240.0 * s) as i32, &mut out, &mut y);
            place(2, wg.pomodoro, (250.0 * s) as i32, (250.0 * s) as i32, &mut out, &mut y);
            place(3, wg.calendar, (300.0 * s) as i32, (170.0 * s) as i32, &mut out, &mut y);
        }
        out
    }

    unsafe fn draw_layer_widgets(hdc: Hdc, scale: f32) {
        let wg = match LAYER_WIDGETS.lock().ok().and_then(|g| g.clone()) {
            Some(w) => w,
            None => return,
        };
        let rects = layer_widget_rects(scale);
        let face = wide("Segoe UI");
        SetBkMode(hdc, 1);
        for (kind, x, y, w, h) in rects {
            layer_bg_region(hdc, x, y, w, h);
            layer_body(hdc, x, y, w, h, 0x2B2B2B);
            SetTextColor(hdc, colour_ref(0xFFFFFF));
            match kind {
                0 => {
                    let mut t = SystemTime {
                        year: 0, month: 0, day_of_week: 0, day: 0,
                        hour: 0, minute: 0, second: 0, milliseconds: 0,
                    };
                    GetLocalTime(&mut t);
                    // Alle Maße folgen der Widget-Größe, damit die Uhr bei
                    // jeder DPI-Skalierung denselben Rand und dieselbe
                    // Innenabstands-Logik hat. Das Datum bekommt eine eigene,
                    // kleinere Schrift und liegt immer innerhalb der Füllung.
                    let pad = (w as f32 * 0.06).max(10.0) as i32;
                    let title_px = (h as f32 * 0.11).max(12.0);
                    let f = CreateFontW(
                        -(title_px as i32), 0,0,0,600,0,0,0,0,0,0,0,0, face.as_ptr(),
                    );
                    let old = SelectObject(hdc, f);
                    text_out(hdc, x + pad, y + (h as f32 * 0.05) as i32, "Uhr");
                    let time_px = (h as f32 * 0.34).max(22.0);
                    let big = CreateFontW(
                        -(time_px as i32), 0,0,0,600,0,0,0,0,0,0,0,0, face.as_ptr(),
                    );
                    let old_big = SelectObject(hdc, big);
                    text_out(
                        hdc,
                        x + pad,
                        y + (h as f32 * 0.27) as i32,
                        &format!("{:02}:{:02}", t.hour, t.minute),
                    );
                    SelectObject(hdc, old_big);
                    DeleteObject(big);
                    let date_px = (h as f32 * 0.08).max(10.0);
                    let date_font = CreateFontW(
                        -(date_px as i32), 0,0,0,400,0,0,0,0,0,0,0,0, face.as_ptr(),
                    );
                    let old_date = SelectObject(hdc, date_font);
                    SetTextColor(hdc, colour_ref(0xC8C8C8));
                    let date_y = y + h - date_px as i32 - (h as f32 * 0.05) as i32;
                    let date = match wg.clock_format {
                        1 => format!("{:04}-{:02}-{:02}", t.year, t.month, t.day),
                        2 => format!("{:02}.{:02}.", t.day, t.month),
                        _ => format!("{:02}.{:02}.{}", t.day, t.month, t.year),
                    };
                    text_out(hdc, x + pad, date_y, &date);
                    SelectObject(hdc, old_date);
                    DeleteObject(date_font);
                    SelectObject(hdc, old);
                    DeleteObject(f);
                }
                1 => {
                    text_out(hdc, x + 18, y + 12, "iNotes");
                    let mut tr = WRect { l: x + 18, t: y + 40, r: x + w - 18, b: y + h - 16 };
                    let text: Vec<u16> = if wg.notes_text.trim().is_empty() {
                        "Noch keine Notiz. Im Bereich Widgets schreiben.".encode_utf16().collect()
                    } else {
                        wg.notes_text.encode_utf16().collect()
                    };
                    SetTextColor(hdc, colour_ref(0xE0E0E0));
                    DrawTextW(hdc, text.as_ptr(), text.len() as i32, &mut tr, 0x0000_0010 | 0x0000_0800);
                }
                2 => {
                    let (mut rem, _running, focus) = *LAYER_POMO.lock().unwrap_or_else(|e| e.into_inner());
                    if rem < 0 { rem = 0; }
                    text_out(hdc, x + 18, y + 12, "iPomodoro");
                    let big = CreateFontW(
                        -((h as f32 * 0.36).max(24.0)) as i32, 0,0,0,600,0,0,0,0,0,0,0,0, face.as_ptr(),
                    );
                    let old = SelectObject(hdc, big);
                    text_out(hdc, x + 18, y + (h as f32 * 0.30) as i32, &format!("{:02}:{:02}", rem / 60, rem % 60));
                    SelectObject(hdc, old);
                    DeleteObject(big);
                    SetTextColor(hdc, colour_ref(0xC8C8C8));
                    text_out(hdc, x + 20, y + h - 52, if focus { "Fokus" } else { "Pause" });
                    text_out(hdc, x + 20, y + h - 30, "Klick: Start/Pause  ·  Rechtsklick: Reset");
                }
                3 => {
                    text_out(hdc, x + 18, y + 12, "Termin");
                    let mut tr = WRect { l: x + 18, t: y + 42, r: x + w - 18, b: y + h - 14 };
                    let text: Vec<u16> = if wg.calendar_text.trim().is_empty() {
                        "Keine ICS-Datei gewählt (Einstellungen > Widgets)."
                            .encode_utf16()
                            .collect()
                    } else {
                        wg.calendar_text.encode_utf16().collect()
                    };
                    SetTextColor(hdc, colour_ref(0xE0E0E0));
                    DrawTextW(hdc, text.as_ptr(), text.len() as i32, &mut tr, 0x0000_0010 | 0x0000_0800);
                }
                _ => {}
            }
        }
    }
    /// Wandbild einmal in eine Bitmap rastern. Danach genügt ein BitBlt,
    /// statt bei jedem Zeichnen das große Bild neu zu skalieren.
    #[derive(Clone, Copy)]
    struct BgCache {
        rect: WRect,
        dc: Hdc,
        bmp: isize,
        gen: usize,
        mode: u32,
    }

    static LAYER_BG: Mutex<Vec<BgCache>> = Mutex::new(Vec::new());

    /// 1 Kacheln, 2 zentriert, 3 gestreckt, 4 eingepasst, 5 füllend, 6 gespannt.
    static WALL_MODE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(5);

    fn reg_str(name: &str) -> String {
        #[link(name = "advapi32")]
        extern "system" {
            fn RegGetValueW(
                hkey: isize,
                sub: *const u16,
                name: *const u16,
                flags: u32,
                ty: *mut u32,
                data: *mut c_void,
                len: *mut u32,
            ) -> i32;
        }
        let sub = wide("Control Panel\\Desktop");
        let nm = wide(name);
        let mut buf = [0u16; 32];
        let mut len = (buf.len() * 2) as u32;
        let mut ty = 0u32;
        let rc = unsafe {
            RegGetValueW(
                0x8000_0001u32 as isize,
                sub.as_ptr(),
                nm.as_ptr(),
                0x0000_0002, // RRF_RT_REG_SZ
                &mut ty,
                buf.as_mut_ptr() as *mut c_void,
                &mut len,
            )
        };
        if rc == 0 {
            let n = (len as usize / 2).saturating_sub(1).min(buf.len());
            String::from_utf16_lossy(&buf[..n])
        } else {
            String::new()
        }
    }

    pub fn wallpaper_mode() -> u32 {
        if reg_str("TileWallpaper") == "1" {
            return 1;
        }
        match reg_str("WallpaperStyle").as_str() {
            "0" => 2,
            "2" => 3,
            "6" => 4,
            "22" => 6,
            _ => 5,
        }
    }

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: WRect,
        rc_work: WRect,
        flags: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromPoint(p: Point, flags: u32) -> isize;
        fn GetMonitorInfoW(h: isize, mi: *mut MonitorInfo) -> i32;
    }

    unsafe fn monitor_rect(x: i32, y: i32, mode: u32) -> WRect {
        if mode == 6 {
            let vx = GetSystemMetrics(76);
            let vy = GetSystemMetrics(77);
            return WRect {
                l: vx,
                t: vy,
                r: vx + GetSystemMetrics(78),
                b: vy + GetSystemMetrics(79),
            };
        }
        let h = unsafe { MonitorFromPoint(Point { x, y }, 2) }; // NEAREST
        let mut mi = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: WRect {
                l: 0,
                t: 0,
                r: 0,
                b: 0,
            },
            rc_work: WRect {
                l: 0,
                t: 0,
                r: 0,
                b: 0,
            },
            flags: 0,
        };
        if h != 0 && unsafe { GetMonitorInfoW(h, &mut mi) } != 0 {
            mi.rc_monitor
        } else {
            WRect {
                l: 0,
                t: 0,
                r: GetSystemMetrics(0),
                b: GetSystemMetrics(1),
            }
        }
    }

    unsafe fn build_bg(rect: WRect, mode: u32, gen: usize) -> Option<BgCache> {
        let w = rect.r - rect.l;
        let h = rect.b - rect.t;
        if w <= 0 || h <= 0 {
            return None;
        }
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: w,
                height: -h,
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_ppm: 0,
                y_ppm: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0; 3],
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(0, &info, 0, &mut bits, 0, 0);
        let dc = CreateCompatibleDC(0);
        if dc == 0 || bmp == 0 || bits.is_null() {
            if dc != 0 {
                DeleteDC(dc);
            }
            if bmp != 0 {
                DeleteObject(bmp);
            }
            return None;
        }
        let old = SelectObject(dc, bmp);
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        px.fill(0);
        let mut ok = false;
        if let Some((image, iw, ih)) = wallpaper() {
            let iw = iw as i32;
            let ih = ih as i32;
            let mut gp = 0usize;
            if GdipCreateFromHDC(dc, &mut gp) == 0 {
                GdipSetInterpolationMode(gp, 7);
                match mode {
                    1 => {
                        // Kacheln (begrenzt, damit ein riesiges Bild nicht ewig malt).
                        let mut yy = 0;
                        let mut n = 0;
                        while yy < h && n < 400 {
                            let mut xx = 0;
                            while xx < w && n < 400 {
                                GdipDrawImageRectI(gp, image, xx, yy, iw, ih);
                                xx += iw;
                                n += 1;
                            }
                            yy += ih;
                        }
                        ok = true;
                    }
                    2 => {
                        ok = GdipDrawImageRectI(gp, image, (w - iw) / 2, (h - ih) / 2, iw, ih) == 0;
                    }
                    3 => {
                        ok = GdipDrawImageRectI(gp, image, 0, 0, w, h) == 0;
                    }
                    4 | 5 => {
                        let s = if mode == 4 {
                            (w as f32 / iw as f32).min(h as f32 / ih as f32)
                        } else {
                            (w as f32 / iw as f32).max(h as f32 / ih as f32)
                        };
                        let dw = (iw as f32 * s) as i32;
                        let dh = (ih as f32 * s) as i32;
                        ok = GdipDrawImageRectI(gp, image, (w - dw) / 2, (h - dh) / 2, dw, dh) == 0;
                    }
                    _ => {}
                }
                GdipDeleteGraphics(gp);
            }
        }
        if !ok {
            let brush = CreateSolidBrush(GetSysColor(1));
            let rc = WRect { l: 0, t: 0, r: w, b: h };
            FillRect(dc, &rc, brush);
            DeleteObject(brush);
        }
        // Die Bitmap bleibt im MemDC ausgewählt (sonst kopiert BitBlt Müll).
        let _ = old;
        Some(BgCache {
            rect,
            dc,
            bmp,
            gen,
            mode,
        })
    }

    pub fn clear_bg_cache() {
        if let Ok(mut g) = LAYER_BG.lock() {
            for c in g.drain(..) {
                unsafe {
                    DeleteDC(c.dc);
                    DeleteObject(c.bmp);
                }
            }
        }
    }

    /// Kopiert den Wandbild-Ausschnitt des Monitors, auf dem die Karte liegt.
    unsafe fn layer_bg_region(hdc: Hdc, x: i32, y: i32, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let mode = WALL_MODE.load(Ordering::Relaxed);
        let gen = wallpaper().map(|(i, _, _)| i).unwrap_or(0);
        let rect = monitor_rect(x + w / 2, y + h / 2, mode);
        let mut g = match LAYER_BG.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        // Bei neuem Bild oder Modus alles neu aufbauen.
        if g.iter().any(|c| c.gen != gen || c.mode != mode) {
            for c in g.drain(..) {
                DeleteDC(c.dc);
                DeleteObject(c.bmp);
            }
        }
        let mut idx = g.iter().position(|c| {
            c.rect.l == rect.l && c.rect.t == rect.t && c.rect.r == rect.r && c.rect.b == rect.b
        });
        if idx.is_none() {
            if let Some(nc) = build_bg(rect, mode, gen) {
                g.push(nc);
                idx = Some(g.len() - 1);
            }
        }
        if let Some(i) = idx {
            let dc = g[i].dc;
            BitBlt(hdc, x, y, w, h, dc, x - rect.l, y - rect.t, 0x00CC_0020);
        }
    }
    /// Zeichnet die freien Desktop-Symbole (nicht in Boxen) im Raster der
    /// Ebene. Die echten Windows-Symbole sind dabei ausgeblendet.
    unsafe fn draw_layer_desk_items(hdc: Hdc, scale: f32) {
        let items = LAYER_ITEMS.lock().map(|g| g.clone()).unwrap_or_default();
        if items.is_empty() {
            return;
        }
        let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
        let l = LAYER.load(Ordering::Relaxed);
        if l == 0 {
            return;
        }
        GetClientRect(l, &mut rc);
        if rc.r <= 0 || rc.b <= 0 {
            return;
        }
        let cells = layer_cells(items.len(), rc.r, rc.b, scale);
        let cell_w = (110.0 * scale) as i32;
        let cell_h = (120.0 * scale) as i32;
        let icon = ((44.0 * scale) as i32).max(16);
        let hover = LAYER_HOVER_DESK.lock().ok().and_then(|g| *g);
        for (i, it) in items.iter().enumerate() {
            let (cx, cy) = match cells.get(i) {
                Some(c) => *c,
                None => break,
            };
            if hover == Some(i) {
                layer_alpha_rect(hdc, cx, cy, cell_w - 1, cell_h - 1, 0xFFFFFF, 46);
            }
            let ic = icon_cached(&it.path);
            if ic != 0 {
                DrawIconEx(
                    hdc,
                    cx + (cell_w - icon) / 2,
                    cy,
                    ic,
                    icon,
                    icon,
                    0,
                    0,
                    3,
                );
            }
            let mut tr = WRect {
                l: cx + 2,
                t: cy + icon + 2,
                r: cx + cell_w - 2,
                b: cy + cell_h,
            };
            let text: Vec<u16> = it.name.encode_utf16().collect();
            SetBkMode(hdc, 1);
            SetTextColor(hdc, colour_ref(0xFFFFFF));
            DrawTextW(
                hdc,
                text.as_ptr(),
                text.len() as i32,
                &mut tr,
                0x0000_0001 | 0x0000_0010 | 0x0000_8000 | 0x0000_0800,
            );
        }
    }

    /// Zeigt beim Ziehen eines Symbols ein Ghost unter dem Mauszeiger und
    /// markiert die Zielzelle. Ohne diese Rückmeldung wirkt Drag-and-Drop,
    /// als passiere nichts.
    unsafe fn draw_layer_drag_ghost(hdc: Hdc, scale: f32) {
        let mode = LAYER_MODE
            .lock()
            .map(|g| *g)
            .unwrap_or(LayerMode::Idle);
        let (from, index, target_box, target_slot) = match mode {
            LayerMode::Icon {
                from,
                index,
                active: true,
                target_box,
                target_slot,
                ..
            } => (from, index, target_box, target_slot),
            _ => return,
        };
        let (name, path, icon_size, folder, color) = if let Some(z) = from {
            let g = match LAYER_BOXES.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let b = match g.iter().find(|b| b.zone == z) {
                Some(b) => b,
                None => return,
            };
            let it = match b.items.get(index) {
                Some(it) => it,
                None => return,
            };
            (
                it.name.clone(),
                it.path.clone(),
                b.icon.max(16),
                it.folder,
                it.color,
            )
        } else {
            let g = match LAYER_ITEMS.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let it = match g.get(index) {
                Some(it) => it,
                None => return,
            };
            (
                it.name.clone(),
                it.path.clone(),
                ((44.0 * scale) as i32).max(16),
                it.folder,
                it.color,
            )
        };
        let mut p = Point { x: 0, y: 0 };
        GetCursorPos(&mut p);
        let (vx, vy) = layer_origin();
        let ix = p.x - vx - icon_size / 2;
        let iy = p.y - vy - icon_size / 2;
        // Weicher Schatten hinter Icon und Beschriftung.
        layer_alpha_rect(
            hdc,
            ix - 8,
            iy - 8,
            icon_size + 16,
            icon_size + (28.0 * scale) as i32,
            0x000000,
            70,
        );
        let ic = icon_cached(&path);
        if folder && color != 0 {
            draw_colored_folder(hdc, ix, iy, icon_size, color);
        } else if ic != 0 {
            DrawIconEx(hdc, ix, iy, ic, icon_size, icon_size, 0, 0, 3);
        }
        let face = wide("Segoe UI");
        let font = CreateFontW(
            -((11.0 * scale) as i32).max(10),
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            face.as_ptr(),
        );
        let old = SelectObject(hdc, font);
        SetBkMode(hdc, 1);
        SetTextColor(hdc, colour_ref(0xFFFFFF));
        let mut tr = WRect {
            l: ix - 70,
            t: iy + icon_size + 2,
            r: ix + icon_size + 70,
            b: iy + icon_size + (30.0 * scale) as i32,
        };
        let t: Vec<u16> = name.encode_utf16().collect();
        DrawTextW(
            hdc,
            t.as_ptr(),
            t.len() as i32,
            &mut tr,
            0x0000_0001 | 0x0000_0010 | 0x0004_0000 | 0x0000_0800,
        );
        SelectObject(hdc, old);
        DeleteObject(font);
        // Zielzelle hervorheben.
        if let Some(tz) = target_box {
            if let Ok(g) = LAYER_BOXES.lock() {
                if let Some(b) = g.iter().find(|b| b.zone == tz) {
                    let cols = b.cols.max(1);
                    let pad = 10;
                    let cell_w = ((b.rect.2 - 2 * pad) / cols).max(1);
                    let cell_h = b.cell_h.max(1);
                    let col = (target_slot as i32) % cols;
                    let row = (target_slot as i32) / cols;
                    let cx = b.rect.0 + pad + col * cell_w;
                    let cy = b.rect.1 + box_items_top(b) + row * cell_h;
                    let brush = CreateSolidBrush(colour_ref(0xFFFFFF));
                    let rc = WRect {
                        l: cx,
                        t: cy,
                        r: cx + cell_w - 1,
                        b: cy + cell_h - 1,
                    };
                    FrameRect(hdc, &rc, brush);
                    DeleteObject(brush);
                }
            }
        }
    }

    unsafe fn layer_paint(hwnd: Hwnd) {
        let mut ps = [0u64; 9];
        let hdc = BeginPaint(hwnd, ps.as_mut_ptr() as *mut c_void);
        let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
        GetClientRect(hwnd, &mut rc);
        if rc.r <= 0 || rc.b <= 0 {
            EndPaint(hwnd, ps.as_ptr() as *const c_void);
            return;
        }
        let scale = LAYER_SCALE.lock().map(|g| *g).unwrap_or(1.0);
        // Double-Buffer: erst alles in einen Speicher-DC zeichnen, dann mit
        // einem BitBlt auf den Bildschirm. Dadurch ist nie ein Zwischenzustand
        // sichtbar (kein Flackern beim Einklappen/Verschieben).
        let mut back = LAYER_BACK.lock().unwrap_or_else(|e| e.into_inner());
        let mut buf_dc: Hdc = 0;
        if let Some((dc, bmp, w, h)) = *back {
            if w == rc.r && h == rc.b {
                buf_dc = dc;
            } else {
                DeleteDC(dc);
                DeleteObject(bmp);
                *back = None;
            }
        }
        if buf_dc == 0 {
            let screen = GetDC(0);
            let dc = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, rc.r, rc.b);
            ReleaseDC(0, screen);
            if dc != 0 && bmp != 0 {
                SelectObject(dc, bmp);
                *back = Some((dc, bmp, rc.r, rc.b));
                buf_dc = dc;
            }
        }
        if buf_dc == 0 {
            EndPaint(hwnd, ps.as_ptr() as *const c_void);
            return;
        }
        // Farbschlüssel: Alles außerhalb der Karten ist durchsichtig und
        // klickdurchlässig. Der Desktop (Symbole, Wandbild, Rechtsklick-
        // Menü) bleibt komplett Windows.
        let brush = CreateSolidBrush(0x00FF_00FF);
        FillRect(buf_dc, &rc, brush);
        DeleteObject(brush);
        // Boxen und Widgets liegen in Bildschirmkoordinaten; der Viewport
        // verschiebt sie auf den Ursprung des virtuellen Bildschirms.
        let (vx, vy) = layer_origin();
        SetViewportOrgEx(buf_dc, -vx, -vy, std::ptr::null_mut());
        let boxes = LAYER_BOXES.lock().map(|g| g.clone()).unwrap_or_default();
        for b in boxes.iter() {
            draw_layer_box(buf_dc, b, scale);
        }
        draw_layer_drag_ghost(buf_dc, scale);
        draw_layer_widgets(buf_dc, scale);
        if let Ok(bd) = BAND.lock() {
            if let Some((x1, y1, x2, y2)) = *bd {
                let rc = WRect {
                    l: x1.min(x2),
                    t: y1.min(y2),
                    r: x1.max(x2),
                    b: y1.max(y2),
                };
                let brush = CreateSolidBrush(colour_ref(0xFFFFFF));
                FrameRect(buf_dc, &rc, brush);
                DeleteObject(brush);
            }
        }
        SetViewportOrgEx(buf_dc, 0, 0, std::ptr::null_mut());
        // BeginPaint beschränkt den Clip auf den ungültigen Bereich. Den
        // Clip entfernen und immer die komplette gepufferte Fläche kopieren:
        // so können nach Fenster-/Box-Änderungen keine alten Textreste
        // stehen bleiben.
        SelectClipRgn(hdc, 0);
        BitBlt(hdc, 0, 0, rc.r, rc.b, buf_dc, 0, 0, 0x00CC_0020);
        EndPaint(hwnd, ps.as_ptr() as *const c_void);
    }



    fn layer_scale() -> f32 {
        LAYER_SCALE.lock().map(|g| *g).unwrap_or(1.0)
    }

    /// Arbeitsbereich des Monitors unter (x, y) in physischen Pixeln.
    fn layer_work_area(x: i32, y: i32) -> (i32, i32, i32, i32) {
        let mut info = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: WRect { l: 0, t: 0, r: 0, b: 0 },
            rc_work: WRect { l: 0, t: 0, r: 0, b: 0 },
            flags: 0,
        };
        let monitor = unsafe { MonitorFromPoint(Point { x, y }, 2) };
        if monitor != 0 && unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            return (info.rc_work.l, info.rc_work.t, info.rc_work.r, info.rc_work.b);
        }
        unsafe {
            (
                GetSystemMetrics(76),
                GetSystemMetrics(77),
                GetSystemMetrics(76) + GetSystemMetrics(78),
                GetSystemMetrics(77) + GetSystemMetrics(79),
            )
        }
    }

    fn layer_rects_overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
        a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
    }

    /// Arbeitsbereich des Monitors unter (x, y) in egui-Punkten. Für die
    /// Startkorrektur des Einstellungsfensters (DPI, Zweitmonitor).
    pub fn monitor_work_area_logical(
        ppp: f32,
        center_x: f32,
        center_y: f32,
    ) -> Option<(f32, f32, f32, f32)> {
        let (l, t, r, b) = layer_work_area(
            (center_x * ppp).round() as i32,
            (center_y * ppp).round() as i32,
        );
        if r <= l || b <= t {
            return None;
        }
        Some((
            l as f32 / ppp,
            t as f32 / ppp,
            (r - l) as f32 / ppp,
            (b - t) as f32 / ppp,
        ))
    }

    /// Bildschirmkoordinaten der aktuellen Mausnachricht. Das ist
    /// zuverlässiger als GetCursorPos, weil es die Position zum Zeitpunkt
    /// des Klicks/Ziehens liefert und nicht die aktuelle Cursorposition.
    /// Sichtbare Höhe einer Box. Eingeklappt ist nur die Titelzeile sichtbar.
    fn box_visible_height(b: &LayerBox) -> i32 {
        if b.collapsed {
            b.title_h.max(26)
        } else {
            b.rect.3
        }
    }

    /// Sichtbares Rechteck der Box (x, y, w, h_visible).
    fn box_visible_rect(b: &LayerBox) -> (i32, i32, i32, i32) {
        (b.rect.0, b.rect.1, b.rect.2, box_visible_height(b))
    }

    /// Ist die Titelzeile dieser Box gerade sichtbar?
    /// title_mode: 0 = immer, 1 = beim Überfahren, 2 = nie.
    fn title_visible(b: &LayerBox) -> bool {
        if b.collapsed {
            return true;
        }
        let hover = LAYER_HOVER_ZONE.lock().map(|g| *g).unwrap_or(None);
        match b.title_mode {
            0 => true,
            1 => hover == Some(b.zone),
            _ => false,
        }
    }

    /// Oberkante des Symbolrasters innerhalb der Box.
    /// Beim Hover-Titel bleibt das Raster stehen; die Titelzeile legt sich
    /// als halbtransparentes Band darüber (kein Springen der Symbole).
    fn box_items_top(b: &LayerBox) -> i32 {
        if b.collapsed {
            return 8;
        }
        match b.title_mode {
            // Beim Hover-Titel den Titelplatz immer reservieren, damit die
            // Symbole beim Überfahren nicht springen.
            1 => b.title_h + 8,
            _ => {
                if title_visible(b) {
                    b.title_h + 8
                } else {
                    8
                }
            }
        }
    }

    fn layer_scroll_get(zone: u64) -> i32 {
        LAYER_SCROLL
            .lock()
            .ok()
            .and_then(|g| g.iter().find(|(z, _)| *z == zone).map(|(_, v)| *v))
            .unwrap_or(0)
    }

    fn layer_scroll_set(zone: u64, value: i32) {
        if let Ok(mut g) = LAYER_SCROLL.lock() {
            if let Some(e) = g.iter_mut().find(|(z, _)| *z == zone) {
                e.1 = value;
            } else {
                g.push((zone, value));
            }
        }
    }

    /// Gesamthöhe des Inhalts einer Box (Titel + alle Zeilen).
    fn box_content_height(b: &LayerBox) -> i32 {
        let rows = if b.items.is_empty() {
            0
        } else {
            let cols = b.cols.max(1);
            ((b.items.len() as f32) / cols as f32).ceil() as i32
        };
        b.title_h + 8 + rows * b.cell_h.max(1) + 8
    }

    /// Wirksamer Scroll-Offset, begrenzt auf den tatsächlichen Überhang.
    fn box_scroll(b: &LayerBox) -> i32 {
        let max = (box_content_height(b) - box_visible_height(b)).max(0);
        layer_scroll_get(b.zone).clamp(0, max)
    }

    /// Invalidiert nur den sichtbaren Bereich einer Box (plus die volle Höhe,
    /// damit beim Einklappen die alten Symbole sicher verschwinden).
    unsafe fn invalidate_box(hwnd: Hwnd, zone: u64) {
        let (vx, vy) = layer_origin();
        if let Ok(g) = LAYER_BOXES.lock() {
            if let Some(b) = g.iter().find(|b| b.zone == zone) {
                let (bx, by, bw, _bh) = box_visible_rect(b);
                let rc = WRect {
                    l: bx - vx - 2,
                    t: by - vy - 2,
                    r: bx + bw - vx + 2,
                    // Beim Einklappen muss auch der alte ausgeklappte Bereich
                    // gelöscht werden; b.rect.3 bleibt immer die volle Höhe.
                    b: by - vy + b.rect.3 + 2,
                };
                InvalidateRect(hwnd, &rc, 0);
            }
        }
    }

    /// Hebt eine Box in der lokalen Z-Ordnung nach vorne (zuletzt gezeichnet).
    fn layer_bring_to_front(zone: u64) {
        if let Ok(mut g) = LAYER_BOXES.lock() {
            if let Some(pos) = g.iter().position(|b| b.zone == zone) {
                if pos + 1 != g.len() {
                    let b = g.remove(pos);
                    g.push(b);
                }
            }
        }
    }

    fn layer_box_index_at(x: i32, y: i32) -> Option<usize> {
        if let Ok(g) = LAYER_BOXES.lock() {
            for (i, b) in g.iter().enumerate().rev() {
                let (bx, by, bw, bh) = box_visible_rect(b);
                if x >= bx && x < bx + bw && y >= by && y < by + bh {
                    return Some(i);
                }
            }
        }
        None
    }

    fn layer_item_index(b: &LayerBox, x: i32, y: i32) -> Option<usize> {
        if b.collapsed {
            return None;
        }
        let pad = 10;
        let rel_x = x - (b.rect.0 + pad);
        let rel_y = y - (b.rect.1 + box_items_top(b) - box_scroll(b));
        if rel_x < 0 || rel_y < 0 {
            return None;
        }
        let cols = b.cols.max(1);
        let cell_w = ((b.rect.2 - 2 * pad) / cols).max(1);
        let col = rel_x / cell_w;
        if col >= cols {
            return None;
        }
        let row = rel_y / b.cell_h.max(1);
        let idx = (row * cols + col) as usize;
        if idx < b.items.len() {
            Some(idx)
        } else {
            None
        }
    }

    fn layer_slot(b: &LayerBox, x: i32, y: i32) -> usize {
        layer_item_index(b, x, y).unwrap_or(b.items.len())
    }

    fn layer_folder_path_at(zone: u64, idx: usize) -> Option<String> {
        let g = LAYER_BOXES.lock().ok()?;
        let b = g.iter().find(|b| b.zone == zone)?;
        let it = b.items.get(idx)?;
        if std::path::Path::new(&it.path).is_dir() {
            Some(it.path.clone())
        } else {
            None
        }
    }

    /// Reiht die Drop-Aktion für ein gezogenes Symbol ein. Wird sowohl beim
    /// normalen WM_LBUTTONUP als auch beim Timer-Fallback benutzt, wenn das
    /// Loslassen über dem transparenten Desktop verloren geht.
    fn queue_icon_drop(from: Option<u64>, index: usize, multi: bool) {
        let (drop_box, drop_slot) = layer_drop_target();
        // Auf einen Ordner in einer Box fallen: Inhalt dorthin verschieben,
        // statt die Kachelposition zu tauschen.
        if let Some(tz) = drop_box {
            if let Some(folder) = layer_folder_path_at(tz, drop_slot) {
                if multi {
                    if let Ok(mut q) = MULTI_FOLDER_DROPS.lock() {
                        q.push(folder);
                    }
                } else {
                    let source_path = match from {
                        Some(fz) => LAYER_BOXES
                            .lock()
                            .ok()
                            .and_then(|g| {
                                g.iter()
                                    .find(|b| b.zone == fz)
                                    .and_then(|b| b.items.get(index))
                                    .map(|it| it.path.clone())
                            }),
                        None => LAYER_ITEMS
                            .lock()
                            .ok()
                            .and_then(|g| g.get(index).map(|it| it.path.clone())),
                    };
                    if let Some(path) = source_path {
                        if path != folder {
                            if let Ok(mut q) = FOLDER_DROPS.lock() {
                                q.push(FolderDrop {
                                    from_zone: from,
                                    path,
                                    target_folder: folder,
                                });
                            }
                        }
                    }
                }
                crate::wake_ui();
                return;
            }
        }
        if multi {
            match drop_box {
                Some(tz) => {
                    if let Some(fz) = from {
                        if let Ok(mut q) = MULTI_MOVE.lock() {
                            q.push((fz, tz, drop_slot));
                        }
                    }
                }
                None => {
                    if let Ok(sel) = SELECTION.lock() {
                        if let Ok(mut q) = EJECT.lock() {
                            for (z, i) in sel.iter() {
                                q.push((*z, *i));
                            }
                        }
                    }
                    selection_clear();
                }
            }
        } else {
            match (from, drop_box) {
                (Some(fz), Some(tz)) => {
                    if fz == tz {
                        if index != drop_slot {
                            if let Ok(mut q) = ICON_MOVES.lock() {
                                q.push((fz, index, drop_slot));
                            }
                        }
                    } else if let Ok(mut q) = ICON_TRANSFERS.lock() {
                        q.push((fz, index, tz, drop_slot));
                    }
                }
                (None, Some(tz)) => {
                    if let Ok(g) = LAYER_ITEMS.lock() {
                        if let Some(it) = g.get(index) {
                            if let Ok(mut q) = DESK_TO_BOX.lock() {
                                q.push((it.path.clone(), tz, drop_slot));
                            }
                        }
                    }
                }
                (Some(fz), None) => {
                    if let Ok(mut q) = EJECT.lock() {
                        q.push((fz, index));
                    }
                }
                _ => {}
            }
        }
        crate::wake_ui();
    }

    /// Zielbox und Zielzelle aus der aktuellen Cursorposition. Wird beim
    /// Loslassen neu berechnet, damit ein Drop auch dann in der richtigen Box
    /// landet, wenn die letzte Mausbewegung über einer Lücke lag.
    fn layer_drop_target() -> (Option<u64>, usize) {
        let mut p = Point { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        let (vx, vy) = layer_origin();
        let p = Point {
            x: p.x - vx,
            y: p.y - vy,
        };
        if let Some(bi) = layer_box_index_at(p.x, p.y) {
            if let Ok(g) = LAYER_BOXES.lock() {
                if let Some(b) = g.get(bi) {
                    return (Some(b.zone), layer_slot(b, p.x, p.y));
                }
            }
        }
        (None, 0)
    }

    fn layer_chevron_hit(b: &LayerBox, x: i32, y: i32) -> bool {
        if !title_visible(b) {
            return false;
        }
        // Exakt der gezeichnete Button in der rechten oberen Ecke der Titelzeile.
        let title_h = b.title_h.max(26);
        let btn_w = ((title_h as f32) * 0.9).max(28.0) as i32;
        let btn_h = ((title_h as f32) * 0.7).max(22.0) as i32;
        let bx = b.rect.0 + b.rect.2 - btn_w - 8;
        let by = b.rect.1 + (title_h - btn_h) / 2;
        x >= bx && x < bx + btn_w && y >= by && y < by + btn_h
    }

    const IDC_ARROW: usize = 32512;
    const IDC_HAND: usize = 32649;
    const IDC_SIZEALL: usize = 32646;
    const IDC_SIZEWE: usize = 32644;
    const IDC_SIZENS: usize = 32645;
    const IDC_SIZENWSE: usize = 32642;
    const IDC_SIZENESW: usize = 32643;

    fn load_cursor(id: usize) -> isize {
        unsafe { LoadCursorW(0, id as *const u16) }
    }

    fn cursor_for_edge(edge: u8) -> isize {
        let left = edge & 1 != 0;
        let right = edge & 2 != 0;
        let top = edge & 4 != 0;
        let bottom = edge & 8 != 0;
        if (left && top) || (right && bottom) {
            load_cursor(IDC_SIZENWSE)
        } else if (left && bottom) || (right && top) {
            load_cursor(IDC_SIZENESW)
        } else if left || right {
            load_cursor(IDC_SIZEWE)
        } else if top || bottom {
            load_cursor(IDC_SIZENS)
        } else {
            load_cursor(IDC_SIZEALL)
        }
    }

    fn layer_cursor_for(mode: LayerMode, x: i32, y: i32) -> isize {
        match mode {
            LayerMode::Move { .. } | LayerMode::Widget { .. } => load_cursor(IDC_SIZEALL),
            LayerMode::Resize { edge, .. } => cursor_for_edge(edge),
            LayerMode::Icon { .. } | LayerMode::Band { .. } => load_cursor(IDC_HAND),
            _ => {
                if let Some(bi) = layer_box_index_at(x, y) {
                    let b = match LAYER_BOXES.lock() {
                        Ok(g) => g.get(bi).cloned(),
                        Err(_) => None,
                    };
                    if let Some(b) = b {
                        let edge = layer_edge_hit(&b, x, y);
                        if edge != 0 {
                            return cursor_for_edge(edge);
                        }
                        if layer_chevron_hit(&b, x, y) {
                            return load_cursor(IDC_HAND);
                        }
                        if title_visible(&b) && y < b.rect.1 + b.title_h.max(26) {
                            return load_cursor(IDC_SIZEALL);
                        }
                        if layer_item_index(&b, x, y).is_some() {
                            return load_cursor(IDC_HAND);
                        }
                    }
                } else if layer_icon_at(x, y).is_some() {
                    return load_cursor(IDC_HAND);
                }
                load_cursor(IDC_ARROW)
            }
        }
    }

    /// Aktualisiert den Hover-Zustand und invalidiert nur die betroffenen
    /// Bereiche. Liefert true, wenn sich etwas geändert hat.
    unsafe fn layer_update_hover(hwnd: Hwnd, p: Point) -> bool {
        let mut zone: Option<u64> = None;
        let mut item: Option<(u64, usize)> = None;
        let mut desk: Option<usize> = None;
        if let Some(bi) = layer_box_index_at(p.x, p.y) {
            let b = match LAYER_BOXES.lock() {
                Ok(g) => g.get(bi).cloned(),
                Err(_) => None,
            };
            if let Some(b) = b {
                zone = Some(b.zone);
                if !b.collapsed {
                    if let Some(idx) = layer_item_index(&b, p.x, p.y) {
                        item = Some((b.zone, idx));
                    }
                }
            }
        } else {
            desk = layer_icon_at(p.x, p.y);
        }
        let old_zone = LAYER_HOVER_ZONE.lock().ok().and_then(|g| *g);
        let old_item = LAYER_HOVER_ITEM.lock().ok().and_then(|g| *g);
        let old_desk = LAYER_HOVER_DESK.lock().ok().and_then(|g| *g);
        if zone == old_zone && item == old_item && desk == old_desk {
            return false;
        }
        if let Ok(mut g) = LAYER_HOVER_ZONE.lock() {
            *g = zone;
        }
        if let Ok(mut g) = LAYER_HOVER_ITEM.lock() {
            *g = item;
        }
        if let Ok(mut g) = LAYER_HOVER_DESK.lock() {
            *g = desk;
        }
        if (zone.is_some() || desk.is_some()) && !LAYER_TRACKING.swap(true, Ordering::Relaxed) {
            let mut t = TrackMouse {
                cb_size: std::mem::size_of::<TrackMouse>() as u32,
                flags: 0x0002, // TME_LEAVE
                hwnd,
                hover_time: 0,
            };
            TrackMouseEvent(&mut t);
        }
        for z in [old_zone, zone].into_iter().flatten() {
            invalidate_box(hwnd, z);
        }
        for idx in [old_desk, desk].into_iter().flatten() {
            invalidate_desk_cell(hwnd, idx);
        }
        true
    }

    unsafe fn invalidate_desk_cell(hwnd: Hwnd, idx: usize) {
        let scale = LAYER_SCALE.lock().map(|g| *g).unwrap_or(1.0);
        let l = LAYER.load(Ordering::Relaxed);
        if l == 0 {
            return;
        }
        let mut rc = WRect { l: 0, t: 0, r: 0, b: 0 };
        GetClientRect(l, &mut rc);
        let count = LAYER_ITEMS.lock().map(|g| g.len()).unwrap_or(0);
        let cells = layer_cells(count, rc.r, rc.b, scale);
        if let Some((cx, cy)) = cells.get(idx) {
            let cell_w = (110.0 * scale) as i32;
            let cell_h = (120.0 * scale) as i32;
            let (vx, vy) = layer_origin();
            let r = WRect {
                l: *cx - vx,
                t: *cy - vy,
                r: *cx + cell_w - vx,
                b: *cy + cell_h - vy,
            };
            InvalidateRect(hwnd, &r, 0);
        }
    }

    fn layer_edge_hit(b: &LayerBox, x: i32, y: i32) -> u8 {
        if b.collapsed {
            return 0;
        }
        let (bx, by, _bw, bh) = box_visible_rect(b);
        let e = 6;
        let mut f = 0u8;
        if x - bx < e {
            f |= 1;
        }
        if bx + b.rect.2 - x <= e {
            f |= 2;
        }
        if y - by < e {
            f |= 4;
        }
        if by + bh - y <= e {
            f |= 8;
        }
        f
    }

    pub(crate) fn snap_round(v: i32, step: i32) -> i32 {
        if step <= 1 {
            v
        } else {
            (v + step / 2).div_euclid(step) * step
        }
    }

    /// Raster plus magnetische Kanten beim Verschieben.
    pub(crate) fn snap_move(
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        step: i32,
        others: &[(i32, i32, i32, i32)],
    ) -> (i32, i32) {
        const MAG: i32 = 12;
        let mut nx = x;
        let mut ny = y;
        let mut magnet_x = false;
        let mut magnet_y = false;
        for (ox, oy, ow, oh) in others {
            if !magnet_x {
                if (x - ox).abs() <= MAG {
                    nx = *ox;
                    magnet_x = true;
                } else if (x + w - (ox + ow)).abs() <= MAG {
                    nx = ox + ow - w;
                    magnet_x = true;
                }
            }
            if !magnet_y {
                if (y - oy).abs() <= MAG {
                    ny = *oy;
                    magnet_y = true;
                } else if (y + h - (oy + oh)).abs() <= MAG {
                    ny = oy + oh - h;
                    magnet_y = true;
                }
            }
        }
        if !magnet_x {
            nx = snap_round(x, step);
        }
        if !magnet_y {
            ny = snap_round(y, step);
        }
        (nx, ny)
    }

    fn layer_set_rect(zone: u64, x: i32, y: i32, w: i32, h: i32) {
        if let Ok(mut g) = LAYER_BOXES.lock() {
            if let Some(b) = g.iter_mut().find(|b| b.zone == zone) {
                b.rect = (x, y, w, h);
            }
        }
    }

    /// Nur den Bereich ungültig machen, der sich wirklich geändert hat.
    /// `r1` und `r2` sind Bildschirmkoordinaten.
    unsafe fn invalidate_union(hwnd: Hwnd, r1: (i32, i32, i32, i32), r2: (i32, i32, i32, i32)) {
        let (vx, vy) = layer_origin();
        let rc = WRect {
            l: (r1.0.min(r2.0) - vx).saturating_sub(2),
            t: (r1.1.min(r2.1) - vy).saturating_sub(2),
            r: ((r1.0 + r1.2).max(r2.0 + r2.2) - vx).saturating_add(2),
            b: ((r1.1 + r1.3).max(r2.1 + r2.3) - vy).saturating_add(2),
        };
        InvalidateRect(hwnd, &rc, 0);
    }

    fn layer_pomodoro_hit(x: i32, y: i32) -> bool {
        for (kind, wx, wy, ww, wh) in layer_widget_rects(layer_scale()) {
            if kind == 2 && x >= wx && x < wx + ww && y >= wy && y < wy + wh {
                return true;
            }
        }
        false
    }

    #[allow(unused_assignments)]
    unsafe extern "system" fn layer_wndproc(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
        match msg {
            0x0010 => {
                // WM_CLOSE: Fenster abbauen, Schleife beenden.
                DestroyWindow(hwnd);
                return 0;
            }
            0x0002 => {
                // WM_DESTROY
                clear_bg_cache();
                PostQuitMessage(0);
                return 0;
            }
            0x000F => {
                layer_paint(hwnd);
                return 0;
            }
            0x0014 => return 1,
            0x0083 => {
                if wp != 0 {
                    return 0;
                }
            }
            0x0085 => return 0,
            0x0086 => return 1,
            0x02A3 => {
                // WM_MOUSELEAVE: Hover zurücksetzen.
                LAYER_TRACKING.store(false, Ordering::Relaxed);
                let old_zone = LAYER_HOVER_ZONE.lock().ok().and_then(|g| *g);
                let old_desk = LAYER_HOVER_DESK.lock().ok().and_then(|g| *g);
                if let Ok(mut g) = LAYER_HOVER_ZONE.lock() {
                    *g = None;
                }
                if let Ok(mut g) = LAYER_HOVER_ITEM.lock() {
                    *g = None;
                }
                if let Ok(mut g) = LAYER_HOVER_DESK.lock() {
                    *g = None;
                }
                if let Some(z) = old_zone {
                    invalidate_box(hwnd, z);
                }
                if let Some(i) = old_desk {
                    invalidate_desk_cell(hwnd, i);
                }
                return 0;
            }
            0x0020 => {
                // WM_SETCURSOR: passenden Mauszeiger je nach Position setzen.
                let mut p = Point { x: 0, y: 0 };
                GetCursorPos(&mut p);
                let (vx, vy) = layer_origin();
                let p = Point { x: p.x - vx, y: p.y - vy };
                let mode = LAYER_MODE
                    .lock()
                    .map(|g| *g)
                    .unwrap_or(LayerMode::Idle);
                let cur = layer_cursor_for(mode, p.x, p.y);
                if cur != 0 {
                    SetCursor(cur);
                }
                return 1;
            }
            0x0006 => {
                return 0;
            }
            0x0082 => return 3,
            0x0113 => {
                // Timer 1: nur Z-Ordnung absichern, nicht neu zeichnen.
                if let Ok(mut p) = LAYER_POMO.lock() {
                    if p.1 {
                        p.0 -= 1;
                        if p.0 <= 0 {
                            p.2 = !p.2;
                            p.0 = if p.2 { 25 * 60 } else { 5 * 60 };
                            p.1 = false;
                        }
                    }
                }
                // Uhr, Pomodoro und Termin in ihren Bereichen aktualisieren.
                let scale = layer_scale();
                let (vx, vy) = layer_origin();
                for (kind, x, y, w, h) in layer_widget_rects(scale) {
                    if kind == 0 || kind == 2 || kind == 3 {
                        let rc = WRect {
                            l: x - vx,
                            t: y - vy,
                            r: x - vx + w,
                            b: y - vy + h,
                        };
                        InvalidateRect(hwnd, &rc, 0);
                    }
                }
                crate::tray::keep_awake();
                layer_rebottom(hwnd);
                return 0;
            }
            0x020A => {
                // Mausrad: Inhalt einer verkleinerten Box scrollen.
                let delta = ((wp >> 16) & 0xFFFF) as i16 as i32;
                let mut p = Point { x: 0, y: 0 };
                GetCursorPos(&mut p);
                let (vx, vy) = layer_origin();
                let p = Point { x: p.x - vx, y: p.y - vy };
                if let Some(bi) = layer_box_index_at(p.x, p.y) {
                    let b = match LAYER_BOXES.lock() {
                        Ok(g) => g.get(bi).cloned(),
                        Err(_) => None,
                    };
                    if let Some(b) = b {
                        let max = (box_content_height(&b) - box_visible_height(&b)).max(0);
                        let step = ((b.cell_h.max(1) as f32) * 0.75) as i32;
                        let cur = layer_scroll_get(b.zone).clamp(0, max);
                        let next = (cur - delta.signum() * step.max(20)).clamp(0, max);
                        if next != cur {
                            layer_scroll_set(b.zone, next);
                            invalidate_box(hwnd, b.zone);
                        }
                    }
                }
                return 0;
            }
            0x0201 => {
                let mut p = Point { x: 0, y: 0 };
                GetCursorPos(&mut p);
                let (vx, vy) = layer_origin();
                let p = Point { x: p.x - vx, y: p.y - vy };
                if let Some((kind, wx, wy, _ww, _wh)) = layer_widget_at(p.x, p.y) {
                    let title_h = (40.0 * layer_scale()) as i32;
                    if p.y < wy + title_h {
                        if let Ok(mut m) = LAYER_MODE.lock() {
                            *m = LayerMode::Widget {
                                kind,
                                ox: p.x - wx,
                                oy: p.y - wy,
                            };
                        }
                        SetCapture(hwnd);
                        return 0;
                    }
                }
                if layer_pomodoro_hit(p.x, p.y) {
                    if let Ok(mut q) = LAYER_POMO.lock() {
                        q.1 = !q.1;
                    }
                    InvalidateRect(hwnd, std::ptr::null(), 1);
                    return 0;
                }
                if let Some(bi) = layer_box_index_at(p.x, p.y) {
                    let b = match LAYER_BOXES.lock() {
                        Ok(g) => g.get(bi).cloned(),
                        Err(_) => None,
                    };
                    if let Some(b) = b {
                        // Angeklickte Box intelligent nach vorne holen.
                        layer_bring_to_front(b.zone);
                        queue_action(UiAction::BringToFront(b.zone));
                        invalidate_box(hwnd, b.zone);
                        if layer_chevron_hit(&b, p.x, p.y) {
                            queue_action(UiAction::ToggleCollapse(b.zone));
                            crate::wake_ui();
                            if let Ok(mut g) = LAYER_BOXES.lock() {
                                if let Some(x) = g.iter_mut().find(|x| x.zone == b.zone) {
                                    x.collapsed = !x.collapsed;
                                }
                            }
                            invalidate_box(hwnd, b.zone);
                            return 0;
                        }
                        let edge = layer_edge_hit(&b, p.x, p.y);
                        if edge != 0 {
                            if let Ok(mut m) = LAYER_MODE.lock() {
                                *m = LayerMode::Resize {
                                    zone: b.zone,
                                    edge,
                                    x: b.rect.0,
                                    y: b.rect.1,
                                    w: b.rect.2,
                                    h: b.rect.3,
                                };
                            }
                            SetCapture(hwnd);
                            return 0;
                        }
                        if let Some(idx) = layer_item_index(&b, p.x, p.y) {
                            // Strg+Klick erweitert die Mehrfachauswahl.
                            if GetKeyState(0x11) < 0 {
                                selection_toggle(b.zone, idx);
                                InvalidateRect(hwnd, std::ptr::null(), 1);
                                return 0;
                            }
                            if let Ok(mut m) = LAYER_MODE.lock() {
                                *m = LayerMode::Icon {
                                    from: Some(b.zone),
                                    index: idx,
                                    sx: p.x,
                                    sy: p.y,
                                    active: false,
                                    target_box: Some(b.zone),
                                    target_slot: idx,
                                    multi: selection_contains(b.zone, idx) && selection_len() > 1,
                                };
                            }
                            SetCapture(hwnd);
                            return 0;
                        }
                        // Titelzeile: Box verschieben. Freie Fläche: Auswahl
                        // per Gummiband aufziehen.
                        if title_visible(&b) && p.y < b.rect.1 + b.title_h.max(26) {
                            if let Ok(mut m) = LAYER_MODE.lock() {
                                *m = LayerMode::Move {
                                    zone: b.zone,
                                    ox: p.x - b.rect.0,
                                    oy: p.y - b.rect.1,
                                };
                            }
                        } else {
                            if let Ok(mut m) = LAYER_MODE.lock() {
                                *m = LayerMode::Band {
                                    zone: b.zone,
                                    sx: p.x,
                                    sy: p.y,
                                };
                            }
                            band_set(p.x, p.y, p.x, p.y);
                        }
                        SetCapture(hwnd);
                        return 0;
                    }
                }
                // Freies Desktop-Symbol: zum Ziehen in eine Box vormerken.
                if let Some(idx) = layer_icon_at(p.x, p.y) {
                    if let Ok(mut m) = LAYER_MODE.lock() {
                        *m = LayerMode::Icon {
                            from: None,
                            index: idx,
                            sx: p.x,
                            sy: p.y,
                            active: false,
                            target_box: None,
                            target_slot: idx,
                            multi: false,
                        };
                    }
                    SetCapture(hwnd);
                    return 0;
                }
                return 0;
            }
            0x0200 => {
                let mut p = Point { x: 0, y: 0 };
                GetCursorPos(&mut p);
                let (vx, vy) = layer_origin();
                let p = Point { x: p.x - vx, y: p.y - vy };
                let mut changed = false;
                let mut invalidated = false;
                if let Ok(mut m) = LAYER_MODE.lock() {
                    match *m {
                        LayerMode::Move { zone, ox, oy } => {
                            let (snap_on, step) = LAYER_SNAP
                                .lock()
                                .map(|g| *g)
                                .unwrap_or((false, 16));
                            let widget_rects = layer_widget_rects(layer_scale());
                            if let Ok(mut g) = LAYER_BOXES.lock() {
                                let mut others: Vec<(i32, i32, i32, i32)> = g
                                    .iter()
                                    .filter(|b| b.zone != zone)
                                    .map(|b| b.rect)
                                    .collect();
                                others.extend(
                                    widget_rects
                                        .iter()
                                        .map(|(_, x, y, w, h)| (*x, *y, *w, *h)),
                                );
                                let old_rect = g
                                    .iter()
                                    .find(|b| b.zone == zone)
                                    .map(|b| b.rect);
                                if let Some(b) = g.iter_mut().find(|b| b.zone == zone) {
                                    let mut nx = p.x - ox;
                                    let mut ny = p.y - oy;
                                    if snap_on {
                                        let (nxs, nys) =
                                            snap_move(nx, ny, b.rect.2, b.rect.3, step, &others);
                                        nx = nxs;
                                        ny = nys;
                                    }
                                    let (wl, wt, wr, wb) =
                                        layer_work_area(nx + b.rect.2 / 2, ny + b.rect.3 / 2);
                                    let max_x = (wr - wl - b.rect.2).max(0);
                                    let max_y = (wb - wt - b.rect.3).max(0);
                                    nx = nx.clamp(wl, wl + max_x);
                                    ny = ny.clamp(wt, wt + max_y);
                                    let (old_x, old_y) = (b.rect.0, b.rect.1);
                                    let (mut fx, mut fy) = (nx, ny);
                                    let candidate = (nx, ny, b.rect.2, b.rect.3);
                                    let blocked = others
                                        .iter()
                                        .any(|r| layer_rects_overlap(candidate, *r));
                                    if blocked {
                                        // Erst nur horizontal, dann nur vertikal
                                        // ausweichen; so bleibt die Box an der
                                        // Kante stehen und springt nicht durch.
                                        let x_only = (nx, old_y, b.rect.2, b.rect.3);
                                        let y_only = (old_x, ny, b.rect.2, b.rect.3);
                                        if !others
                                            .iter()
                                            .any(|r| layer_rects_overlap(x_only, *r))
                                        {
                                            fx = nx;
                                            fy = old_y;
                                        } else if !others
                                            .iter()
                                            .any(|r| layer_rects_overlap(y_only, *r))
                                        {
                                            fx = old_x;
                                            fy = ny;
                                        } else {
                                            fx = old_x;
                                            fy = old_y;
                                        }
                                    }
                                    if fx != old_x || fy != old_y {
                                        b.rect.0 = fx;
                                        b.rect.1 = fy;
                                        changed = true;
                                        if let Some(old) = old_rect {
                                            let vh = box_visible_height(b);
                                            let old_title_h = b.title_h;
                                            let old_vis = (old.0, old.1, old.2, if b.collapsed {
                                                old_title_h.max(26)
                                            } else {
                                                old.3
                                            });
                                            let new_vis = (b.rect.0, b.rect.1, b.rect.2, vh);
                                            unsafe { invalidate_union(hwnd, old_vis, new_vis) };
                                            invalidated = true;
                                        }
                                    }
                                }
                            }
                        }
                        LayerMode::Resize {
                            zone,
                            edge,
                            x,
                            y,
                            w,
                            h,
                        } => {
                            let mut nx = x;
                            let mut ny = y;
                            let mut nw = w;
                            let mut nh = h;
                            if edge & 1 != 0 {
                                nx = p.x;
                                nw = x + w - nx;
                            }
                            if edge & 2 != 0 {
                                nw = p.x - x;
                            }
                            if edge & 4 != 0 {
                                ny = p.y;
                                nh = y + h - ny;
                            }
                            if edge & 8 != 0 {
                                nh = p.y - y;
                            }
                            if let Ok((snap_on, step)) = LAYER_SNAP.lock().map(|g| *g) {
                                if snap_on {
                                    let rx = snap_round(nx, step);
                                    let ry = snap_round(ny, step);
                                    let rw = snap_round(nw, step);
                                    let rh = snap_round(nh, step);
                                    if edge & 1 != 0 {
                                        nx = rx;
                                        nw = x + w - nx;
                                    } else {
                                        nw = rw;
                                    }
                                    if edge & 4 != 0 {
                                        ny = ry;
                                        nh = y + h - ny;
                                    } else {
                                        nh = rh;
                                    }
                                }
                            }
                            let (wl, wt, wr, wb) =
                                layer_work_area(nx + nw / 2, ny + nh / 2);
                            // Erst die Kanten innerhalb des Arbeitsbereichs
                            // halten, dann auf Mindestgröße begrenzen.
                            if edge & 1 != 0 {
                                nx = nx.clamp(wl, (x + w - 180).max(wl));
                                nw = x + w - nx;
                            } else {
                                nw = nw.min(wr - nx);
                            }
                            if edge & 4 != 0 {
                                ny = ny.clamp(wt, (y + h - 60).max(wt));
                                nh = y + h - ny;
                            } else {
                                nh = nh.min(wb - ny);
                            }
                            nw = nw.clamp(180, (wr - wl).max(180));
                            nh = nh.clamp(60, (wb - wt).max(60));
                            nx = nx.clamp(wl, (wr - nw).max(wl));
                            ny = ny.clamp(wt, (wb - nh).max(wt));
                            let widget_rects = layer_widget_rects(layer_scale());
                            let mut others: Vec<(i32, i32, i32, i32)> = LAYER_BOXES
                                .lock()
                                .ok()
                                .map(|g| {
                                    g.iter()
                                        .filter(|b| b.zone != zone)
                                        .map(|b| b.rect)
                                        .collect()
                                })
                                .unwrap_or_default();
                            others.extend(
                                widget_rects
                                    .iter()
                                    .map(|(_, x, y, w, h)| (*x, *y, *w, *h)),
                            );
                            let candidate = (nx, ny, nw, nh);
                            let blocked = others
                                .iter()
                                .any(|r| layer_rects_overlap(candidate, *r));
                            if !blocked {
                                layer_set_rect(zone, nx, ny, nw, nh);
                                changed = true;
                                // Beim Größenändern die ganze Ebene neu
                                // zeichnen: Beschriftungen und Rahmen können
                                // sonst als Reste stehen bleiben.
                                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                                invalidated = true;
                            }
                        }
                        LayerMode::Widget { kind, ox, oy } => {
                            let mut nx = p.x - ox;
                            let mut ny = p.y - oy;
                            let widget_rects = layer_widget_rects(layer_scale());
                            let (ww, wh) = widget_rects
                                .iter()
                                .find(|(k, _, _, _, _)| *k == kind)
                                .map(|(_, _, _, w, h)| (*w, *h))
                                .unwrap_or((200, 200));
                            let boxes: Vec<(i32, i32, i32, i32)> = LAYER_BOXES
                                .lock()
                                .map(|g| g.iter().map(|b| b.rect).collect())
                                .unwrap_or_default();
                            let other_widgets: Vec<(i32, i32, i32, i32)> = widget_rects
                                .iter()
                                .filter(|(k, _, _, _, _)| *k != kind)
                                .map(|(_, x, y, w, h)| (*x, *y, *w, *h))
                                .collect();
                            let old = LAYER_WIDGETS
                                .lock()
                                .ok()
                                .and_then(|g| g.as_ref().map(|w| w.pos[(kind as usize).min(3)]))
                                .unwrap_or((nx, ny));
                            let (wl, wt, wr, wb) =
                                layer_work_area(nx + ww / 2, ny + wh / 2);
                            if let Ok((snap_on, step)) =
                                LAYER_SNAP.lock().map(|g| *g)
                            {
                                if snap_on {
                                    nx = snap_round(nx, step);
                                    ny = snap_round(ny, step);
                                }
                            }
                            nx = nx.clamp(wl, (wr - ww).max(wl));
                            ny = ny.clamp(wt, (wb - wh).max(wt));
                            let blocked = |x: i32, y: i32| {
                                let r = (x, y, ww, wh);
                                boxes.iter().any(|b| layer_rects_overlap(r, *b))
                                    || other_widgets
                                        .iter()
                                        .any(|b| layer_rects_overlap(r, *b))
                            };
                            let (mut fx, mut fy) = (nx, ny);
                            if blocked(nx, ny) {
                                if !blocked(nx, old.1) {
                                    fx = nx;
                                    fy = old.1;
                                } else if !blocked(old.0, ny) {
                                    fx = old.0;
                                    fy = ny;
                                } else {
                                    fx = old.0;
                                    fy = old.1;
                                }
                            }
                            if let Ok(mut g) = LAYER_WIDGETS.lock() {
                                if let Some(w) = g.as_mut() {
                                    w.pos[(kind as usize).min(3)] = (fx, fy);
                                }
                            }
                            changed = true;
                        }
                        LayerMode::Band { .. } => {
                            let cur = BAND.lock().ok().and_then(|g| *g);
                            if let Some((sx, sy, _, _)) = cur {
                                band_set(sx, sy, p.x, p.y);
                            }
                            changed = true;
                        }
                        LayerMode::Icon {
                            ref mut active,
                            sx,
                            sy,
                            ref mut target_box,
                            ref mut target_slot,
                            ..
                        } => {
                            let dx = p.x - sx;
                            let dy = p.y - sy;
                            if !*active && dx * dx + dy * dy > 36 {
                                *active = true;
                            }
                            if *active {
                                if let Some(bi) = layer_box_index_at(p.x, p.y) {
                                    if let Ok(g) = LAYER_BOXES.lock() {
                                        if let Some(b) = g.get(bi) {
                                            *target_box = Some(b.zone);
                                            *target_slot = layer_slot(b, p.x, p.y);
                                        }
                                    }
                                } else {
                                    *target_box = None;
                                }
                                changed = true;
                            }
                        }
                        _ => {
                            layer_update_hover(hwnd, p);
                        }
                    }
                }
                if changed && !invalidated {
                    InvalidateRect(hwnd, std::ptr::null(), 1);
                }
                return 0;
            }
            0x0202 => {
                let mode = LAYER_MODE
                    .lock()
                    .map(|g| *g)
                    .unwrap_or(LayerMode::Idle);
                match mode {
                    LayerMode::Move { zone, .. } => {
                        if let Ok(g) = LAYER_BOXES.lock() {
                            if let Some(b) = g.iter().find(|b| b.zone == zone) {
                                if let Ok(mut q) = MOVES.lock() {
                                    q.push((zone, b.rect.0, b.rect.1));
                                }
                            }
                        }
                    }
                    LayerMode::Resize { zone, .. } => {
                        if let Ok(g) = LAYER_BOXES.lock() {
                            if let Some(b) = g.iter().find(|b| b.zone == zone) {
                                if let Ok(mut q) = SIZES.lock() {
                                    q.push((zone, b.rect.2, b.rect.3));
                                }
                                if let Ok(mut q) = MOVES.lock() {
                                    q.push((zone, b.rect.0, b.rect.1));
                                }
                            }
                        }
                    }
                    LayerMode::Icon {
                        from,
                        index,
                        active,
                        multi,
                        ..
                    } => {
                        if active {
                            queue_icon_drop(from, index, multi);
                        }
                    }
                    LayerMode::Band { zone, sx, sy } => {
                        let rect = band_take().unwrap_or((sx, sy, sx, sy));
                        let ctrl = unsafe { GetKeyState(0x11) } < 0;
                        let (l, t) = (rect.0.min(rect.2), rect.1.min(rect.3));
                        let (r, b) = (rect.0.max(rect.2), rect.1.max(rect.3));
                        if !ctrl {
                            selection_clear();
                        }
                        let mut hits = Vec::new();
                        if let Ok(g) = LAYER_BOXES.lock() {
                            if let Some(bx) = g.iter().find(|b| b.zone == zone) {
                                if r - l > 4 || b - t > 4 {
                                    let pad = 10;
                                    let cols = bx.cols.max(1);
                                    let cell_w = ((bx.rect.2 - 2 * pad) / cols).max(1);
                                    let cell_h = bx.cell_h.max(1);
                                    for i in 0..bx.items.len() {
                                        let col = (i as i32) % cols;
                                        let row = (i as i32) / cols;
                                        let cx = bx.rect.0 + pad + col * cell_w;
                                        let cy = bx.rect.1 + bx.title_h + 8 + row * cell_h;
                                        if cx < r && cx + cell_w > l && cy < b && cy + cell_h > t
                                        {
                                            hits.push(i);
                                        }
                                    }
                                }
                            }
                        }
                        for i in hits {
                            selection_toggle(zone, i);
                        }
                    }
                    LayerMode::Widget { kind, .. } => {
                        if let Ok(g) = LAYER_WIDGETS.lock() {
                            if let Some(w) = g.as_ref() {
                                let (x, y) = w.pos[(kind as usize).min(3)];
                                if let Ok(mut q) = WIDGET_MOVES.lock() {
                                    q.push((kind, x, y));
                                }
                            }
                        }
                    }
                    _ => {}
                }
                if let Ok(mut m) = LAYER_MODE.lock() {
                    *m = LayerMode::Idle;
                }
                // Nach dem Loslassen immer die ganze Ebene neu zeichnen:
                // damit verschwindet auch der Drag-Ghost, wenn er außerhalb
                // einer Box auf dem Desktop lag. Double-Buffering verhindert
                // dabei Flackern.
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                ReleaseCapture();
                crate::wake_ui();
                return 0;
            }
            0x0203 => {
                let mut p = Point { x: 0, y: 0 };
                GetCursorPos(&mut p);
                let (vx, vy) = layer_origin();
                let p = Point { x: p.x - vx, y: p.y - vy };
                if let Some(bi) = layer_box_index_at(p.x, p.y) {
                    let b = match LAYER_BOXES.lock() {
                        Ok(g) => g.get(bi).cloned(),
                        Err(_) => None,
                    };
                    if let Some(b) = b {
                        // Der Chevron ist ein eigener Button: Der erste Klick
                        // hat bereits ein-/ausgeklappt. Ein Doppelklick darf
                        // weder ein zweites Mal umschalten noch die
                        // konfigurierte Titel-Aktion auslösen.
                        if layer_chevron_hit(&b, p.x, p.y) {
                            return 0;
                        }
                        if title_visible(&b) && p.y < b.rect.1 + b.title_h.max(26) {
                            match b.double_click {
                                // Standard: sofort umbenennen (Dialog mit Fokus).
                                0 => {
                                    queue_action(UiAction::Rename(b.zone));
                                    crate::wake_ui();
                                }
                                // Einklappen/Ausklappen.
                                1 => {
                                    queue_action(UiAction::ToggleCollapse(b.zone));
                                    crate::wake_ui();
                                    if let Ok(mut g) = LAYER_BOXES.lock() {
                                        if let Some(x) = g.iter_mut().find(|x| x.zone == b.zone) {
                                            x.collapsed = !x.collapsed;
                                        }
                                    }
                                    invalidate_box(hwnd, b.zone);
                                }
                                // Nichts.
                                _ => {}
                            }
                            return 0;
                        }
                        if let Some(idx) = layer_item_index(&b, p.x, p.y) {
                            if let Some(it) = b.items.get(idx) {
                                open_item(&it.path);
                            }
                        }
                        return 0;
                    }
                }
                // Freies Desktop-Symbol per Doppelklick öffnen.
                if let Some(idx) = layer_icon_at(p.x, p.y) {
                    if let Ok(g) = LAYER_ITEMS.lock() {
                        if let Some(it) = g.get(idx) {
                            open_item(&it.path);
                        }
                    }
                }
                return 0;
            }
            0x0205 => {
                let mut p = Point { x: 0, y: 0 };
                GetCursorPos(&mut p);
                let (vx, vy) = layer_origin();
                let p = Point { x: p.x - vx, y: p.y - vy };
                let menu = CreatePopupMenu();
                if menu == 0 {
                    return 0;
                }
                let mut cmd = 0;
                unsafe {
                    if let Some(bi) = layer_box_index_at(p.x, p.y) {
                        let b = match LAYER_BOXES.lock() {
                            Ok(g) => g.get(bi).cloned(),
                            Err(_) => None,
                        };
                        if let Some(b) = b {
                            if let Some(idx) = layer_item_index(&b, p.x, p.y) {
                                let open = wide("Öffnen");
                                let reveal = wide("Speicherort öffnen");
                                AppendMenuW(menu, 0, 1, open.as_ptr());
                                AppendMenuW(menu, 0, 2, reveal.as_ptr());
                                let is_folder = b.items.get(idx).map(|it| it.folder).unwrap_or(false);
                                if is_folder {
                                    AppendMenuW(menu, 0x0000_0800, 0, wide("").as_ptr());
                                    AppendMenuW(menu, 0, 50, wide("Ordner umbenennen...").as_ptr());
                                    // Farbauswahl als Untermenü; Windows-Menüs
                                    // können keine Farbquadrate zeigen, daher
                                    // sprechende Namen. Die aktuelle Farbe ist
                                    // mit einem Häkchen markiert.
                                    let current_color =
                                        b.items.get(idx).map(|it| it.color).unwrap_or(0);
                                    let color_menu = CreatePopupMenu();
                                    for (i, (name, _)) in
                                        crate::model::FOLDER_PALETTE.iter().enumerate()
                                    {
                                        let color = crate::model::folder_palette_color(i);
                                        let flags = if current_color == color {
                                            0x0000_0008 // MF_CHECKED
                                        } else {
                                            0
                                        };
                                        AppendMenuW(color_menu, flags, 60 + i, wide(name).as_ptr());
                                    }
                                    AppendMenuW(
                                        color_menu,
                                        0x0000_0800,
                                        0,
                                        wide("").as_ptr(),
                                    );
                                    AppendMenuW(
                                        color_menu,
                                        if current_color == 0 { 0x0000_0008 } else { 0 },
                                        69,
                                        wide("Standardfarbe").as_ptr(),
                                    );
                                    AppendMenuW(
                                        menu,
                                        0x0010,
                                        color_menu as usize,
                                        wide("Farbe").as_ptr(),
                                    );
                                    AppendMenuW(
                                        menu,
                                        0x0000_0800,
                                        0,
                                        wide("").as_ptr(),
                                    );
                                    AppendMenuW(
                                        menu,
                                        0,
                                        70,
                                        wide("Aus Box entfernen (auf den Desktop)").as_ptr(),
                                    );
                                }
                                if selection_contains(b.zone, idx) && selection_len() > 1 {
                                    let label =
                                        wide(&format!("Auswahl entfernen ({})", selection_len()));
                                    AppendMenuW(menu, 0x0000_0800, 0, wide("").as_ptr());
                                    AppendMenuW(menu, 0, 40, label.as_ptr());
                                }
                                SetForegroundWindow(hwnd);
                                cmd = TrackPopupMenu(
                                    menu,
                                    0x0002 | 0x0100,
                                    p.x,
                                    p.y,
                                    0,
                                    hwnd,
                                    std::ptr::null(),
                                );
                                if cmd == 1 {
                                    if let Some(it) = b.items.get(idx) {
                                        open_item(&it.path);
                                    }
                                } else if cmd == 2 {
                                    if let Some(it) = b.items.get(idx) {
                                        let dir = std::path::Path::new(&it.path)
                                            .parent()
                                            .map(|q| q.to_string_lossy().to_string())
                                            .unwrap_or_else(|| it.path.clone());
                                        open_item(&dir);
                                    }
                                } else if cmd == 40 {
                                    mark_remove_selected();
                                } else if cmd == 50 {
                                    queue_action(UiAction::RenameItem(b.zone, idx));
                                } else if (60..60 + crate::model::FOLDER_PALETTE.len() as i32)
                                    .contains(&cmd)
                                {
                                    let color = crate::model::folder_palette_color(
                                        (cmd - 60) as usize,
                                    );
                                    queue_action(UiAction::SetItemColor(b.zone, idx, color));
                                } else if cmd == 69 {
                                    queue_action(UiAction::SetItemColor(b.zone, idx, 0));
                                } else if cmd == 70 {
                                    queue_action(UiAction::RemoveItem(b.zone, idx));
                                }
                            } else {
                                let collapse =
                                    wide(if b.collapsed { "Ausklappen" } else { "Einklappen" });
                                let settings = wide("Einstellungen...");
                                let rename = wide("Umbenennen...");
                                let newbox = wide("Neue Box...");
                                let remove = wide("Diese Box entfernen");
                                let sort_label = wide("Sortieren");
                                let empty = wide("Box leeren (Symbole auf den Desktop)");
                                let sort_menu = CreatePopupMenu();
                                AppendMenuW(sort_menu, 0, 30, wide("Name A-Z").as_ptr());
                                AppendMenuW(sort_menu, 0, 31, wide("Name Z-A").as_ptr());
                                AppendMenuW(sort_menu, 0, 32, wide("Typ").as_ptr());
                                AppendMenuW(sort_menu, 0, 33, wide("Zuletzt geändert").as_ptr());
                                AppendMenuW(sort_menu, 0, 34, wide("Manuell").as_ptr());
                                AppendMenuW(menu, 0, 10, collapse.as_ptr());
                                AppendMenuW(menu, 0x0000_0800, 0, wide("").as_ptr());
                                // MF_POPUP = 0x0010
                                AppendMenuW(menu, 0x0010, sort_menu as usize, sort_label.as_ptr());
                                AppendMenuW(menu, 0, 15, empty.as_ptr());
                                AppendMenuW(menu, 0, 16, wide("Neuer Ordner...").as_ptr());
                                AppendMenuW(menu, 0x0000_0800, 0, wide("").as_ptr());
                                AppendMenuW(menu, 0, 11, settings.as_ptr());
                                AppendMenuW(menu, 0, 12, rename.as_ptr());
                                AppendMenuW(menu, 0, 13, newbox.as_ptr());
                                AppendMenuW(menu, 0x0000_0800, 0, wide("").as_ptr());
                                AppendMenuW(menu, 0, 14, remove.as_ptr());
                                SetForegroundWindow(hwnd);
                                cmd = TrackPopupMenu(
                                    menu,
                                    0x0002 | 0x0100,
                                    p.x,
                                    p.y,
                                    0,
                                    hwnd,
                                    std::ptr::null(),
                                );
                                match cmd {
                                    10 => {
                                        queue_action(UiAction::ToggleCollapse(b.zone));
                                        if let Ok(mut g) = LAYER_BOXES.lock() {
                                            if let Some(x) = g.iter_mut().find(|x| x.zone == b.zone) {
                                                x.collapsed = !x.collapsed;
                                            }
                                        }
                                        invalidate_box(hwnd, b.zone);
                                    }
                                    11 => queue_action(UiAction::Settings(b.zone)),
                                    12 => queue_action(UiAction::Rename(b.zone)),
                                    13 => queue_action(UiAction::NewBox),
                                    14 => queue_action(UiAction::Delete(b.zone)),
                                    15 => queue_action(UiAction::EmptyBox(b.zone)),
                                    16 => queue_action(UiAction::NewFolder(b.zone)),
                                    30 | 31 | 32 | 33 | 34 => {
                                        queue_action(UiAction::Sort(b.zone, (cmd as u8 - 29).max(1).min(5)));
                                        invalidate_box(hwnd, b.zone);
                                    }
                                    _ => {}
                                }
                            }
                        }
                    } else {
                        let newbox = wide("Neue Box...");
                        AppendMenuW(menu, 0, 20, newbox.as_ptr());
                        SetForegroundWindow(hwnd);
                        cmd = TrackPopupMenu(
                            menu,
                            0x0002 | 0x0100,
                            p.x,
                            p.y,
                            0,
                            hwnd,
                            std::ptr::null(),
                        );
                        if cmd == 20 {
                            queue_action(UiAction::NewBox);
                        }
                    }
                    PostMessageW(hwnd, 0x0000, 0, 0);
                    DestroyMenu(menu);
                }
                layer_rebottom(hwnd);
                crate::wake_ui();
                return 0;
            }
            0x0233 => {
                let hdrop = wp as isize;
                let count = unsafe { DragQueryFileW(hdrop, 0xFFFF_FFFF, std::ptr::null_mut(), 0) };
                let mut paths = Vec::new();
                for i in 0..count {
                    let len = unsafe { DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0) };
                    if len == 0 {
                        continue;
                    }
                    let mut buf = vec![0u16; len as usize + 1];
                    let got = unsafe { DragQueryFileW(hdrop, i, buf.as_mut_ptr(), len + 1) };
                    if got > 0 {
                        paths.push(String::from_utf16_lossy(&buf[..got as usize]));
                    }
                }
                DragFinish(hdrop);
                if !paths.is_empty() {
                    let mut p = Point { x: 0, y: 0 };
                    GetCursorPos(&mut p);
                    let (vx, vy) = layer_origin();
                    let p = Point { x: p.x - vx, y: p.y - vy };
                    if let Some(bi) = layer_box_index_at(p.x, p.y) {
                        // Liegt der Cursor auf einem Ordner in der Box, wandern
                        // die Dateien direkt hinein statt nur in die Box.
                        let target = LAYER_BOXES.lock().ok().and_then(|g| {
                            let b = g.get(bi)?;
                            let idx = layer_item_index(b, p.x, p.y)?;
                            let it = b.items.get(idx)?;
                            let p = std::path::Path::new(&it.path);
                            if p.is_dir() {
                                Some(it.path.clone())
                            } else {
                                None
                            }
                        });
                        if let Some(folder) = target {
                            let mut pushed = false;
                            if let Ok(mut q) = FOLDER_DROPS.lock() {
                                for path in paths {
                                    if !path.eq_ignore_ascii_case(&folder) {
                                        q.push(FolderDrop {
                                            from_zone: None,
                                            path,
                                            target_folder: folder.clone(),
                                        });
                                        pushed = true;
                                    }
                                }
                            }
                            if pushed {
                                crate::wake_ui();
                            }
                            return 0;
                        }
                        if let Ok(g) = LAYER_BOXES.lock() {
                            if let Some(b) = g.get(bi) {
                                if let Ok(mut q) = DROPS.lock() {
                                    q.push((b.zone, paths));
                                }
                            }
                        }
                        crate::wake_ui();
                    }
                }
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }

    unsafe fn create(b: &ZoneBox) -> Hwnd {
        let cls = wide("ZonenKind");
        let name = wide(&b.title);
        let style = 0x14CF_0000u32; // OVERLAPPEDWINDOW|VISIBLE
        let ex = 0x0800_0080u32; // TOOLWINDOW|NOACTIVATE (ohne Layered)
        let hwnd = CreateWindowExW(
            ex,
            cls.as_ptr(),
            name.as_ptr(),
            style,
            b.rect.0,
            b.rect.1,
            b.rect.2,
            b.rect.3,
            0,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null_mut(),
        );
        if hwnd != 0 {
            DragAcceptFiles(hwnd, 1);
            SetWindowPos(
                hwnd,
                above_layer(),
                b.rect.0,
                b.rect.1,
                b.rect.2,
                b.rect.3,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        hwnd
    }

    #[allow(dead_code)]
    pub struct Win {
        pub zone: u64,
        pub hwnd: Hwnd,
        pub rect: (i32, i32, i32, i32),
        pub colours: isize,
        pub title: String,
        pub key: String,
        pub alpha: u8,
    }

    pub struct ZoneBox {
        pub zone: u64,
        /// Bildschirmpixel: links, oben, Breite, Höhe.
        pub rect: (i32, i32, i32, i32),
        pub title: String,
        /// `0x00RRGGBB`
        pub body: u32,
        /// `0x00RRGGBB`
        pub frame: u32,
        pub items: Vec<DeskItem>,
        /// Symbolkante in physischen Pixeln.
        pub icon: i32,
        /// Spalten im Raster.
        pub cols: i32,
        /// Titelhöhe in physischen Pixeln.
        pub title_h: i32,
        /// Zellenhöhe in physischen Pixeln.
        pub cell_h: i32,
        pub labels: bool,
        pub show_counts: bool,
        pub title_mode: u8,
        pub group: String,
        pub tabs: Vec<(u64, String)>,
        pub border: i32,
        pub alpha: u8,
        pub collapsed: bool,
    }

    fn meta_for(b: &ZoneBox) -> Meta {
        Meta {
            zone: b.zone,
            title: b.title.clone(),
            items: b.items.clone(),
            icon: b.icon,
            cols: b.cols,
            title_h: b.title_h,
            cell_h: b.cell_h,
            labels: b.labels,
            title_mode: b.title_mode,
            hovered: false,
            group: b.group.clone(),
            tabs: b.tabs.clone(),
            border: b.border,
            collapsed: b.collapsed,
        }
    }

    fn key_for(b: &ZoneBox) -> String {
        let mut s = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|",
            b.title,
            b.icon,
            b.cols,
            b.title_h,
            b.cell_h,
            b.labels,
            b.show_counts,
            b.title_mode,
            b.group,
            b.border
        );
        for (id, title) in &b.tabs {
            s.push_str(&format!("{}:{}|", id, title));
        }
        for it in &b.items {
            s.push_str(&it.path);
            s.push('\u{1}');
        }
        s
    }

    /// Gleicht die Kindfenster mit den Zonen ab. `false` = kein Empfänger.
    pub fn sync(wins: &mut Vec<Win>, boxes: &[ZoneBox]) -> bool {
        ensure_class();

        // Aktive Registerkarte je Tab-Gruppe bestimmen; neue Gruppen starten
        // mit ihrer ersten Box.
        let actives: HashMap<String, u64> = {
            let mut firsts: HashMap<String, u64> = HashMap::new();
            for b in boxes {
                if !b.group.is_empty() {
                    firsts.entry(b.group.clone()).or_insert(b.zone);
                }
            }
            let mut active = ACTIVE_GROUPS
                .get_or_init(|| Mutex::new(HashMap::new()))
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for (group, first) in &firsts {
                let valid = active.get(group).map_or(false, |id| {
                    boxes
                        .iter()
                        .any(|b| b.group == *group && b.zone == *id)
                });
                if !valid {
                    active.insert(group.clone(), *first);
                }
            }
            active.clone()
        };

        wins.retain(|w| {
            let keep = boxes.iter().any(|b| b.zone == w.zone);
            if !keep {
                unsafe { DestroyWindow(w.hwnd) };
                forget_meta(w.hwnd);
            }
            keep
        });

        let mut ok = true;
        let dragging = is_dragging();
        for b in boxes {
            let col = pack(b.body, b.frame);
            let key = key_for(b);
            if let Some(w) = wins.iter_mut().find(|w| w.zone == b.zone) {
                if unsafe { IsWindow(w.hwnd) } == 0 {
                    // Explorer hat neu gestartet: neu anlegen.
                    w.hwnd = unsafe { create(b) };
                    if w.hwnd == 0 {
                        ok = false;
                    } else {
                        // Nach einem Explorer-Neustart fehlten Farbe und erster Anstrich.
                        unsafe { SetPropW(w.hwnd, wide(COL_PROP).as_ptr(), col) };
                        set_meta(w.hwnd, meta_for(b));
                        unsafe { InvalidateRect(w.hwnd, std::ptr::null(), 1) };
                    }
                    w.rect = b.rect;
                    w.colours = col;
                    w.title = b.title.clone();
                    w.key = key;
                    w.alpha = b.alpha;
                    continue;
                }
                if w.rect != b.rect && !dragging {
                    unsafe {
                        SetWindowPos(
                            w.hwnd,
                            0,
                            b.rect.0,
                            b.rect.1,
                            b.rect.2,
                            b.rect.3,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW | 0x0004,
                        )
                    };
                    w.rect = b.rect;
                }
                if w.colours != col || w.key != key {
                    unsafe {
                        SetPropW(w.hwnd, wide(COL_PROP).as_ptr(), col);
                        set_meta(w.hwnd, meta_for(b));
                        InvalidateRect(w.hwnd, std::ptr::null(), 1);
                    }
                    w.colours = col;
                    w.title = b.title.clone();
                    w.key = key;
                }
            } else {
                let hwnd = unsafe { create(b) };
                if hwnd != 0 {
                    unsafe { SetPropW(hwnd, wide(COL_PROP).as_ptr(), col) };
                    set_meta(hwnd, meta_for(b));
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 1) };
                    wins.push(Win {
                        zone: b.zone,
                        hwnd,
                        rect: b.rect,
                        colours: col,
                        title: b.title.clone(),
                        key,
                        alpha: b.alpha,
                    });
                } else {
                    ok = false;
                }
            }
            let visible = b.group.is_empty() || actives.get(&b.group) == Some(&b.zone);
            if let Some(w) = wins.iter().find(|w| w.zone == b.zone) {
                unsafe { ShowWindow(w.hwnd, if visible { SW_SHOW } else { SW_HIDE }) };
            }
        }
        ok
    }

    /// Alle Kindfenster wieder abräumen (Desktop so verlassen, wie er war).
    pub fn hide_all(wins: &mut Vec<Win>) {
        for w in wins.drain(..) {
            unsafe { DestroyWindow(w.hwnd) };
            forget_meta(w.hwnd);
        }
        set_desktop_icons_visible(true);
    }

    fn class_name(hwnd: Hwnd) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    pub fn itop_running() -> bool {
        unsafe {
            let shell = GetShellWindow();
            if shell == 0 {
                return false;
            }
            let mut def = GetWindow(shell, 5);
            while def != 0 && class_name(def) != "SHELLDLL_DefView" {
                def = GetWindow(def, 2);
            }
            if def == 0 {
                return false;
            }
            let mut child = GetWindow(def, 5);
            while child != 0 {
                if class_name(child) == "TMainBox" {
                    return true;
                }
                child = GetWindow(child, 2);
            }
            false
        }
    }

    fn desktop_listview() -> Hwnd {
        unsafe {
            let shell = GetShellWindow();
            if shell == 0 {
                return 0;
            }
            let mut def = GetWindow(shell, 5); // GW_CHILD
            while def != 0 && class_name(def) != "SHELLDLL_DefView" {
                def = GetWindow(def, 2); // GW_HWNDNEXT
            }
            if def == 0 {
                return 0;
            }
            let mut child = GetWindow(def, 5);
            while child != 0 {
                if class_name(child) == "SysListView32" {
                    return child;
                }
                child = GetWindow(child, 2);
            }
            0
        }
    }

    /// Blendet die echten Desktop-Symbole aus oder ein. Die Boxen zeichnen
    /// die Symbole dann selbst; so entstehen keine Doppelungen.
    pub fn set_desktop_icons_visible(visible: bool) {
        let list = desktop_listview();
        if list != 0 {
            unsafe { ShowWindow(list, if visible { SW_SHOW } else { SW_HIDE }) };
            ICONS_HIDDEN.store(!visible, Ordering::Relaxed);
        }
    }

    /// Tray: Boxen ausblenden -> echte Symbole zurückholen.
    pub fn show_icons() {
        set_desktop_icons_visible(true);
    }

    /// Tray: Boxen einblenden -> echte Symbole nur ausblenden, wenn die App
    /// sie zuvor selbst verwaltet hat.
    pub fn hide_icons_if_managed() {
        if ICONS_HIDDEN.load(Ordering::Relaxed) {
            set_desktop_icons_visible(false);
        }
    }
}

#[cfg(not(windows))]
mod desk {
    /// Platzhalter: der Desktop-Empfänger ist eine Windows-Sache.
    #[allow(dead_code)]
    pub struct Win {
        pub zone: u64,
        pub hwnd: isize,
        pub rect: (i32, i32, i32, i32),
        pub colours: isize,
        pub title: String,
        pub key: String,
        pub alpha: u8,
    }

    #[derive(Clone)]
    pub struct DeskItem {
        pub name: String,
        pub path: String,
        /// Ordner erhalten in der Box ein eigenes, färbbares Symbol.
        pub folder: bool,
        /// `0x00RRGGBB`; 0 = System-Symbol des Explorers.
        pub color: u32,
    }

    pub struct ZoneBox {
        pub zone: u64,
        pub rect: (i32, i32, i32, i32),
        pub title: String,
        pub body: u32,
        pub frame: u32,
        pub items: Vec<DeskItem>,
        pub icon: i32,
        pub cols: i32,
        pub title_h: i32,
        pub cell_h: i32,
        pub labels: bool,
        pub show_counts: bool,
        pub title_mode: u8,
        pub group: String,
        pub tabs: Vec<(u64, String)>,
        pub border: i32,
        pub alpha: u8,
        pub collapsed: bool,
    }

    pub fn sync(_wins: &mut Vec<Win>, _boxes: &[ZoneBox]) -> bool {
        false
    }

    pub fn take_moves() -> Vec<(u64, i32, i32)> {
        Vec::new()
    }

    pub fn take_sizes() -> Vec<(u64, i32, i32)> {
        Vec::new()
    }

    pub fn take_drops() -> Vec<(u64, Vec<String>)> {
        Vec::new()
    }

    pub fn hide_all(_wins: &mut Vec<Win>) {}

    pub fn set_desktop_icons_visible(_visible: bool) {}

    pub fn set_transparency(_value: u8) {}

    pub fn ensure_layer(_scale: f32) -> isize {
        0
    }
    pub fn sync_layer(_items: &[DeskItem], _scale: f32) {}
    pub fn invalidate_layer() {}
    pub fn destroy_layer() {}
    pub fn above_layer() -> isize {
        0
    }
    pub fn layer_origin() -> (i32, i32) {
        (0, 0)
    }
    pub fn take_desk_to_box() -> Vec<(String, u64, usize)> {
        Vec::new()
    }

    pub fn show_icons() {}

    pub fn hide_icons_if_managed() {}

    pub fn itop_running() -> bool {
        false
    }
}

#[cfg(target_os = "windows")]
fn single_instance() -> bool {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attr: *mut std::ffi::c_void, owner: i32, name: *const u16) -> isize;
        fn GetLastError() -> u32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: isize, text: *const u16, title: *const u16, flags: u32) -> i32;
    }
    // Prüft den neuen und den alten Mutex: So wird auch eine noch laufende
    // alte Version erkannt, bevor der Datenordner migriert wird.
    let held = |name: &str| {
        let name: Vec<u16> = std::ffi::OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 1, name.as_ptr()) };
        handle != 0 && unsafe { GetLastError() } == 183
    };
    if held("EasyDesk_SingleInstance") || held("iEasyDesk_SingleInstance") {
        let text: Vec<u16> =
            "EasyDesk läuft bereits.\n\nBitte die laufende Instanz im Tray-Menü (oder \
             Task-Manager) beenden und diese EXE erneut starten."
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
        let title: Vec<u16> = "EasyDesk"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe { MessageBoxW(0, text.as_ptr(), title.as_ptr(), 0x0000_0040) };
        false
    } else {
        true
    }
}

#[cfg(not(target_os = "windows"))]
fn single_instance() -> bool {
    true
}

/// Sucht ein Fenster einer anderen laufenden EasyDesk-Instanz. Fängt den
/// Fall ab, dass der Mutex (z. B. nach einem Absturz oder Update) nicht greift:
/// zwei Instanzen würden ihre Boxen übereinander zeichnen und flackern.
#[cfg(target_os = "windows")]
fn other_instance() -> Option<isize> {
    use std::sync::atomic::{AtomicIsize, Ordering};
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: extern "system" fn(isize, isize) -> i32, lp: isize) -> i32;
        fn GetClassNameW(h: isize, buf: *mut u16, len: i32) -> i32;
        fn GetWindowTextW(h: isize, buf: *mut u16, len: i32) -> i32;
        fn GetWindowThreadProcessId(h: isize, pid: *mut u32) -> u32;
        fn ShowWindow(h: isize, cmd: i32) -> i32;
        fn SetForegroundWindow(h: isize) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
    }
    static OTHER_PID: AtomicIsize = AtomicIsize::new(0);
    static MAIN: AtomicIsize = AtomicIsize::new(0);
    extern "system" fn find(h: isize, _: isize) -> i32 {
        let mut cn = [0u16; 64];
        let n = unsafe { GetClassNameW(h, cn.as_mut_ptr(), cn.len() as i32) };
        if n <= 0 {
            return 1;
        }
        let class = String::from_utf16_lossy(&cn[..n as usize]);
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
        if pid == 0 || pid == unsafe { GetCurrentProcessId() } {
            return 1;
        }
        if class == "ZonenKind" || class == "WidgetKind" {
            OTHER_PID.store(pid as isize, Ordering::Relaxed);
        }
        if class == "Window Class" {
            let mut title = [0u16; 128];
            let tn = unsafe { GetWindowTextW(h, title.as_mut_ptr(), title.len() as i32) };
            if tn > 0 {
                let t = String::from_utf16_lossy(&title[..tn as usize]);
                if t == "EasyDesk" || t == "iEasyDesk" {
                    MAIN.store(h as isize, Ordering::Relaxed);
                }
            }
        }
        1
    }
    unsafe { EnumWindows(find, 0) };
    if OTHER_PID.load(Ordering::Relaxed) != 0 {
        let main = MAIN.load(Ordering::Relaxed);
        if main != 0 {
            unsafe {
                ShowWindow(main, 9); // SW_RESTORE
                SetForegroundWindow(main);
            }
        }
        return Some(OTHER_PID.load(Ordering::Relaxed));
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn other_instance() -> Option<isize> {
    None
}

// ---------------------------------------------------------------------------
// Fensterstart: mittig im Arbeitsbereich, nie unter den Bildschirmrand
// ---------------------------------------------------------------------------

const WINDOW_DEFAULT_W: f32 = 1100.0;
const WINDOW_DEFAULT_H: f32 = 760.0;
const WINDOW_MIN_W: f32 = 560.0;
const WINDOW_MIN_H: f32 = 400.0;
/// Sicherheitsabstand zum Arbeitsbereich (Taskleiste, Fensterrahmen).
const WINDOW_MARGIN: f32 = 12.0;
/// Konservative Schätzung für den nativen Rahmen in logischen Punkten.
const WINDOW_FRAME_W_ESTIMATE: f32 = 16.0;
const WINDOW_FRAME_H_ESTIMATE: f32 = 48.0;

/// Startgröße und -position des Einstellungsfensters. Der Wert wird aus dem
/// Arbeitsbereich des Primärmonitors und der System-DPI berechnet, damit das
/// Fenster bei 100–250 % Skalierung vollständig sichtbar und zentriert ist.
#[cfg(windows)]
fn initial_window_placement() -> Option<(f32, f32, f32, f32)> {
    use std::ffi::c_void;

    #[repr(C)]
    struct WRect {
        l: i32,
        t: i32,
        r: i32,
        b: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(
            action: u32,
            param: u32,
            data: *mut c_void,
            winini: u32,
        ) -> i32;
        fn GetDpiForSystem() -> u32;
    }

    let mut work = WRect {
        l: 0,
        t: 0,
        r: 0,
        b: 0,
    };
    const SPI_GETWORKAREA: u32 = 0x0030;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut work as *mut WRect as *mut c_void,
            0,
        )
    };
    if ok == 0 {
        return None;
    }
    let dpi = unsafe { GetDpiForSystem() };
    let ppp = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
    let work_w = ((work.r - work.l) as f32 / ppp).max(WINDOW_MIN_W);
    let work_h = ((work.b - work.t) as f32 / ppp).max(WINDOW_MIN_H);
    let work_x = work.l as f32 / ppp;
    let work_y = work.t as f32 / ppp;
    let avail_w = (work_w - WINDOW_MARGIN * 2.0).max(WINDOW_MIN_W);
    let avail_h = (work_h - WINDOW_MARGIN * 2.0).max(WINDOW_MIN_H);
    let inner_w = WINDOW_DEFAULT_W
        .min((avail_w - WINDOW_FRAME_W_ESTIMATE).max(WINDOW_MIN_W))
        .max(WINDOW_MIN_W);
    let inner_h = WINDOW_DEFAULT_H
        .min((avail_h - WINDOW_FRAME_H_ESTIMATE).max(WINDOW_MIN_H))
        .max(WINDOW_MIN_H);
    let outer_w = inner_w + WINDOW_FRAME_W_ESTIMATE;
    let outer_h = inner_h + WINDOW_FRAME_H_ESTIMATE;
    let x = work_x + (work_w - outer_w) / 2.0;
    let y = work_y + (work_h - outer_h) / 2.0;
    Some((x, y, inner_w, inner_h))
}

#[cfg(not(windows))]
fn initial_window_placement() -> Option<(f32, f32, f32, f32)> {
    None
}

/// Arbeitsbereich des Monitors, auf dem das Fenster tatsächlich liegt, in
/// egui-Punkten. Wird im ersten Frame zur Korrektur von Multi-Monitor- und
/// DPI-Wechseln benutzt.
#[cfg(windows)]
fn monitor_work_area_logical(ppp: f32, center: egui::Pos2) -> Option<(f32, f32, f32, f32)> {
    crate::desk::monitor_work_area_logical(ppp, center.x, center.y)
}

#[cfg(not(windows))]
fn monitor_work_area_logical(_ppp: f32, _center: egui::Pos2) -> Option<(f32, f32, f32, f32)> {
    None
}

fn main() -> eframe::Result<()> {
    if apply_update_if_requested() {
        return Ok(());
    }
    let mut shot: Option<String> = None;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" | "-s" => {
                i += 1;
                if i < args.len() {
                    shot = Some(args[i].clone());
                }
            }
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            _ => {}
        }
        i += 1;
    }

    if shot.is_none() {
        if !single_instance() {
            return Ok(());
        }
        if other_instance().is_some() {
            return Ok(());
        }
    }
    if shot.is_none() {
        tray::init();
        start_ui_heartbeat();
        #[cfg(target_os = "windows")]
        desk::set_desktop_icons_visible(true);
    }

    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([WINDOW_DEFAULT_W, WINDOW_DEFAULT_H])
        .with_min_inner_size([WINDOW_MIN_W, WINDOW_MIN_H])
        .with_title("EasyDesk");
    if let Some((x, y, w, h)) = initial_window_placement() {
        vp = vp
            .with_position(egui::pos2(x, y))
            .with_inner_size(egui::vec2(w, h));
    }
    if shot.is_some() {
        vp = vp.with_active(false);
        #[cfg(target_os = "windows")]
        {
            vp = vp.with_window_level(egui::viewport::WindowLevel::AlwaysOnBottom);
        }
    }

    let options = eframe::NativeOptions {
        viewport: vp,
        // Fenstergröße/-position nicht merken: das geparkte 1x1-Fenster
        // würde sonst beim nächsten Start die DPI-Erkennung und damit die
        // Boxgrößen verfälschen.
        persist_window: false,
        ..Default::default()
    };

    let shot_for_app = shot.clone();
    let result = eframe::run_native(
        "EasyDesk",
        options,
        Box::new(move |_cc| Box::new(App::new(shot_for_app.clone())) as Box<dyn eframe::App>),
    );
    #[cfg(target_os = "windows")]
    {
        desk::destroy_layer();
        desk::set_desktop_icons_visible(true);
    }
    result
}

fn save_png(path: &str, img: &egui::ColorImage) -> std::io::Result<()> {
    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let file = std::fs::File::create(path)?;
    let w = std::io::BufWriter::new(file);
    let mut enc = png::Encoder::new(w, img.width() as u32, img.height() as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc
        .write_header()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    let mut data = Vec::with_capacity(img.pixels.len() * 4);
    for p in &img.pixels {
        data.extend_from_slice(&p.to_array());
    }
    writer
        .write_image_data(&data)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    Ok(())
}

#[cfg(target_os = "windows")]
/// Zeigt eine Datei im Explorer; bei Ordnern wird der Ordner geöffnet.
fn reveal_in_explorer(path: &str) {
    let p = std::path::Path::new(path);
    let arg = if p.is_dir() || !p.exists() {
        path.to_string()
    } else {
        format!("/select,{path}")
    };
    let _ = std::process::Command::new("explorer").arg(arg).spawn();
}

fn open_path(p: &str) -> bool {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            op: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }
    let file: Vec<u16> = std::ffi::OsStr::new(p)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let ok = unsafe {
        ShellExecuteW(
            0,
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    } > 32;
    // ShellExecute kann bei kaputten Zuordnungen scheitern; explorer öffnet
    // Dateien und Ordner ebenfalls und ist hier der letzte Ausweg.
    if !ok {
        let _ = std::process::Command::new("explorer").arg(p).spawn();
    }
    ok
}

#[cfg(target_os = "windows")]
fn screen_key(ppp: f32) -> String {
    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
    }
    let w = (unsafe { GetSystemMetrics(0) } as f32 / ppp).round() as i32;
    let h = (unsafe { GetSystemMetrics(1) } as f32 / ppp).round() as i32;
    format!("{w}x{h}")
}

#[cfg(not(target_os = "windows"))]
fn screen_key(_ppp: f32) -> String {
    "1920x1080".to_string()
}

#[cfg(target_os = "windows")]
fn monitor_work_area(x: f32, y: f32, ppp: f32) -> (f32, f32, f32, f32) {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    struct Rect {
        l: i32,
        t: i32,
        r: i32,
        b: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        monitor: Rect,
        work: Rect,
        flags: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromPoint(p: Point, flags: u32) -> isize;
        fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
    }
    let mut info = MonitorInfo {
        cb_size: std::mem::size_of::<MonitorInfo>() as u32,
        monitor: Rect {
            l: 0,
            t: 0,
            r: 0,
            b: 0,
        },
        work: Rect {
            l: 0,
            t: 0,
            r: 0,
            b: 0,
        },
        flags: 0,
    };
    let monitor = unsafe {
        MonitorFromPoint(
            Point {
                x: (x * ppp) as i32,
                y: (y * ppp) as i32,
            },
            2, // MONITOR_DEFAULTTONEAREST
        )
    };
    if monitor != 0 && unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
        (
            info.work.l as f32 / ppp,
            info.work.t as f32 / ppp,
            info.work.r as f32 / ppp,
            info.work.b as f32 / ppp,
        )
    } else {
        (0.0, 0.0, 1382.0, 816.0)
    }
}

#[cfg(not(target_os = "windows"))]
fn monitor_work_area(_x: f32, _y: f32, _ppp: f32) -> (f32, f32, f32, f32) {
    (0.0, 0.0, 1920.0, 1080.0)
}

#[cfg(target_os = "windows")]
fn current_wallpaper() -> String {
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, data: *mut std::ffi::c_void, winini: u32) -> i32;
    }
    let mut buf = [0u16; 1024];
    let ok = unsafe {
        SystemParametersInfoW(
            0x0073, // SPI_GETDESKWALLPAPER
            buf.len() as u32,
            buf.as_mut_ptr() as *mut std::ffi::c_void,
            0,
        )
    };
    if ok != 0 {
        let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
        String::from_utf16_lossy(&buf[..n])
    } else {
        String::new()
    }
}

#[cfg(not(target_os = "windows"))]
fn current_wallpaper() -> String {
    String::new()
}

#[cfg(target_os = "windows")]
fn set_wallpaper(path: &str) -> bool {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, data: *mut std::ffi::c_void, winini: u32) -> i32;
    }
    let wide: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let ok = SystemParametersInfoW(
            0x0014, // SPI_SETDESKWALLPAPER
            0,
            wide.as_ptr() as *mut std::ffi::c_void,
            0x0001 | 0x0002, // SPIF_UPDATEINIFILE | SPIF_SENDCHANGE
        ) != 0;
        if ok {
            desk::refresh_wallpaper();
        }
        ok
    }
}

#[cfg(not(target_os = "windows"))]
fn set_wallpaper(_path: &str) -> bool {
    false
}

/// Lädt eine Vorschau des Hintergrundbilds für die Egui-Seite. Die Datei
/// wird auf höchstens 720x450 Pixel verkleinert, damit die Oberfläche auch
/// bei grossen Wallpapern flüssig bleibt.
fn load_wallpaper_preview(path: &str) -> Result<egui::ColorImage, String> {
    let p = Path::new(path);
    if !p.is_file() {
        return Err("Bilddatei nicht gefunden.".to_string());
    }
    let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    if size > 64 * 1024 * 1024 {
        return Err("Bild ist für die Vorschau zu groß (max. 64 MB).".to_string());
    }
    let image = image::open(p).map_err(|e| format!("Vorschau nicht lesbar: {e}"))?;
    let thumb = image.thumbnail(720, 450);
    let rgba = thumb.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        rgba.as_raw(),
    ))
}

#[cfg(target_os = "windows")]
fn set_autostart(enabled: bool) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let exe = std::env::current_exe()?;
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    // Alten Eintrag immer entfernen, damit nach der Umbenennung kein
    // toter Pfad auf iEasyDesk.exe zeigt.
    let _ = std::process::Command::new("reg")
        .args(["delete", key, "/v", "iEasyDesk", "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let status = if enabled {
        let value = format!("\"{}\"", exe.display());
        std::process::Command::new("reg")
            .args([
                "add",
                key,
                "/v",
                "EasyDesk",
                "/t",
                "REG_SZ",
                "/d",
                &value,
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?
    } else {
        std::process::Command::new("reg")
            .args(["delete", key, "/v", "EasyDesk", "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?
    };
    if status.success() {
        Ok(())
    } else if enabled {
        Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            "reg.exe meldete einen Fehler",
        ))
    } else {
        // Beim Ausschalten ist ein bereits fehlender Eintrag kein Fehler.
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
fn set_autostart(_enabled: bool) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "Autostart ist nur unter Windows verfügbar",
    ))
}

#[cfg(not(target_os = "windows"))]
fn open_path(p: &str) -> bool {
    let ok = {
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open").arg(p).spawn().is_ok()
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::process::Command::new("xdg-open").arg(p).spawn().is_ok()
        }
        #[cfg(not(any(target_os = "macos", unix)))]
        {
            false
        }
    };
    ok
}

impl Drop for App {
    fn drop(&mut self) {
        desk::hide_all(&mut self.dwin);
        widgets::hide_all(&mut self.wwin);
        desk::destroy_layer();
        desk::set_desktop_icons_visible(true);
        tray::remove();
    }
}

fn desktop_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let home = std::path::PathBuf::from(home);
        dirs.push(home.join("Desktop"));
        dirs.push(home.join("OneDrive").join("Desktop"));
    }
    if let Some(public) = std::env::var_os("PUBLIC") {
        dirs.push(std::path::PathBuf::from(public).join("Desktop"));
    }
    dirs
}

fn scan_folder(path: &str) -> std::io::Result<Vec<Item>> {
    let rd = std::fs::read_dir(path)?;
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.is_empty() || name.starts_with('.') {
            continue;
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::fs::MetadataExt;
            if let Ok(meta) = entry.metadata() {
                let attrs = meta.file_attributes();
                if attrs & 0x2 != 0 || attrs & 0x4 != 0 {
                    continue;
                }
            }
        }
        items.push(item_from_path(&p));
    }
    items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(items)
}

fn category_for(it: &Item) -> &'static str {
    if matches!(it.kind, ItemKind::Folder) {
        return "Ordner";
    }
    let ext = it
        .name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "lnk" => "Anwendungen",
        "url" | "html" | "htm" => "Weblinks",
        "exe" | "msi" | "bat" | "cmd" | "com" => "Programme",
        "pdf" | "doc" | "docx" | "txt" | "md" | "rtf" | "odt" | "xls" | "xlsx"
        | "ppt" | "pptx" | "csv" => "Dokumente",
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" => "Bilder",
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" => "Videos",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" => "Musik",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" => "Archive",
        _ => "Sonstiges",
    }
}

/// Grobe, aber nachvollziehbare Gruppierung für "Desktop organisieren".
/// Bewusst regelbasiert: Das klappt auch ohne Modell und ist reproduzierbar.
fn shortcut_group(name: &str) -> &'static str {
    let n = name.to_lowercase();
    // Büro zuerst, damit "PDF24 Launcher" nicht als Spiel endet.
    if [
        "word", "excel", "powerpoint", "onenote", "acrobat", "pdf", "deepl", "libreoffice",
        "office", "obsidian", "notion", "evernote", "rechnung", "dokument",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return "Büro";
    }
    if [
        "teamviewer", "anydesk", "remote", "vpn", "backup", "antivirus", "defender", "anyburn",
        "system", "tool", "download", "bildschirm", "monitor", "treiber", "driver", "screen",
        "wise care",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return "System & Tools";
    }
    if [
        "steam", "epic", "battle.net", "battlenet", "gog", "ubisoft", "riot", "minecraft",
        "xbox", "playstation", "nintendo", "game", "spiel", "launcher", "beamng", "hogwarts",
        "marvel", "spider-man", "retroarch", "artcraft",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return "Spiele";
    }
    if [
        "chrome", "edge", "firefox", "opera", "brave", "duckduckgo", "vivaldi", "browser",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return "Browser";
    }
    if [
        "blender", "fusion", "freecad", "autocad", "photoshop", "gimp", "krita", "inkscape",
        "illustrator", "3d", "grafik", "render", "cad", "bambu", "unity",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return "Grafik & 3D";
    }
    if [
        "discord", "teams", "zoom", "slack", "skype", "whatsapp", "telegram", "outlook", "mail",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return "Kommunikation";
    }
    "Programme"
}

fn merge_group(
    groups: &mut Vec<(String, Vec<String>)>,
    title: String,
    paths: Vec<String>,
) {
    if paths.is_empty() {
        return;
    }
    if let Some(g) = groups
        .iter_mut()
        .find(|(t, _)| t.eq_ignore_ascii_case(&title))
    {
        g.1.extend(paths);
    } else {
        groups.push((title, paths));
    }
}

fn smart_desktop_groups_for(
    desk: &[Item],
    ws: &Workspace,
) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let mut category: Vec<(String, Vec<String>)> = Vec::new();
    for it in desk {
        // Explizite Regeln und Namenstreffer haben Vorrang. Die breite
        // Kategorie-Zuordnung würde sonst z. B. eine vorhandene Box
        // "Programme" alle Shortcuts einsammeln lassen.
        let suggested = suggest_zone_for(it, ws);
        let explicit = suggested
            .as_ref()
            .map(|(_, _, reason)| {
                reason.starts_with("Regel") || reason == "Name passt zum Box-Titel"
            })
            .unwrap_or(false);
        if explicit {
            let (_, title, _) = suggested.unwrap();
            merge_group(&mut groups, title, vec![it.path.clone()]);
        } else {
            merge_group(
                &mut category,
                smart_group_for(it).to_string(),
                vec![it.path.clone()],
            );
        }
    }
    // Einzelne Kategorien würden viele winzige Boxen erzeugen. Sie landen
    // gesammelt in "Sonstiges"; größere Kategorien bleiben eigenständig.
    let mut singles: Vec<String> = Vec::new();
    for (title, paths) in category {
        let has_target = ws
            .zones
            .iter()
            .any(|z| z.portal.trim().is_empty() && z.title.eq_ignore_ascii_case(&title));
        if paths.len() >= 2 || has_target {
            merge_group(&mut groups, title, paths);
        } else {
            singles.extend(paths);
        }
    }
    if !singles.is_empty() {
        merge_group(&mut groups, "Sonstiges".to_string(), singles);
    }
    groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    groups
}

fn smart_group_for(it: &Item) -> &'static str {
    if it.kind == ItemKind::Folder {
        return "Ordner";
    }
    let ext = it
        .name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    if matches!(ext.as_str(), "lnk" | "exe" | "url" | "html" | "htm") {
        let group = shortcut_group(&it.name);
        if group != "Programme" {
            return group;
        }
    }
    match ext.as_str() {
        "lnk" | "exe" => "Programme",
        "url" | "html" | "htm" => "Weblinks",
        "pdf" | "doc" | "docx" | "txt" | "md" | "rtf" | "odt" | "xls" | "xlsx" | "ppt"
        | "pptx" | "csv" => "Dokumente",
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" => "Bilder",
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" => "Videos",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" => "Musik",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" => "Archive",
        _ => "Sonstiges",
    }
}

fn rects_overlap_f(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
}

fn file_contains_text(path: &str, needle: &str) -> bool {
    let p = std::path::Path::new(path);
    if !p.is_file() {
        return false;
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(
        ext.as_str(),
        "txt" | "md" | "csv" | "json" | "log" | "ini" | "html" | "htm" | "xml" | "rtf"
    ) {
        return false;
    }
    if std::fs::metadata(p).map(|m| m.len() > 2 * 1024 * 1024).unwrap_or(true) {
        return false;
    }
    std::fs::read(p)
        .map(|bytes| String::from_utf8_lossy(&bytes).to_lowercase().contains(needle))
        .unwrap_or(false)
}

fn ellipsize(s: &str, max_chars: usize) -> String {
    let n = s.chars().count();
    if n <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('\u{2026}');
    out
}

#[derive(Clone)]
struct ZL {
    id: u64,
    rect: Rect,
    title: Rect,
    grip: Rect,
    items: Vec<Rect>,
    locked: bool,
}

enum Drag {
    Zone {
        id: u64,
    },
    Resize {
        id: u64,
        start_w: f32,
        start_x: f32,
    },
    Item {
        from: u64,
        index: usize,
        pos: Pos2,
    },
}

struct CtxMenu {
    pos: Pos2,
    zone: Option<u64>,
    item: Option<(u64, usize)>,
}

/// Aktionen aus der Ordnerverwaltung auf der Boxen-Seite.
enum FolderUiAction {
    New,
    Open(String),
    Rename(usize),
    Remove(usize),
    Color(usize, u32),
}

/// Farbpunkt eines Ordners. Ein Klick wechselt zyklisch durch die Palette;
/// die ausführliche Auswahl steht im Menü "Farbe" bereit.
fn folder_color_dot(
    ui: &mut egui::Ui,
    idx: usize,
    color: u32,
    action: &mut Option<FolderUiAction>,
) {
    let current = if color == 0 {
        parse_color("#D9A441", 0)
    } else {
        color
    };
    let (r, g, b) = color_rgb(current);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::click());
    ui.painter()
        .circle_filled(rect.center(), 8.0, Color32::from_rgb(r, g, b));
    if color == 0 {
        ui.painter().circle_stroke(
            rect.center(),
            8.0,
            Stroke::new(1.0_f32, TEXT_DIM),
        );
    }
    let resp = resp.on_hover_text("Farbe wechseln");
    if resp.clicked() {
        let next = if color == 0 {
            folder_palette_color(0)
        } else {
            let pos = FOLDER_PALETTE
                .iter()
                .position(|(_, v)| parse_color(v, 0) == color);
            match pos {
                Some(i) if i + 1 < FOLDER_PALETTE.len() => folder_palette_color(i + 1),
                _ => 0,
            }
        };
        *action = Some(FolderUiAction::Color(idx, next));
    }
}

/// Farbauswahl im Dropdown. Die Farben sind zusätzlich benannt, damit die
/// Auswahl nicht allein von der Farbwahrnehmung abhängt.
fn folder_color_menu(
    ui: &mut egui::Ui,
    idx: usize,
    action: &mut Option<FolderUiAction>,
) {
    ui.horizontal_wrapped(|ui| {
        for (i, (label, value)) in FOLDER_PALETTE.iter().enumerate() {
            let rgb = parse_color(value, 0);
            let (rr, gg, bb) = color_rgb(rgb);
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::click());
            ui.painter().rect_filled(
                rect,
                Rounding::same(4.0),
                Color32::from_rgb(rr, gg, bb),
            );
            if resp.on_hover_text(*label).clicked() {
                *action = Some(FolderUiAction::Color(idx, folder_palette_color(i)));
                ui.close_menu();
            }
        }
    });
    if ui.button("Standardfarbe (System-Symbol)").clicked() {
        *action = Some(FolderUiAction::Color(idx, 0));
        ui.close_menu();
    }
}

/// Eine Zeile der Ordnerverwaltung. In der breiten Ansicht sind Name und
/// Aktionen festen Spalten zugeordnet, damit die Liste ruhig und vergleichbar
/// bleibt; in der schmalen Ansicht bricht die Zeile um.
fn folder_manager_row(
    ui: &mut egui::Ui,
    idx: usize,
    name: &str,
    path: &str,
    color: u32,
    wide: bool,
    action: &mut Option<FolderUiAction>,
) {
    folder_color_dot(ui, idx, color, action);
    let label = egui::Label::new(
        egui::RichText::new(ellipsize(name, 30))
            .size(12.0)
            .color(TEXT),
    )
    .truncate(true);
    if wide {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(180.0, 18.0), Sense::hover());
        ui.painter().text(
            egui::pos2(rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            ellipsize(name, 28),
            FontId::proportional(12.0),
            TEXT,
        );
        resp.on_hover_text(path);
        if ui.button("Öffnen").clicked() {
            *action = Some(FolderUiAction::Open(path.to_string()));
        }
        if ui.button("Umbenennen").clicked() {
            *action = Some(FolderUiAction::Rename(idx));
        }
        ui.menu_button("Farbe", |ui| folder_color_menu(ui, idx, action));
        if ui
            .button("Entfernen")
            .on_hover_text("Verschiebt den Ordner samt Inhalt auf den Desktop; nichts wird gelöscht.")
            .clicked()
        {
            *action = Some(FolderUiAction::Remove(idx));
        }
    } else {
        ui.add(label).on_hover_text(path);
        if ui.small_button("Öffnen").clicked() {
            *action = Some(FolderUiAction::Open(path.to_string()));
        }
        if ui.small_button("Umbenennen").clicked() {
            *action = Some(FolderUiAction::Rename(idx));
        }
        ui.menu_button("Farbe", |ui| folder_color_menu(ui, idx, action));
        if ui
            .small_button("Entfernen")
            .on_hover_text("Verschiebt den Ordner samt Inhalt auf den Desktop; nichts wird gelöscht.")
            .clicked()
        {
            *action = Some(FolderUiAction::Remove(idx));
        }
    }
}

// ---------------------------------------------------------------------------
// Aufräum-Assistent
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct CleanupFile {
    name: String,
    path: String,
    size: u64,
    is_dir: bool,
    modified: Option<u64>,
    zone: Option<u64>,
    zone_title: String,
    missing: bool,
}

#[derive(Clone)]
struct CleanupDup {
    size: u64,
    exact: bool,
    files: Vec<CleanupFile>,
}

#[derive(Clone)]
struct CleanupSuggestion {
    item: Item,
    zone: u64,
    zone_title: String,
    reason: String,
}

// ---------------------------------------------------------------------------
// Duplikatsuche über ganze Laufwerke
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct DriveChoice {
    root: String,
    /// Beschriftung inkl. Volumename und Größe, z. B.
    /// `C: (System, 1,2 TB frei von 2,0 TB)`.
    label: String,
    is_fixed: bool,
    selected: bool,
}

#[derive(Clone)]
struct DriveDupFile {
    name: String,
    path: String,
    size: u64,
    modified: Option<u64>,
}

#[derive(Clone)]
struct DriveDupGroup {
    size: u64,
    /// Vollständig gehasht (kleine Dateien) statt nur Kopf/Ende.
    exact: bool,
    files: Vec<DriveDupFile>,
    /// Index der Datei, die nicht verschoben/gelöscht wird.
    keep: usize,
}

#[derive(Clone)]
struct DriveDupReport {
    roots: Vec<String>,
    groups: Vec<DriveDupGroup>,
    scanned: usize,
    candidates: usize,
    compared: usize,
    errors: usize,
    limited: bool,
    cancelled: bool,
    elapsed_secs: u64,
    min_size: u64,
}

#[derive(Clone)]
struct DriveScanProgress {
    phase: String,
    current: String,
    scanned: usize,
    candidates: usize,
    hashed: usize,
    groups: usize,
    bytes: u64,
    started: Instant,
}

#[derive(Clone)]
struct DriveMovePlan {
    keep_path: String,
    /// Anzeigename der behaltenen Datei (für den Gruppenordner).
    name: String,
    category: String,
    size: u64,
    /// Alle Dateien dieser Gruppe außer der behaltenen.
    files: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DriveDupAction {
    Collect,
    Recycle,
}

// ---------------------------------------------------------------------------
// GitHub-Updateprüfung
// ---------------------------------------------------------------------------

const UPDATE_REPO: &str = "mlnc21/EasyDesk";
const UPDATE_API: &str =
    "https://api.github.com/repos/mlnc21/EasyDesk/releases/latest";
const UPDATE_CHECK_INTERVAL: u64 = 24 * 60 * 60;
const UPDATE_MAX_BYTES: u64 = 120 * 1024 * 1024;

#[derive(Clone)]
struct UpdateInfo {
    version: String,
    tag: String,
    html_url: String,
    notes: String,
    exe_url: String,
    sha_url: String,
    asset_size: u64,
    published_at: String,
}

#[derive(Clone)]
struct UpdateReady {
    version: String,
    tag: String,
    path: PathBuf,
    sha256: String,
}

#[derive(Clone)]
struct DriveMoveProgress {
    phase: String,
    current: String,
    done: usize,
    total: usize,
    moved: usize,
    skipped: usize,
    errors: usize,
    backed_up: usize,
    bytes: u64,
}

#[derive(Clone)]
struct DriveMoveReport {
    mode: DriveDupAction,
    target: String,
    moved: usize,
    skipped: usize,
    errors: usize,
    cancelled: bool,
    /// Quellpfade, die erfolgreich verschoben oder recycelt wurden.
    done_paths: Vec<String>,
    failures: Vec<String>,
    /// Sicherungsordner der Aktion (enthält manifest.json/-jsonl).
    backup_dir: String,
    backed_up: usize,
    backup_bytes: u64,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct DriveBackupEntry {
    original: String,
    backup: String,
    size: u64,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct DriveBackupManifest {
    version: u32,
    created: String,
    mode: String,
    entries: Vec<DriveBackupEntry>,
}

#[derive(Clone)]
struct DriveRestoreProgress {
    current: String,
    done: usize,
    total: usize,
    restored: usize,
    skipped: usize,
    errors: usize,
}

#[derive(Clone)]
struct DriveRestoreReport {
    manifest: String,
    restored: usize,
    skipped: usize,
    errors: usize,
    cancelled: bool,
    failures: Vec<String>,
}

#[derive(Clone)]
struct CommandPlan {
    description: String,
    actions: Vec<PaletteAction>,
}

#[derive(Clone)]
enum PaletteAction {
    Search(String),
    DocumentSearch(String),
    SortZone { zone: u64, key: u8 },
    ToggleZone(u64),
    ShowZone(u64),
    CreateBox(String),
    RenameZone { zone: u64, name: String },
    OpenCleanup,
    OpenAi,
    AutoOrganize { groups: Vec<(String, Vec<String>)> },
    Arrange,
    MoveItem { path: String, zone: u64 },
    Help,
}

fn strip_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(s[prefix.len()..].trim())
    } else {
        None
    }
}

fn split_ci_last<'a>(s: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    let lower = s.to_lowercase();
    let i = lower.rfind(sep)?;
    let a = s.get(..i)?.trim();
    let b = s.get(i + sep.len()..)?.trim();
    Some((a, b))
}

fn resolve_zone(ws: &Workspace, name: &str) -> Result<u64, String> {
    let n = name.trim().trim_matches('"').trim_matches('\'');
    if let Ok(id) = n.parse::<u64>() {
        if ws.zones.iter().any(|z| z.id == id) {
            return Ok(id);
        }
    }
    ws.zones
        .iter()
        .find(|z| z.title.eq_ignore_ascii_case(n))
        .map(|z| z.id)
        .ok_or_else(|| {
            let titles: Vec<String> = ws.zones.iter().map(|z| format!("\u{201E}{}\u{201C}", z.title)).collect();
            if titles.is_empty() {
                "Es gibt noch keine Box.".to_string()
            } else {
                format!("Box nicht gefunden. Vorhanden: {}", titles.join(", "))
            }
        })
}

fn sort_key_for(text: &str) -> Option<u8> {
    let s = text.trim().to_lowercase();
    match s.as_str() {
        "name" | "name a-z" | "a-z" | "alphabetisch" => Some(1),
        "name z-a" | "z-a" => Some(5),
        "typ" | "type" | "dateityp" => Some(2),
        "datum" | "zuletzt geändert" | "zuletzt geaendert" | "geändert" | "geaendert"
        | "date" => Some(3),
        "manuell" | "manual" => Some(0),
        _ => None,
    }
}

fn find_item_path(ws: &Workspace, desk: &[Item], query: &str) -> Option<String> {
    let q = query.trim().trim_matches('"').trim_matches('\'');
    if q.is_empty() {
        return None;
    }
    let lower = q.to_lowercase();
    let mut contains: Option<String> = None;
    for z in &ws.zones {
        for it in &z.items {
            if it.name.eq_ignore_ascii_case(q) {
                return Some(it.path.clone());
            }
            if contains.is_none() && it.name.to_lowercase().contains(&lower) {
                contains = Some(it.path.clone());
            }
        }
    }
    for it in desk {
        if it.name.eq_ignore_ascii_case(q) {
            return Some(it.path.clone());
        }
        if contains.is_none() && it.name.to_lowercase().contains(&lower) {
            contains = Some(it.path.clone());
        }
    }
    contains
}

fn parse_builtin_command(
    input: &str,
    ws: &Workspace,
    desk: &[Item],
) -> Result<CommandPlan, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("Bitte einen Befehl eingeben. Mit \u{201E}Hilfe\u{201C} werden alle Befehle angezeigt.".to_string());
    }
    let lower = s.to_lowercase();
    if matches!(lower.as_str(), "hilfe" | "help" | "?" | "befehle") {
        return Ok(CommandPlan {
            description: "Befehlsübersicht".to_string(),
            actions: vec![PaletteAction::Help],
        });
    }
    if matches!(
        lower.as_str(),
        "räume auf"
            | "raeume auf"
            | "aufräumen"
            | "aufraeumen"
            | "aufräumen öffnen"
            | "aufraeumen oeffnen"
    ) {
        return Ok(CommandPlan {
            description: "Aufräum-Assistent öffnen".to_string(),
            actions: vec![PaletteAction::OpenCleanup],
        });
    }
    let wants_desktop_auto = (lower.contains("boxen")
        && (lower.contains("sinnvoll") || lower.contains("desktop")))
        || (lower.contains("desktop")
            && (lower.contains("sortiere")
                || lower.contains("organisiere")
                || lower.contains("aufräumen")
                || lower.contains("aufraeumen")
                || lower.contains("räume")
                || lower.contains("raeume")))
        || (lower.contains("symbole") && lower.contains("sortiere"));
    if wants_desktop_auto {
        return Ok(CommandPlan {
            description: "Desktop in sinnvolle Boxen sortieren".to_string(),
            actions: vec![PaletteAction::AutoOrganize { groups: Vec::new() }],
        });
    }
    if matches!(
        lower.as_str(),
        "ki" | "ki einstellungen" | "ki-assistent" | "assistent einstellen"
    ) {
        return Ok(CommandPlan {
            description: "KI-Einstellungen öffnen".to_string(),
            actions: vec![PaletteAction::OpenAi],
        });
    }
    if matches!(
        lower.as_str(),
        "ordne boxen an"
            | "boxen anordnen"
            | "ordne alles an"
            | "aufräumen anordnen"
            | "aufraeumen anordnen"
    ) {
        return Ok(CommandPlan {
            description: "Boxen überlappungsfrei anordnen".to_string(),
            actions: vec![PaletteAction::Arrange],
        });
    }
    if let Some(q) = strip_ci(s, "finde dokumente ")
        .or_else(|| strip_ci(s, "suche dokumente "))
        .or_else(|| strip_ci(s, "finde unterlagen "))
        .or_else(|| strip_ci(s, "suche unterlagen "))
        .or_else(|| strip_ci(s, "finde dateien "))
        .or_else(|| strip_ci(s, "suche dateien "))
        .or_else(|| strip_ci(s, "wo liegt "))
        .or_else(|| strip_ci(s, "wo ist "))
        .or_else(|| strip_ci(s, "wo sind "))
    {
        let q = q
            .trim()
            .trim_start_matches("zu ")
            .trim_start_matches("nach ")
            .trim_end_matches(|c: char| matches!(c, '.' | '?' | '!'))
            .trim();
        if q.is_empty() {
            return Err("Welche Dokumente sollen gesucht werden?".to_string());
        }
        return Ok(CommandPlan {
            description: format!("Lokale Dokumente suchen: \u{201E}{q}\u{201C}"),
            actions: vec![PaletteAction::DocumentSearch(q.to_string())],
        });
    }
    if let Some(q) = strip_ci(s, "suche ") {
        if q.is_empty() {
            return Err("Nach was soll gesucht werden?".to_string());
        }
        return Ok(CommandPlan {
            description: format!("Suche nach \u{201E}{q}\u{201C}"),
            actions: vec![PaletteAction::Search(q.to_string())],
        });
    }
    if let Some(rest) = strip_ci(s, "zeige box ") {
        let zone = resolve_zone(ws, rest)?;
        return Ok(CommandPlan {
            description: format!("Box {zone} anzeigen"),
            actions: vec![PaletteAction::ShowZone(zone)],
        });
    }
    if let Some(rest) = strip_ci(s, "erstelle box ").or_else(|| strip_ci(s, "neue box ")) {
        let name = rest.trim();
        if name.is_empty() {
            return Err("Wie soll die neue Box heißen?".to_string());
        }
        return Ok(CommandPlan {
            description: format!("Box \u{201E}{name}\u{201C} anlegen"),
            actions: vec![PaletteAction::CreateBox(name.to_string())],
        });
    }
    if let Some(rest) = strip_ci(s, "benenne ") {
        if let Some((old, new)) = split_ci_last(rest, " in ") {
            let zone = resolve_zone(ws, old)?;
            if new.trim().is_empty() {
                return Err("Der neue Name fehlt.".to_string());
            }
            return Ok(CommandPlan {
                description: format!("Box in \u{201E}{}\u{201C} umbenennen", new.trim()),
                actions: vec![PaletteAction::RenameZone {
                    zone,
                    name: new.trim().to_string(),
                }],
            });
        }
        return Err("Form: benenne <Box> in <neuer Name>".to_string());
    }
    if let Some(rest) = strip_ci(s, "klappe ") {
        if let Some(box_name) = strip_ci(rest, "").and_then(|r| {
            r.strip_suffix(" ein")
                .or_else(|| r.strip_suffix(" aus"))
                .or_else(|| r.strip_suffix(" ein."))
                .or_else(|| r.strip_suffix(" aus."))
        }) {
            let zone = resolve_zone(ws, box_name)?;
            return Ok(CommandPlan {
                description: format!("Box {zone} ein-/ausklappen"),
                actions: vec![PaletteAction::ToggleZone(zone)],
            });
        }
        return Err("Form: klappe <Box> ein|aus".to_string());
    }
    if let Some(rest) = strip_ci(s, "sortiere ") {
        if let Some(after) = strip_ci(rest, "alle boxen nach ") {
            let key = sort_key_for(after)
                .ok_or_else(|| "Unbekannte Sortierung. Erlaubt: Name, Typ, Datum, Manuell.".to_string())?;
            let actions: Vec<PaletteAction> = ws
                .zones
                .iter()
                .map(|z| PaletteAction::SortZone { zone: z.id, key })
                .collect();
            if actions.is_empty() {
                return Err("Es gibt noch keine Box.".to_string());
            }
            return Ok(CommandPlan {
                description: format!("Alle {} Boxen sortieren", actions.len()),
                actions,
            });
        }
        if let Some((box_name, key_text)) = split_ci_last(rest, " nach ") {
            let zone = resolve_zone(ws, box_name)?;
            let key = sort_key_for(key_text)
                .ok_or_else(|| "Unbekannte Sortierung. Erlaubt: Name, Typ, Datum, Manuell.".to_string())?;
            return Ok(CommandPlan {
                description: format!("Box {zone} sortieren"),
                actions: vec![PaletteAction::SortZone { zone, key }],
            });
        }
        return Err("Form: sortiere <Box> nach <Name|Typ|Datum|Manuell>".to_string());
    }
    if let Some(rest) = strip_ci(s, "verschiebe ") {
        if let Some((item, box_name)) = split_ci_last(rest, " nach ") {
            let zone = resolve_zone(ws, box_name)?;
            let path = find_item_path(ws, desk, item)
                .ok_or_else(|| format!("Symbol \u{201E}{item}\u{201C} nicht gefunden."))?;
            return Ok(CommandPlan {
                description: format!("{} nach Box {zone} verschieben", ellipsize(&path, 48)),
                actions: vec![PaletteAction::MoveItem { path, zone }],
            });
        }
        return Err("Form: verschiebe <Symbol> nach <Box>".to_string());
    }

    Err("Befehl nicht erkannt. Mit \u{201E}Hilfe\u{201C} werden alle Befehle angezeigt.".to_string())
}

static PALETTE_AI_RESULT: std::sync::Mutex<Option<Result<String, String>>> =
    std::sync::Mutex::new(None);

fn take_ai_result() -> Option<Result<String, String>> {
    match PALETTE_AI_RESULT.lock() {
        Ok(mut g) => g.take(),
        Err(_) => None,
    }
}

fn is_loopback_endpoint(url: &str) -> bool {
    let rest = match url.strip_prefix("http://") {
        Some(r) => r,
        None => return false,
    };
    let authority = rest.split('/').next().unwrap_or("");
    let host = if let Some(rest) = authority.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

#[derive(Deserialize)]
struct AiAction {
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "box", default, alias = "box_title")]
    box_name: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    item: String,
    #[serde(default)]
    query: String,
}

#[derive(Deserialize)]
struct AiPlan {
    #[serde(default)]
    summary: String,
    #[serde(default)]
    actions: Vec<AiAction>,
}

fn parse_ai_plan(
    content: &str,
    ws: &Workspace,
    desk: &[Item],
) -> Result<CommandPlan, String> {
    let text = content.trim();
    // Manche Modelle legen den JSON-Block trotzdem in ```-Zäune.
    let text = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .unwrap_or(text)
        .trim()
        .trim_end_matches("```")
        .trim();
    let parsed: AiPlan = serde_json::from_str(text)
        .map_err(|e| format!("Antwort des Modells ist kein gültiges JSON: {e}"))?;
    let mut actions: Vec<PaletteAction> = Vec::new();
    for a in parsed.actions {
        let zone_name = &a.box_name;
        let action = match a.kind.as_str() {
            "search" => {
                if a.query.trim().is_empty() {
                    return Err("Modell-Aktion \u{201E}search\u{201C} ohne Suchbegriff.".to_string());
                }
                PaletteAction::Search(a.query.trim().to_string())
            }
            "document_search" => {
                if a.query.trim().is_empty() {
                    return Err(
                        "Modell-Aktion \u{201E}document_search\u{201C} ohne Suchbegriff.".to_string(),
                    );
                }
                PaletteAction::DocumentSearch(a.query.trim().to_string())
            }
            "sort_zone" => PaletteAction::SortZone {
                zone: resolve_zone(ws, zone_name)?,
                key: sort_key_for(&a.key)
                    .ok_or_else(|| format!("Unbekannte Sortierung: {}", a.key))?,
            },
            "toggle_zone" => PaletteAction::ToggleZone(resolve_zone(ws, zone_name)?),
            "show_zone" => PaletteAction::ShowZone(resolve_zone(ws, zone_name)?),
            "create_box" => {
                if a.name.trim().is_empty() {
                    return Err("Modell-Aktion \u{201E}create_box\u{201C} ohne Namen.".to_string());
                }
                PaletteAction::CreateBox(a.name.trim().to_string())
            }
            "rename_zone" => {
                if a.name.trim().is_empty() {
                    return Err("Modell-Aktion \u{201E}rename_zone\u{201C} ohne Namen.".to_string());
                }
                PaletteAction::RenameZone {
                    zone: resolve_zone(ws, zone_name)?,
                    name: a.name.trim().to_string(),
                }
            }
            "open_cleanup" => PaletteAction::OpenCleanup,
            "open_ai" => PaletteAction::OpenAi,
            // Bewusst nur die Absicht übernehmen: Die App gruppiert alle
            // Desktop-Symbole deterministisch, statt einem kleinen Modell
            // unvollständige Item-Listen abzuverlangen.
            "auto_organize" => PaletteAction::AutoOrganize { groups: Vec::new() },
            "arrange" => PaletteAction::Arrange,
            "move_item" => {
                let path = find_item_path(ws, desk, &a.item)
                    .ok_or_else(|| format!("Symbol \u{201E}{}\u{201C} nicht gefunden.", a.item))?;
                PaletteAction::MoveItem {
                    path,
                    zone: resolve_zone(ws, zone_name)?,
                }
            }
            other => return Err(format!("Unbekannte Modell-Aktion: {other}")),
        };
        actions.push(action);
    }
    if actions.is_empty() {
        return Err("Das Modell hat keine ausführbare Aktion geliefert.".to_string());
    }
    let description = if parsed.summary.trim().is_empty() {
        "Vorschlag des lokalen Modells".to_string()
    } else {
        parsed.summary.trim().to_string()
    };
    Ok(CommandPlan {
        description,
        actions,
    })
}

fn ai_system_prompt(ws: &Workspace, desk: &[Item]) -> String {
    let boxes: Vec<String> = ws
        .zones
        .iter()
        .map(|z| format!("\u{201E}{}\u{201C}", z.title))
        .collect();
    let items: Vec<String> = desk
        .iter()
        .take(30)
        .map(|it| it.name.clone())
        .collect();
    format!(
        "Du bist der Befehlsparser von EasyDesk, einem Desktop-Organizer. \
         Übersetze den Befehl des Nutzers in eine JSON-Aktion. Antworte NUR mit JSON, \
         ohne Markdown und ohne Erklärung. Schema:\n\
         {{\"summary\":\"kurze Beschreibung\",\"actions\":[{{\"type\":\"sort_zone\",\"box\":\"Name\",\"key\":\"name\"}}]}}\n\
         Erlaubte Typen: search (query), document_search (query), sort_zone (box, key = name|name z-a|typ|datum|manuell), \
         toggle_zone (box), show_zone (box), create_box (name), rename_zone (box, name), \
         open_cleanup, open_ai, auto_organize, arrange, move_item (item, box).\n\
         Beispiele:\n\
         - \"sortiere Spiele nach Name\" -> {{\"summary\":\"Spiele sortieren\",\"actions\":[{{\"type\":\"sort_zone\",\"box\":\"Spiele\",\"key\":\"name\"}}]}}\n\
         - \"mach eine Box für Rechnungen\" -> {{\"summary\":\"Box anlegen\",\"actions\":[{{\"type\":\"create_box\",\"name\":\"Rechnungen\"}}]}}\n\
         - \"finde Unterlagen zur Steuer\" -> {{\"summary\":\"Dokumente suchen\",\"actions\":[{{\"type\":\"document_search\",\"query\":\"Steuer\"}}]}}\n\
         - \"erstelle jetzt sinnvolle Boxen und sortiere meinen Desktop\" -> {{\"summary\":\"Desktop organisieren\",\"actions\":[{{\"type\":\"auto_organize\"}}]}}\n\
         - \"wie ist das Wetter\" -> {{\"summary\":\"\",\"actions\":[]}}\n\
         Für breite Aufräum-/Sortierbefehle nutze auto_organize ohne groups; die App \
         erstellt dann selbst Kategorien und verschiebt die nicht zugeordneten \
         Desktop-Symbole. Erfinde dafür keine einzelnen Dateiaktionen.\n\
         Vorhandene Boxen: {}.\n\
         Nicht zugeordnete Desktop-Symbole (Auszug): {}.\n\
         Erfinde keine Boxen und keine Dateien. Wenn der Befehl unklar ist, liefere eine leere actions-Liste.",
        if boxes.is_empty() {
            "keine".to_string()
        } else {
            boxes.join(", ")
        },
        if items.is_empty() {
            "keine".to_string()
        } else {
            items.join(", ")
        }
    )
}

fn http_url_parts(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "Nur http:// zu einem lokalen Ollama-Server wird unterstützt.".to_string())?;
    let (authority, path) = match rest.split_once('/') {
        Some((a, p)) => (a, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    if authority.is_empty() {
        return Err("Der Endpunkt enthält keinen Host.".to_string());
    }
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let end = rest
            .find(']')
            .ok_or_else(|| "Ungültige IPv6-Adresse im Endpunkt.".to_string())?;
        let host = &rest[..end];
        let rest = &rest[end + 1..];
        let port = rest
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(80);
        (host.to_string(), port)
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        if let Ok(port) = port.parse::<u16>() {
            (host.to_string(), port)
        } else {
            (authority.to_string(), 80)
        }
    } else {
        (authority.to_string(), 80)
    };
    Ok((host, port, path))
}

fn http_post_json(url: &str, body: &str) -> Result<String, String> {
    use std::io::{Read, Write};
    use std::net::ToSocketAddrs;
    if !is_loopback_endpoint(url) {
        return Err("Der KI-Assistent darf nur 127.0.0.1 oder localhost verwenden.".to_string());
    }
    let (host, port, path) = http_url_parts(url)?;
    let authority = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let addr = authority.clone();
    let sock = addr
        .to_socket_addrs()
        .map_err(|e| format!("Endpunkt nicht auflösbar: {e}"))?
        .next()
        .ok_or_else(|| "Endpunkt nicht auflösbar.".to_string())?;
    let mut stream = std::net::TcpStream::connect_timeout(
        &sock,
        std::time::Duration::from_secs(3),
    )
    .map_err(|e| format!("Ollama nicht erreichbar ({addr}): {e}"))?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(45)))
        .ok();
    stream
        .set_write_timeout(Some(std::time::Duration::from_secs(10)))
        .ok();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("Anfrage an Ollama fehlgeschlagen: {e}"))?;
    let mut raw: Vec<u8> = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > 8 * 1024 * 1024 {
                    return Err("Antwort des Modells ist zu groß.".to_string());
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                break;
            }
            Err(e) => return Err(format!("Antwort von Ollama fehlgeschlagen: {e}")),
        }
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "Ungültige HTTP-Antwort von Ollama.".to_string())?;
    let headers = String::from_utf8_lossy(&raw[..split]).to_string();
    let mut body = raw[split + 4..].to_vec();
    let status_ok = headers
        .lines()
        .next()
        .map(|l| l.contains(" 200 "))
        .unwrap_or(false);
    let lower = headers.to_lowercase();
    if lower.contains("transfer-encoding: chunked") {
        body = dechunk_body(&body)?;
    } else if let Some(len) = lower
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse::<usize>().ok())
    {
        if body.len() < len {
            return Err("Ollama hat die Antwort abgeschnitten.".to_string());
        }
        body.truncate(len);
    }
    if !status_ok {
        let text = String::from_utf8_lossy(&body);
        return Err(format!("Ollama meldet einen Fehler: {}", ellipsize(text.trim(), 240)));
    }
    String::from_utf8(body).map_err(|_| "Ollama-Antwort ist kein UTF-8.".to_string())
}

fn dechunk_body(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    loop {
        let line_end = raw[pos..]
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| "Chunked-Antwort ohne Zeilenende.".to_string())?;
        let line = String::from_utf8_lossy(&raw[pos..pos + line_end]);
        let size = usize::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| "Ungültige Chunk-Größe.".to_string())?;
        pos += line_end + 2;
        if size == 0 {
            break;
        }
        if pos + size > raw.len() {
            return Err("Chunked-Antwort ist unvollständig.".to_string());
        }
        out.extend_from_slice(&raw[pos..pos + size]);
        pos += size + 2;
    }
    Ok(out)
}

fn run_ollama_chat(endpoint: &str, model: &str, system: &str, user: &str) -> Result<String, String> {
    if model.to_lowercase().contains("cloud") {
        return Err(
            "Cloud-Modelle sind nicht erlaubt. Bitte ein lokales Modell wählen."
                .to_string(),
        );
    }
    let body = serde_json::json!({
        "model": model,
        "stream": false,
        "format": "json",
        "think": false,
        "keep_alive": "2m",
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user}
        ],
        "options": {"temperature": 0.0, "num_predict": 160, "num_ctx": 2048}
    });
    let text = http_post_json(endpoint, &body.to_string())?;
    let parsed: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("Ollama-Antwort ist kein JSON: {e}"))?;
    parsed
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "Ollama-Antwort enthält kein message.content.".to_string())
}

// ---------------------------------------------------------------------------
// Lokale KI-Hilfe für die Dokumentensuche. Das Modell bekommt nur die
// Suchanfrage, niemals Dateinamen, Pfade oder Dateiinhalte.
// ---------------------------------------------------------------------------

#[derive(Clone, Deserialize)]
struct DocAiQuery {
    #[serde(default)]
    query: String,
    #[serde(default)]
    extensions: Vec<String>,
    #[serde(default)]
    content: bool,
}

static DOC_AI_RESULT: std::sync::Mutex<Option<Result<DocAiQuery, String>>> =
    std::sync::Mutex::new(None);
static DOC_AI_BUSY: AtomicBool = AtomicBool::new(false);

fn doc_ai_system_prompt() -> &'static str {
    "Du bist die Suchhilfe von EasyDesk für lokale Dokumente. \
     Du bekommst NUR die Suchanfrage des Nutzers. Du hast keinen Zugriff auf \
     Dateien, Pfade oder Inhalte. Antworte ausschließlich mit gültigem JSON, \
     ohne Markdown und ohne Erklärung. Schema:\n\
     {\"query\":\"kurze Stichwörter\",\"extensions\":[\"pdf\",\"docx\"],\"content\":true}\n\
     Regeln: query enthält 1-6 Stichwörter ohne Füllwörter. extensions sind \
     Endungen ohne Punkt (pdf, doc, docx, xls, xlsx, ppt, pptx, txt, rtf, odt, \
     ods, odp, csv, md, eml, msg, htm, html, xml, json, yml, yaml, log); leer \
     bedeutet alle Dokumenttypen. content ist true, wenn der Nutzer nach dem \
     Textinhalt sucht (z. B. steht drin, Inhalt, Text, Betreff), sonst false. \
     Erfinde keine Dateinamen und keine Pfade."
}

fn parse_doc_ai_query(content: &str) -> Result<DocAiQuery, String> {
    let text = content.trim();
    let text = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .unwrap_or(text)
        .trim()
        .trim_end_matches("```")
        .trim();
    // Manche Modelle legen trotz JSON-Modus einen Satz um das Objekt.
    let text = match (text.find('{'), text.rfind('}')) {
        (Some(s), Some(e)) if e > s => &text[s..=e],
        _ => text,
    };
    let mut parsed: DocAiQuery = serde_json::from_str(text)
        .map_err(|e| format!("Antwort des Modells ist kein gültiges JSON: {e}"))?;
    parsed.query = parsed.query.trim().to_string();
    if parsed.query.is_empty() {
        return Err("Das lokale Modell hat keinen Suchbegriff geliefert.".to_string());
    }
    if parsed.query.chars().count() > 160 {
        parsed.query = parsed.query.chars().take(160).collect();
    }
    let mut extensions = Vec::new();
    for ext in parsed.extensions {
        let ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
        if DOC_EXTENSIONS.contains(&ext.as_str()) && !extensions.contains(&ext) {
            extensions.push(ext);
        }
    }
    parsed.extensions = extensions;
    Ok(parsed)
}

fn start_doc_ai_request(query: &str, ws: &Workspace) {
    let endpoint = ws.settings.ai_endpoint.clone();
    let model = ws.settings.ai_model.clone();
    let system = doc_ai_system_prompt().to_string();
    let user = query.to_string();
    DOC_AI_BUSY.store(true, Ordering::SeqCst);
    if let Ok(mut g) = DOC_AI_RESULT.lock() {
        *g = None;
    }
    std::thread::spawn(move || {
        let result = if !is_loopback_endpoint(&endpoint) {
            Err("Die KI darf nur 127.0.0.1 oder localhost verwenden.".to_string())
        } else {
            run_ollama_chat(&endpoint, &model, &system, &user)
                .and_then(|content| parse_doc_ai_query(&content))
        };
        if let Ok(mut g) = DOC_AI_RESULT.lock() {
            *g = Some(result);
        }
        DOC_AI_BUSY.store(false, Ordering::SeqCst);
        wake_ui();
    });
}

fn take_doc_ai_result() -> Option<Result<DocAiQuery, String>> {
    DOC_AI_RESULT.lock().ok().and_then(|mut g| g.take())
}

fn start_ai_request(command: &str, ws: &Workspace, desk: &[Item]) {
    let endpoint = ws.settings.ai_endpoint.clone();
    let model = ws.settings.ai_model.clone();
    let system = ai_system_prompt(ws, desk);
    let user = command.to_string();
    if !is_loopback_endpoint(&endpoint) {
        if let Ok(mut g) = PALETTE_AI_RESULT.lock() {
            *g = Some(Err(
                "Der KI-Assistent darf nur 127.0.0.1 oder localhost verwenden.".to_string(),
            ));
        }
        wake_ui();
        return;
    }
    std::thread::spawn(move || {
        let result = run_ollama_chat(&endpoint, &model, &system, &user);
        if let Ok(mut g) = PALETTE_AI_RESULT.lock() {
            *g = Some(result);
        }
        wake_ui();
    });
}

fn palette_help_text() -> &'static str {
    "Beispiele:\n\
     suche Rechnung\n\
     finde Unterlagen zur Steuer\n\
     wo liegt der Vertrag\n\
     sortiere Spiele nach Name\n\
     sortiere alle Boxen nach Typ\n\
     zeige box Dokumente\n\
     erstelle box Projekte\n\
     benenne Spiele in Freizeit\n\
     klappe Dokumente ein\n\
     verschiebe Blender.lnk nach Spiele\n\
     räume auf\n\
     organisiere meinen desktop\n\
     erstelle sinnvolle boxen und sortiere meinen desktop\n\
     ordne boxen an"
}

enum CleanupAction {
    Show(String),
    Recycle(Vec<String>),
    RemoveMissing { zone: u64, path: String },
    RemoveEmptyZone(u64),
    RecoverOrphans(Vec<String>),
    MoveToZone { path: String, zone: u64 },
    ApplySuggestions(Vec<(String, u64)>),
}

fn zone_label(ws: &Workspace, id: u64) -> String {
    ws.zones
        .iter()
        .find(|z| z.id == id)
        .map(|z| format!("\u{201E}{}\u{201C}", z.title))
        .unwrap_or_else(|| format!("Box {id}"))
}

impl PaletteAction {
    fn label(&self, ws: &Workspace) -> String {
        match self {
            PaletteAction::Search(q) => format!("Suche nach \u{201E}{q}\u{201C}"),
            PaletteAction::DocumentSearch(q) => {
                format!("Lokale Dokumente suchen: \u{201E}{q}\u{201C}")
            }
            PaletteAction::SortZone { zone, key } => {
                let k = match key {
                    1 => "Name A-Z",
                    5 => "Name Z-A",
                    2 => "Typ",
                    3 => "zuletzt geändert",
                    _ => "manuell",
                };
                format!("{} nach {k} sortieren", zone_label(ws, *zone))
            }
            PaletteAction::ToggleZone(z) => {
                format!("{} ein-/ausklappen", zone_label(ws, *z))
            }
            PaletteAction::ShowZone(z) => format!("{} anzeigen", zone_label(ws, *z)),
            PaletteAction::CreateBox(name) => format!("Box \u{201E}{name}\u{201C} anlegen"),
            PaletteAction::RenameZone { zone, name } => {
                format!("{} in \u{201E}{name}\u{201C} umbenennen", zone_label(ws, *zone))
            }
            PaletteAction::OpenCleanup => "Aufräum-Assistent öffnen".to_string(),
            PaletteAction::OpenAi => "KI-Einstellungen öffnen".to_string(),
            PaletteAction::AutoOrganize { groups } => {
                if groups.is_empty() {
                    "Desktop in sinnvolle Boxen sortieren (Kategorien)".to_string()
                } else {
                    format!("Desktop in {} vorgeschlagene Boxen sortieren", groups.len())
                }
            }
            PaletteAction::Arrange => "Boxen überlappungsfrei anordnen".to_string(),
            PaletteAction::MoveItem { path, zone } => {
                format!(
                    "{} nach {} verschieben",
                    ellipsize(path, 48),
                    zone_label(ws, *zone)
                )
            }
            PaletteAction::Help => "Befehlsübersicht anzeigen".to_string(),
        }
    }
}

struct CleanupReport {
    desktop_count: usize,
    box_count: usize,
    duplicates: Vec<CleanupDup>,
    old_files: Vec<CleanupFile>,
    large_files: Vec<CleanupFile>,
    missing: Vec<CleanupFile>,
    orphans: Vec<CleanupFile>,
    empty_boxes: Vec<(u64, String)>,
    suggestions: Vec<CleanupSuggestion>,
    unassigned: Vec<Item>,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn age_label(modified: Option<u64>) -> String {
    let Some(t) = modified else {
        return "unbekannt".to_string();
    };
    let days = now_secs().saturating_sub(t) / 86_400;
    if days == 0 {
        "heute".to_string()
    } else if days == 1 {
        "vor 1 Tag".to_string()
    } else {
        format!("vor {days} Tagen")
    }
}

// ---------------------------------------------------------------------------
// Lokale Dokumentensuche
// ---------------------------------------------------------------------------

const DOC_EXTENSIONS: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "rtf", "odt", "ods",
    "odp", "csv", "md", "eml", "msg", "htm", "html", "xml", "json", "yml", "yaml",
    "log", "pages", "numbers", "key",
];

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp"];

const DOC_STOPWORDS: &[&str] = &[
    "der", "die", "das", "den", "dem", "des", "ein", "eine", "einen", "einem", "einer",
    "eines", "und", "oder", "zu", "zur", "zum", "von", "vom", "für", "für", "mit",
    "im", "in", "am", "an", "auf", "bei", "nach", "aus", "um", "über", "über",
    "unter", "vor", "hinter", "ich", "meine", "meinen", "mein", "mir", "mich", "wo",
    "ist", "sind", "liegt", "liegen", "finde", "suche", "dokument", "dokumente",
    "unterlagen", "datei", "dateien", "bitte", "mal", "doch", "noch", "vielleicht",
    "zeige", "alle",
];

#[derive(Clone)]
struct DocHit {
    path: String,
    name: String,
    modified: Option<u64>,
    size: u64,
    kind: DocMatchKind,
    snippet: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DocMatchKind {
    Name,
    Path,
    Content,
}

impl DocMatchKind {
    fn label(self) -> &'static str {
        match self {
            DocMatchKind::Name => "Name",
            DocMatchKind::Path => "Pfad",
            DocMatchKind::Content => "Inhalt",
        }
    }

    fn rank(self) -> u8 {
        match self {
            DocMatchKind::Name => 0,
            DocMatchKind::Content => 1,
            DocMatchKind::Path => 2,
        }
    }
}

struct DocSearchRequest {
    words: Vec<String>,
    extensions: Vec<String>,
    content: bool,
    ocr: bool,
    folders: Vec<PathBuf>,
}

struct DocSearchResult {
    hits: Vec<DocHit>,
    scanned: usize,
    elapsed_ms: u128,
    note: Option<String>,
}

static DOC_SEARCH_RESULT: std::sync::Mutex<Option<DocSearchResult>> =
    std::sync::Mutex::new(None);
static DOC_SEARCH_BUSY: AtomicBool = AtomicBool::new(false);
static DOC_SEARCH_CANCEL: AtomicBool = AtomicBool::new(false);

fn search_words(query: &str) -> Vec<String> {
    let mut raw = Vec::new();
    for part in query.split_whitespace() {
        let word = part
            .trim_matches(|c: char| {
                c.is_whitespace()
                    || matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '"' | '\'')
            })
            .to_lowercase();
        if word.len() >= 2 && !raw.contains(&word) {
            raw.push(word);
        }
    }
    let mut filtered: Vec<String> = raw
        .iter()
        .filter(|w| !DOC_STOPWORDS.contains(&w.as_str()))
        .cloned()
        .collect();
    if filtered.is_empty() {
        filtered = raw;
    }
    filtered
}

fn default_document_extensions() -> Vec<String> {
    DOC_EXTENSIONS.iter().map(|e| e.to_string()).collect()
}

fn document_extensions(settings: &Settings) -> Vec<String> {
    let mut out = Vec::new();
    for part in settings
        .doc_extensions
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
    {
        let ext = part.trim().trim_start_matches('.').to_ascii_lowercase();
        if !ext.is_empty() && !out.contains(&ext) {
            out.push(ext);
        }
    }
    if out.is_empty() && !settings.doc_all_files {
        out = default_document_extensions();
    }
    if settings.ocr_enabled && !settings.doc_all_files {
        for ext in IMAGE_EXTENSIONS {
            if !out.iter().any(|e| e == ext) {
                out.push(ext.to_string());
            }
        }
    }
    out
}

fn document_folders(settings: &Settings) -> Vec<PathBuf> {
    let custom = settings.doc_folders.trim();
    let mut out = Vec::new();
    if custom.is_empty() {
        if let Some(home) = std::env::var_os("USERPROFILE") {
            let home = PathBuf::from(home);
            for dir in [
                home.join("Documents"),
                home.join("Desktop"),
                home.join("Downloads"),
            ] {
                if dir.is_dir() && !out.contains(&dir) {
                    out.push(dir);
                }
            }
        }
        if out.is_empty() {
            if let Some(public) = std::env::var_os("PUBLIC") {
                let dir = PathBuf::from(public).join("Desktop");
                if dir.is_dir() {
                    out.push(dir);
                }
            }
        }
    } else {
        for part in custom.split(';') {
            let part = part.trim().trim_matches('"');
            if part.is_empty() {
                continue;
            }
            let dir = PathBuf::from(part);
            if dir.is_dir() && !out.contains(&dir) {
                out.push(dir);
            }
        }
    }
    out
}

fn skip_document_dir(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.starts_with('.') {
        return true;
    }
    matches!(
        name.as_str(),
        "appdata"
            | "windows"
            | "program files"
            | "program files (x86)"
            | "$recycle.bin"
            | "system volume information"
            | "node_modules"
            | "target"
            | "temp"
            | "tmp"
            | "venv"
            | "__pycache__"
            | "onedrivetemp"
    )
}

fn is_text_extension(ext: &str) -> bool {
    matches!(
        ext,
        "txt" | "md" | "csv" | "json" | "log" | "ini" | "html" | "htm" | "xml"
            | "rtf" | "yml" | "yaml"
    )
}

fn is_content_extension(ext: &str) -> bool {
    is_text_extension(ext)
        || matches!(ext, "docx" | "xlsx" | "pptx" | "pdf")
        || IMAGE_EXTENSIONS.contains(&ext)
}

fn collapse_ws(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_xml_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '&' {
            out.push(ch);
            continue;
        }
        let mut entity = String::new();
        while let Some(&next) = chars.peek() {
            if next == ';' {
                chars.next();
                break;
            }
            if entity.len() > 12 {
                break;
            }
            entity.push(next);
            chars.next();
        }
        let decoded = match entity.as_str() {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => entity[1..]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32),
            _ => None,
        };
        if let Some(c) = decoded {
            out.push(c);
        } else {
            out.push('&');
            out.push_str(&entity);
            out.push(';');
        }
    }
    out
}

fn xml_text(xml: &str) -> String {
    let mut raw = String::with_capacity(xml.len() / 2);
    let mut in_tag = false;
    for ch in xml.chars() {
        match ch {
            '<' => {
                in_tag = true;
                raw.push(' ');
            }
            '>' => {
                in_tag = false;
                raw.push(' ');
            }
            _ if !in_tag => raw.push(ch),
            _ => {}
        }
    }
    collapse_ws(&decode_xml_entities(&raw))
}

fn zip_text(path: &Path, prefixes: &[&str]) -> Option<String> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    let mut out = String::new();
    for i in 0..archive.len() {
        let mut entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(_) => continue,
        };
        let name = entry.name().to_string();
        if !prefixes.iter().any(|p| name.starts_with(p)) {
            continue;
        }
        let mut raw = String::new();
        if entry
            .by_ref()
            .take(4_000_000)
            .read_to_string(&mut raw)
            .is_err()
        {
            continue;
        }
        out.push_str(&xml_text(&raw));
        out.push('\n');
        if out.len() > 2_000_000 {
            break;
        }
    }
    if out.trim().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn plain_document_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    Some(collapse_ws(&String::from_utf8_lossy(&bytes)))
}

fn pdf_document_text(path: &Path) -> Option<String> {
    // pdf-extract kann bei beschädigten Dateien panisch werden; die Suche
    // läuft im Hintergrundthread und darf dadurch nicht hängen bleiben.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pdf_extract::extract_text(path)
    }));
    let text = result.ok()?.ok()?;
    if text.len() > 2_000_000 {
        let mut end = 2_000_000;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        Some(collapse_ws(&text[..end]))
    } else {
        Some(collapse_ws(&text))
    }
}

static DOC_OCR_DOWNLOAD: std::sync::Mutex<Option<Result<(), String>>> =
    std::sync::Mutex::new(None);
static DOC_OCR_BUSY: AtomicBool = AtomicBool::new(false);

fn ocr_models_ready() -> bool {
    let Some(dir) = liteparse::ocr::ocria::default_model_dir() else {
        return false;
    };
    let runtime_ok = std::env::var_os("ORT_DYLIB_PATH").is_some()
        || dir
            .join("runtime")
            .join(liteparse::ocr::ocria::RUNTIME_LIB)
            .exists();
    runtime_ok && dir.join(liteparse::ocr::ocria::DETECTOR_FILE).exists()
}

fn ocr_document_text(path: &Path, runtime: &tokio::runtime::Runtime) -> Option<String> {
    if !ocr_models_ready() {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > 30 * 1024 * 1024 {
        return None;
    }
    let path_string = path.to_string_lossy().to_string();
    let config = liteparse::LiteParseConfig {
        ocr_enabled: true,
        ocr_backend: Some(liteparse::config::OcrBackend::OcriaNano),
        output_format: liteparse::OutputFormat::Text,
        max_pages: 20,
        quiet: true,
        ..Default::default()
    };
    let parser = liteparse::LiteParse::new(config);
    let text = runtime.block_on(async {
        match tokio::time::timeout(
            std::time::Duration::from_secs(30),
            parser.parse(&path_string),
        )
        .await
        {
            Ok(Ok(result)) => Some(result.text),
            _ => None,
        }
    })?;
    let text = collapse_ws(&text);
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

fn start_ocr_model_download() -> Result<(), String> {
    if DOC_OCR_BUSY.swap(true, Ordering::SeqCst) {
        return Err("OCR-Modelle werden bereits geladen.".to_string());
    }
    if let Ok(mut g) = DOC_OCR_DOWNLOAD.lock() {
        *g = None;
    }
    std::thread::spawn(move || {
        let result = (|| -> Result<(), String> {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .map_err(|e| format!("OCR-Laufzeit: {e}"))?;
            runtime.block_on(async {
                liteparse::models::pull(
                    liteparse::models::OCRIA_NANO,
                    &liteparse::models::PullOptions {
                        from: None,
                        quiet: true,
                    },
                )
                .await
                .map(|_| ())
                .map_err(|e| format!("OCR-Modelle: {e}"))
            })
        })();
        if let Ok(mut g) = DOC_OCR_DOWNLOAD.lock() {
            *g = Some(result);
        }
        DOC_OCR_BUSY.store(false, Ordering::SeqCst);
        wake_ui();
    });
    Ok(())
}

fn take_ocr_download_result() -> Option<Result<(), String>> {
    DOC_OCR_DOWNLOAD.lock().ok().and_then(|mut g| g.take())
}

fn document_text(
    path: &Path,
    ext: &str,
    ocr_runtime: Option<&tokio::runtime::Runtime>,
) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > 12 * 1024 * 1024 {
        return None;
    }
    let text = match ext {
        "docx" => zip_text(
            path,
            &[
                "word/document.xml",
                "word/footnotes.xml",
                "word/endnotes.xml",
                "word/comments.xml",
            ],
        ),
        "xlsx" => zip_text(
            path,
            &[
                "xl/sharedStrings.xml",
                "xl/worksheets/sheet",
                "xl/comments",
            ],
        ),
        "pptx" => zip_text(
            path,
            &[
                "ppt/slides/slide",
                "ppt/notesSlides/notesSlide",
                "ppt/comments",
            ],
        ),
        "pdf" => {
            let extracted = pdf_document_text(path);
            if extracted
                .as_ref()
                .map(|t| t.chars().count() >= 24)
                .unwrap_or(false)
            {
                extracted
            } else if let Some(runtime) = ocr_runtime {
                ocr_document_text(path, runtime).or(extracted)
            } else {
                extracted
            }
        }
        _ if IMAGE_EXTENSIONS.contains(&ext) => {
            ocr_runtime.and_then(|runtime| ocr_document_text(path, runtime))
        }
        _ if is_text_extension(ext) => plain_document_text(path),
        _ => None,
    }?;
    let text = collapse_ws(&text);
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

fn document_snippet(text: &str, words: &[String]) -> String {
    let lower = text.to_lowercase();
    let Some(pos) = words.iter().filter_map(|w| lower.find(w)).min() else {
        return String::new();
    };
    let mut start = pos.saturating_sub(60);
    while start > 0 && !text.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = (pos + 120).min(text.len());
    while end < text.len() && !text.is_char_boundary(end) {
        end += 1;
    }
    let snippet = collapse_ws(&text[start..end]);
    let snippet = ellipsize(&snippet, 180);
    if start > 0 {
        format!("\u{2026}{snippet}\u{2026}")
    } else {
        format!("{snippet}\u{2026}")
    }
}

fn search_documents(req: &DocSearchRequest) -> DocSearchResult {
    let started = Instant::now();
    let mut hits: Vec<DocHit> = Vec::new();
    let mut scanned = 0usize;
    let mut note: Option<String> = None;
    let ocr_runtime = if req.ocr {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .ok()
    } else {
        None
    };
    let time_limit = if req.ocr { 60 } else { 20 };
    let mut stack: Vec<(PathBuf, usize)> = req
        .folders
        .iter()
        .cloned()
        .map(|p| (p, 0usize))
        .collect();
    'outer: while let Some((dir, depth)) = stack.pop() {
        if DOC_SEARCH_CANCEL.load(Ordering::Relaxed) {
            note = Some("Suche abgebrochen.".to_string());
            break;
        }
        if started.elapsed().as_secs() >= time_limit {
            note = Some(format!(
                "Nach {time_limit} Sekunden abgebrochen. Bitte Suchbegriff oder Ordner eingrenzen."
            ));
            break;
        }
        if depth > 12 {
            continue;
        }
        let read_dir = match std::fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for entry in read_dir.flatten() {
            if DOC_SEARCH_CANCEL.load(Ordering::Relaxed) {
                note = Some("Suche abgebrochen.".to_string());
                break 'outer;
            }
            if started.elapsed().as_secs() >= time_limit {
                note = Some(format!(
                    "Nach {time_limit} Sekunden abgebrochen. Bitte Suchbegriff oder Ordner eingrenzen."
                ));
                break 'outer;
            }
            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                if !skip_document_dir(&path) {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            scanned += 1;
            if scanned > 100_000 {
                note = Some(
                    "Nach 100.000 Dateien abgebrochen. Bitte Suchordner eingrenzen."
                        .to_string(),
                );
                break 'outer;
            }
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            if name.is_empty() || name.starts_with("~$") {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !req.extensions.is_empty()
                && !req.extensions.iter().any(|e| e.eq_ignore_ascii_case(&ext))
            {
                continue;
            }
            let name_lower = name.to_lowercase();
            let path_lower = path.to_string_lossy().to_lowercase();
            let mut kind: Option<DocMatchKind> = None;
            let mut snippet = String::new();
            if req.words.iter().all(|w| name_lower.contains(w)) {
                kind = Some(DocMatchKind::Name);
            } else if req.words.iter().all(|w| path_lower.contains(w)) {
                kind = Some(DocMatchKind::Path);
            } else if req.content && is_content_extension(&ext) {
                if let Some(text) = document_text(&path, &ext, ocr_runtime.as_ref()) {
                    let text_lower = text.to_lowercase();
                    if req.words.iter().all(|w| text_lower.contains(w)) {
                        kind = Some(DocMatchKind::Content);
                        snippet = document_snippet(&text, &req.words);
                    }
                }
            }
            let Some(kind) = kind else {
                continue;
            };
            let meta = entry.metadata().ok();
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs());
            hits.push(DocHit {
                path: path.to_string_lossy().to_string(),
                name,
                modified,
                size,
                kind,
                snippet,
            });
            if hits.len() >= 300 {
                note = Some("Nur die ersten 300 Treffer werden angezeigt.".to_string());
                break 'outer;
            }
        }
    }
    hits.sort_by(|a, b| {
        a.kind
            .rank()
            .cmp(&b.kind.rank())
            .then_with(|| b.modified.cmp(&a.modified))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    DocSearchResult {
        hits,
        scanned,
        elapsed_ms: started.elapsed().as_millis(),
        note,
    }
}

fn start_document_search(query: &str, settings: &Settings) -> Result<(), String> {
    let words = search_words(query);
    if words.is_empty() {
        return Err("Bitte einen Suchbegriff eingeben.".to_string());
    }
    let folders = document_folders(settings);
    if folders.is_empty() {
        return Err(
            "Keine Suchordner gefunden. Bitte vorhandene Ordner unter Suchordner eintragen."
                .to_string(),
        );
    }
    if DOC_SEARCH_BUSY.swap(true, Ordering::SeqCst) {
        return Err("Es läuft bereits eine Dokumentensuche.".to_string());
    }
    DOC_SEARCH_CANCEL.store(false, Ordering::SeqCst);
    if let Ok(mut g) = DOC_SEARCH_RESULT.lock() {
        *g = None;
    }
    let request = DocSearchRequest {
        words,
        extensions: document_extensions(settings),
        content: settings.doc_content,
        ocr: settings.ocr_enabled && ocr_models_ready(),
        folders,
    };
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            search_documents(&request)
        }))
        .unwrap_or_else(|_| DocSearchResult {
            hits: Vec::new(),
            scanned: 0,
            elapsed_ms: 0,
            note: Some("Suche fehlgeschlagen (interner Fehler).".to_string()),
        });
        if let Ok(mut g) = DOC_SEARCH_RESULT.lock() {
            *g = Some(result);
        }
        DOC_SEARCH_BUSY.store(false, Ordering::SeqCst);
        wake_ui();
    });
    Ok(())
}

fn cancel_document_search() {
    DOC_SEARCH_CANCEL.store(true, Ordering::SeqCst);
}

fn take_document_search_result() -> Option<DocSearchResult> {
    DOC_SEARCH_RESULT
        .lock()
        .ok()
        .and_then(|mut g| g.take())
}


fn fnv_feed(hash: &mut u64, buf: &[u8]) {
    for b in buf {
        *hash ^= *b as u64;
        *hash = hash.wrapping_mul(0x100_0000_01b3);
    }
}

/// Schneller Inhaltsvergleich: kleine Dateien vollständig, große nur
/// Kopf und Ende. `true` bedeutet vollständig gehasht.
fn file_fingerprint(path: &std::path::Path, size: u64) -> Option<(u64, bool)> {
    use std::io::{Read, Seek, SeekFrom};
    const FULL_LIMIT: u64 = 8 * 1024 * 1024;
    const PART: usize = 1024 * 1024;
    let mut f = std::fs::File::open(path).ok()?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    if size <= FULL_LIMIT {
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = f.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            fnv_feed(&mut hash, &buf[..n]);
        }
        Some((hash, true))
    } else {
        let mut buf = vec![0u8; PART];
        let n = f.read(&mut buf).ok()?;
        fnv_feed(&mut hash, &buf[..n]);
        f.seek(SeekFrom::End(-(PART as i64))).ok()?;
        let n = f.read(&mut buf).ok()?;
        fnv_feed(&mut hash, &buf[..n]);
        Some((hash, false))
    }
}

fn cleanup_file_of(it: &Item, zone: Option<u64>, zone_title: &str) -> CleanupFile {
    let p = std::path::Path::new(&it.path);
    let meta = std::fs::symlink_metadata(p).ok();
    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    CleanupFile {
        name: it.name.clone(),
        path: it.path.clone(),
        size,
        is_dir: p.is_dir(),
        modified,
        zone,
        zone_title: zone_title.to_string(),
        missing: !p.exists(),
    }
}

fn cleanup_file_of_path(p: &std::path::Path) -> CleanupFile {
    let meta = std::fs::symlink_metadata(p).ok();
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    CleanupFile {
        name,
        path: p.to_string_lossy().to_string(),
        size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
        is_dir: p.is_dir(),
        modified: meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs()),
        zone: None,
        zone_title: "Box-Ablage".to_string(),
        missing: false,
    }
}

fn suggest_zone_for(it: &Item, ws: &Workspace) -> Option<(u64, String, String)> {
    let find_zone = |title: &str| {
        ws.zones
            .iter()
            .find(|z| z.title.eq_ignore_ascii_case(title))
    };
    for rule in &ws.rules {
        if rule.matches(it) {
            if let Some(z) = find_zone(rule.target.trim()) {
                return Some((z.id, z.title.clone(), format!("Regel \u{201E}{}\u{201C}", rule.pattern)));
            }
        }
    }
    let lower_name = it.name.to_lowercase();
    for z in &ws.zones {
        let t = z.title.trim().to_lowercase();
        if t.len() >= 3 && lower_name.contains(&t) {
            return Some((z.id, z.title.clone(), "Name passt zum Box-Titel".to_string()));
        }
    }
    let category = category_for(it);
    let synonyms: &[&str] = match category {
        "Anwendungen" | "Programme" => &["anwendung", "programm", "app"],
        "Dokumente" => &["dokument", "office", "rechnung", "pdf", "text"],
        "Bilder" => &["bild", "foto", "screenshot", "grafik"],
        "Videos" => &["video", "film", "clip"],
        "Musik" => &["musik", "audio", "sound"],
        "Archive" => &["archiv", "zip", "backup", "sicherung"],
        "Weblinks" => &["link", "web", "internet"],
        "Ordner" => &["ordner", "folder", "projekt"],
        _ => &["sonstiges", "divers"],
    };
    for z in &ws.zones {
        let t = z.title.to_lowercase();
        if synonyms.iter().any(|s| t.contains(s)) {
            return Some((
                z.id,
                z.title.clone(),
                format!("Kategorie {category}"),
            ));
        }
    }
    None
}

#[cfg(windows)]
fn recycle_paths(paths: &[String]) -> bool {
    #[repr(C)]
    struct ShFileOpStructW {
        hwnd: isize,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: isize,
        lpsz_progress_title: *const u16,
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(op: *mut ShFileOpStructW) -> i32;
    }
    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        let path = std::path::Path::new(p);
        if !path.exists() {
            continue;
        }
        from.extend(p.encode_utf16());
        from.push(0);
    }
    if from.is_empty() {
        return false;
    }
    from.push(0);
    let mut op = ShFileOpStructW {
        hwnd: 0,
        w_func: FO_DELETE,
        p_from: from.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI,
        f_any_operations_aborted: 0,
        h_name_mappings: 0,
        lpsz_progress_title: std::ptr::null(),
    };
    let rc = unsafe { SHFileOperationW(&mut op) };
    rc == 0 && op.f_any_operations_aborted == 0
}

#[cfg(not(windows))]
fn recycle_paths(_paths: &[String]) -> bool {
    false
}

// ---------------------------------------------------------------------------
// Duplikatsuche über ganze Laufwerke
// ---------------------------------------------------------------------------

const DRIVE_DUP_MAX_FILES: usize = 1_000_000;
const DRIVE_DUP_MAX_GROUPS: usize = 400;
const DRIVE_DUP_MAX_GROUP_FILES: usize = 120;
const DRIVE_DUP_FULL_HASH_LIMIT: u64 = 64 * 1024 * 1024;
const DRIVE_DUP_SCAN_LIMIT: std::time::Duration = std::time::Duration::from_secs(15 * 60);

static DRIVE_SCAN_BUSY: AtomicBool = AtomicBool::new(false);
static DRIVE_SCAN_CANCEL: AtomicBool = AtomicBool::new(false);
static DRIVE_SCAN_PROGRESS: std::sync::Mutex<Option<DriveScanProgress>> =
    std::sync::Mutex::new(None);
static DRIVE_SCAN_RESULT: std::sync::Mutex<Option<Result<DriveDupReport, String>>> =
    std::sync::Mutex::new(None);

static DRIVE_MOVE_BUSY: AtomicBool = AtomicBool::new(false);
static DRIVE_MOVE_CANCEL: AtomicBool = AtomicBool::new(false);
static DRIVE_MOVE_PROGRESS: std::sync::Mutex<Option<DriveMoveProgress>> =
    std::sync::Mutex::new(None);
static DRIVE_MOVE_RESULT: std::sync::Mutex<Option<Result<DriveMoveReport, String>>> =
    std::sync::Mutex::new(None);

static DRIVE_RESTORE_BUSY: AtomicBool = AtomicBool::new(false);
static DRIVE_RESTORE_CANCEL: AtomicBool = AtomicBool::new(false);
static DRIVE_RESTORE_PROGRESS: std::sync::Mutex<Option<DriveRestoreProgress>> =
    std::sync::Mutex::new(None);
static DRIVE_RESTORE_RESULT: std::sync::Mutex<Option<Result<DriveRestoreReport, String>>> =
    std::sync::Mutex::new(None);

static UPDATE_CHECK_BUSY: AtomicBool = AtomicBool::new(false);
static UPDATE_CHECK_RESULT: std::sync::Mutex<Option<Result<Option<UpdateInfo>, String>>> =
    std::sync::Mutex::new(None);
static UPDATE_DOWNLOAD_BUSY: AtomicBool = AtomicBool::new(false);
static UPDATE_DOWNLOAD_CANCEL: AtomicBool = AtomicBool::new(false);
static UPDATE_DOWNLOAD_PROGRESS: std::sync::Mutex<(u64, u64)> =
    std::sync::Mutex::new((0, 0));
static UPDATE_DOWNLOAD_RESULT: std::sync::Mutex<Option<Result<UpdateReady, String>>> =
    std::sync::Mutex::new(None);

#[derive(Clone)]
struct ScanFile {
    path: PathBuf,
    size: u64,
    modified: Option<u64>,
}

fn drive_scan_progress_mut(f: impl FnOnce(&mut DriveScanProgress)) {
    if let Ok(mut g) = DRIVE_SCAN_PROGRESS.lock() {
        if let Some(p) = g.as_mut() {
            f(p);
        }
    }
}

fn drive_move_progress_mut(f: impl FnOnce(&mut DriveMoveProgress)) {
    if let Ok(mut g) = DRIVE_MOVE_PROGRESS.lock() {
        if let Some(p) = g.as_mut() {
            f(p);
        }
    }
}

#[cfg(target_os = "windows")]
fn drive_wide(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(target_os = "windows")]
fn list_drive_choices() -> Vec<DriveChoice> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetVolumeInformationW(
            root: *const u16,
            label: *mut u16,
            label_len: u32,
            serial: *mut u32,
            max_len: *mut u32,
            flags: *mut u32,
            fs: *mut u16,
            fs_len: u32,
        ) -> i32;
        fn GetDiskFreeSpaceExW(
            root: *const u16,
            free: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
    }
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u8 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i) as char;
        let root = format!("{letter}:\\");
        let wide = drive_wide(&root);
        let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
        if kind != DRIVE_REMOVABLE && kind != DRIVE_FIXED {
            continue;
        }
        let mut label_buf = [0u16; 260];
        let mut serial = 0u32;
        let mut max_len = 0u32;
        let mut flags = 0u32;
        let mut fs_buf = [0u16; 32];
        let ok = unsafe {
            GetVolumeInformationW(
                wide.as_ptr(),
                label_buf.as_mut_ptr(),
                label_buf.len() as u32,
                &mut serial,
                &mut max_len,
                &mut flags,
                fs_buf.as_mut_ptr(),
                fs_buf.len() as u32,
            )
        } != 0;
        let label = if ok {
            let n = label_buf.iter().position(|c| *c == 0).unwrap_or(0);
            String::from_utf16_lossy(&label_buf[..n]).trim().to_string()
        } else {
            String::new()
        };
        let mut free = 0u64;
        let mut total = 0u64;
        let mut total_free = 0u64;
        let _ = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut total_free)
        };
        let is_fixed = kind == DRIVE_FIXED;
        let mut parts: Vec<String> = Vec::new();
        if !label.is_empty() {
            parts.push(label);
        }
        parts.push(if is_fixed { "Festplatte" } else { "Wechseldatenträger" }.to_string());
        if total > 0 {
            parts.push(format!(
                "{} frei von {}",
                human_size(total_free),
                human_size(total)
            ));
        }
        out.push(DriveChoice {
            root,
            label: parts.join(", "),
            is_fixed,
            selected: is_fixed,
        });
    }
    out
}

#[cfg(not(target_os = "windows"))]
fn list_drive_choices() -> Vec<DriveChoice> {
    Vec::new()
}

/// Standard-Zielordner: Dokumente\EasyDesk-Duplikate, sonst im Profil.
fn default_drive_dup_target() -> PathBuf {
    let profile = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    let docs = profile.join("Documents");
    let base = if docs.exists() { docs } else { profile };
    base.join("EasyDesk-Duplikate")
}

fn drive_dup_target_path(settings: &Settings) -> PathBuf {
    let custom = settings.drive_dup_target.trim();
    let mut path = if custom.is_empty() {
        default_drive_dup_target()
    } else {
        PathBuf::from(custom)
    };
    // Ein Laufwerkswurzel-Ziel würde Datum/Kategorie direkt auf das
    // Laufwerk schreiben; dafür immer einen Unterordner verwenden.
    if path.parent().is_none() {
        path = path.join("EasyDesk-Duplikate");
    }
    path
}

fn drive_dup_cancel() -> bool {
    DRIVE_SCAN_CANCEL.load(Ordering::Relaxed)
}

#[cfg(target_os = "windows")]
fn drive_free_space(path: &Path) -> Option<u64> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            root: *const u16,
            free: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
    }
    let root = path
        .ancestors()
        .last()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("C:\\"));
    let wide = drive_wide(&root.to_string_lossy());
    let mut free = 0u64;
    let mut total = 0u64;
    let mut total_free = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut total_free)
    };
    if ok != 0 {
        Some(free)
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
fn drive_free_space(_path: &Path) -> Option<u64> {
    None
}

fn file_is_reparse_point(meta: &std::fs::Metadata) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        return meta.file_attributes() & 0x400 != 0;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = meta;
        false
    }
}

fn file_is_system(meta: &std::fs::Metadata) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        return meta.file_attributes() & 0x4 != 0;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = meta;
        false
    }
}

/// OneDrive-/Cloud-Platzhalter nicht anfassen: schon das Öffnen/Hashen
/// könnte einen Download auslösen.
fn file_is_cloud_placeholder(meta: &std::fs::Metadata) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        const OFFLINE: u32 = 0x1000;
        const RECALL_ON_OPEN: u32 = 0x0004_0000;
        const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
        return meta.file_attributes()
            & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS)
            != 0;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = meta;
        false
    }
}

fn drive_dup_skip_dir(path: &Path, skip_cache: bool, excludes: &[PathBuf]) -> bool {
    let key = path.to_string_lossy().to_ascii_lowercase();
    for ex in excludes {
        let ex = ex.to_string_lossy().to_ascii_lowercase();
        if ex.is_empty() {
            continue;
        }
        let prefix = if ex.ends_with('\\') {
            ex.clone()
        } else {
            format!("{ex}\\")
        };
        if key == ex || key.starts_with(&prefix) {
            return true;
        }
    }
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    // Diese Ordner werden IMMER ausgeblendet, unabhängig von der Option.
    // Systemordner und -dateien dürfen nie in einer Duplikatliste landen.
    if matches!(
        name.as_str(),
        "windows"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "recovery"
            | "perflogs"
            | "msocache"
            | "config.msi"
            | "$winreagent"
            | "$sysreset"
            | "$windows.~bt"
            | "$windows.~ws"
            | "$getcurrent"
            | "esd"
            | "windows.old"
            | "boot"
            | "efi"
            | "documents and settings"
            | "system volume information"
            | "$recycle.bin"
            | "$extend"
            | "windowsapps"
            | "winsxs"
            | "appdata"
    ) {
        return true;
    }
    // Optional: Cache- und Build-Ordner.
    if !skip_cache {
        return false;
    }
    matches!(
        name.as_str(),
        "node_modules"
            | ".git"
            | "__pycache__"
            | ".venv"
            | "venv"
            | "target"
            | "inetcache"
            | "temporary internet files"
            | "onedrivetemp"
    )
}

/// Erste und letzte 256 KiB plus Größe. Schnell genug für ganze Laufwerke.
fn drive_dup_quick_hash(path: &Path, size: u64) -> std::io::Result<u64> {
    use std::io::{Read, Seek, SeekFrom};
    const PART: usize = 256 * 1024;
    let mut f = std::fs::File::open(path)?;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    fnv_feed(&mut hash, &size.to_le_bytes());
    let mut buf = vec![0u8; PART];
    let n = f.read(&mut buf)?;
    fnv_feed(&mut hash, &buf[..n]);
    if size > PART as u64 {
        f.seek(SeekFrom::End(-(PART as i64)))?;
        let n = f.read(&mut buf)?;
        fnv_feed(&mut hash, &buf[..n]);
    }
    Ok(hash)
}

/// Vollständiger FNV-Hash für Kandidaten bis 64 MB. Liefert `None`,
/// wenn der Scan abgebrochen wurde.
fn drive_dup_full_hash(
    path: &Path,
    size: u64,
    cancel: &AtomicBool,
) -> std::io::Result<Option<u64>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    fnv_feed(&mut hash, &size.to_le_bytes());
    let mut buf = vec![0u8; 512 * 1024];
    let mut since_update = 0usize;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        fnv_feed(&mut hash, &buf[..n]);
        since_update += n;
        if since_update >= 8 * 1024 * 1024 {
            since_update = 0;
            drive_scan_progress_mut(|p| p.bytes += 8 * 1024 * 1024);
        }
    }
    Ok(Some(hash))
}

fn read_full(r: &mut impl std::io::Read, buf: &mut [u8]) -> std::io::Result<usize> {
    use std::io::ErrorKind;
    let mut n = 0usize;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

/// Byteweiser Vergleich. Wird vor jedem Verschieben/Löschen aufgerufen,
/// damit auch ein Hash-Zusammenstoß keine falsche Datei erwischt.
/// Kopiert nur auf einen noch nicht existierenden Zielpfad. Wird beim
/// Wiederherstellen genutzt, damit vorhandene Dateien nie überschrieben werden.
fn copy_new_file(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::io::{Read, Write};
    let mut src = std::fs::File::open(from)?;
    let mut dst = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    let mut buf = vec![0u8; 512 * 1024];
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if let Err(e) = dst.write_all(&buf[..n]) {
            let _ = std::fs::remove_file(to);
            return Err(e);
        }
    }
    if let Err(e) = dst.sync_all() {
        let _ = std::fs::remove_file(to);
        return Err(e);
    }
    Ok(())
}

fn files_equal(a: &Path, b: &Path) -> std::io::Result<bool> {
    let ma = std::fs::metadata(a)?;
    let mb = std::fs::metadata(b)?;
    if ma.len() != mb.len() {
        return Ok(false);
    }
    let mut fa = std::fs::File::open(a)?;
    let mut fb = std::fs::File::open(b)?;
    let mut ba = vec![0u8; 256 * 1024];
    let mut bb = vec![0u8; 256 * 1024];
    loop {
        let na = read_full(&mut fa, &mut ba)?;
        let nb = read_full(&mut fb, &mut bb)?;
        if na != nb {
            return Ok(false);
        }
        if na == 0 {
            return Ok(true);
        }
        if ba[..na] != bb[..nb] {
            return Ok(false);
        }
    }
}

/// System-, Programm- und AppData-Pfade werden auch dann nie verschoben
/// oder gelöscht, wenn die Suche sie (ohne Überspringen) gefunden hat.
fn drive_dup_protected_path(path: &Path) -> bool {
    let s = path.to_string_lossy().to_ascii_lowercase().replace('/', "\\");
    if [
        "\\windows\\",
        "\\program files\\",
        "\\program files (x86)\\",
        "\\programdata\\",
        "\\appdata\\",
        "\\$recycle.bin\\",
        "\\system volume information\\",
        "\\windowsapps\\",
        "\\winsxs\\",
        "\\recovery\\",
        "\\boot\\",
        "\\efi\\",
        "\\$winreagent\\",
        "\\$sysreset\\",
        "\\$windows.~bt\\",
        "\\$windows.~ws\\",
        "\\$getcurrent\\",
        "\\esd\\",
        "\\windows.old\\",
        "\\perflogs\\",
        "\\msocache\\",
        "\\config.msi\\",
        "\\documents and settings\\",
        "\\users\\default\\",
        "\\users\\all users\\",
    ]
    .iter()
    .any(|part| s.contains(part))
    {
        return true;
    }
    matches!(
        path.file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
            .as_str(),
        "pagefile.sys"
            | "hiberfil.sys"
            | "swapfile.sys"
            | "bootmgr"
            | "bootmgr.efi"
            | "bootnxt"
            | "ntldr"
            | "ntdetect.com"
            | "boot.ini"
            | "dumpstack.log"
            | "dumpstack.log.tmp"
            | "ntuser.dat"
            | "ntuser.dat.log1"
            | "ntuser.dat.log2"
            | "ntuser.ini"
            | "usrclass.dat"
            | "usrclass.dat.log1"
            | "usrclass.dat.log2"
    )
}

/// Der Sammel-/Sicherungsordner darf nie in einem System-, Programm- oder
/// AppData-Pfad liegen (sonst würden Sicherungen dort abgelegt).
fn drive_dup_target_allowed(target: &Path) -> bool {
    target.parent().is_some()
        && !drive_dup_protected_path(&target.join("__easydesk_target_check__"))
}

/// Letzte Verteidigungslinie: Systemattribute, Reparse-Punkte, Cloud-
/// Platzhalter und geschützte Pfade werden nie als Duplikat aufgenommen.
fn drive_dup_is_system_path(path: &Path) -> bool {
    if drive_dup_protected_path(path) {
        return true;
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            file_is_system(&meta)
                || file_is_reparse_point(&meta)
                || file_is_cloud_placeholder(&meta)
        }
        Err(_) => true,
    }
}

fn drive_dup_category(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "heic" | "raw"
        | "svg" | "ico" => "Bilder",
        "pdf" | "doc" | "docx" | "txt" | "rtf" | "odt" | "xls" | "xlsx" | "csv" | "ppt"
        | "pptx" | "odp" | "md" | "epub" => "Dokumente",
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "mpg" | "mpeg" => {
            "Videos"
        }
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" | "mid" | "midi" | "opus" => {
            "Musik"
        }
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" | "cab" => "Archive",
        "exe" | "msi" | "dll" | "bat" | "cmd" | "ps1" | "apk" | "appx" | "msix" => {
            "Programme"
        }
        _ => "Sonstiges",
    }
}

fn sanitize_component(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().take(80) {
        if c.is_control() || "<>:\"/\\|?*".contains(c) {
            out.push('_');
        } else {
            out.push(c);
        }
    }
    let mut out = out.trim().trim_end_matches('.').to_string();
    if out.is_empty() {
        out = "Datei".to_string();
    }
    let upper = out.to_ascii_uppercase();
    let reserved = matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5"
            | "COM6" | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4"
            | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    );
    if reserved {
        out.insert(0, '_');
    }
    out
}

fn unique_dir(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    for n in 2..10_000u32 {
        let p = dir.join(format!("{name} ({n})"));
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{name} ({})", now_secs()))
}

fn unique_file(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Datei");
    let ext = path.extension().and_then(|s| s.to_str());
    for n in 2..10_000u32 {
        let candidate = match ext {
            Some(ext) if !ext.is_empty() => format!("{stem} ({n}).{ext}"),
            _ => format!("{stem} ({n})"),
        };
        let p = dir.join(candidate);
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{} ({})", stem, now_secs()))
}

/// Verschiebt eine Datei, auch über Laufwerksgrenzen. Ein `rename` bleibt
/// der schnelle Weg; nur wenn das scheitert, wird kopiert und die Quelle
/// erst nach erfolgreicher Kopie entfernt.
fn move_dup_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "Ziel existiert bereits",
        ));
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to)?;
    if let Err(e) = std::fs::remove_file(from) {
        let _ = std::fs::remove_file(to);
        return Err(e);
    }
    Ok(())
}

/// Sichert eine Datei unter Beibehaltung von Laufwerk und relativem Pfad.
fn drive_backup_path(root: &Path, original: &Path) -> PathBuf {
    let text = original.to_string_lossy();
    let (drive, rest) = if text.len() >= 3 && text.as_bytes()[1] == b':' {
        (
            text[..1].to_ascii_uppercase(),
            text[3..].trim_start_matches('\\').to_string(),
        )
    } else {
        (
            "X".to_string(),
            text.trim_start_matches('\\').to_string(),
        )
    };
    root.join(sanitize_component(&drive)).join(rest)
}

/// Kopiert eine Datei in die Sicherung und prüft sie byteweise.
/// Erst wenn diese Funktion `Ok` liefert, darf das Original bewegt werden.
fn drive_backup_file(original: &Path, backup_root: &Path) -> std::io::Result<PathBuf> {
    let mut dest = drive_backup_path(backup_root, original);
    if dest.exists() {
        let parent = dest.parent().unwrap_or(backup_root);
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Datei".to_string());
        dest = unique_file(parent, &name);
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(original, &dest)?;
    if !files_equal(original, &dest)? {
        let _ = std::fs::remove_file(&dest);
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Sicherung stimmt nicht mit dem Original überein",
        ));
    }
    // Daten vor dem Verschieben möglichst auf die Platte schreiben.
    if let Ok(f) = std::fs::File::open(&dest) {
        let _ = f.sync_all();
    }
    Ok(dest)
}

fn drive_manifest_open(backup_dir: &Path) -> std::io::Result<std::fs::File> {
    use std::io::Write;
    std::fs::create_dir_all(backup_dir)?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(backup_dir.join("manifest.jsonl"))?;
    writeln!(
        f,
        "{}",
        serde_json::to_string(&serde_json::json!({
            "event": "start",
            "created": now_secs(),
        }))
        .unwrap_or_default()
    )?;
    f.flush()?;
    Ok(f)
}

fn drive_manifest_append(
    file: &mut std::fs::File,
    entry: &DriveBackupEntry,
) -> std::io::Result<()> {
    use std::io::Write;
    let line = serde_json::to_string(entry)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    writeln!(file, "{line}")?;
    file.flush()?;
    let _ = file.sync_data();
    Ok(())
}

fn drive_manifest_finish(
    backup_dir: &Path,
    mode: DriveDupAction,
    entries: &[DriveBackupEntry],
) {
    let manifest = DriveBackupManifest {
        version: 1,
        created: drive_stamp_text(local_now_stamp()),
        mode: match mode {
            DriveDupAction::Collect => "collect".to_string(),
            DriveDupAction::Recycle => "recycle".to_string(),
        },
        entries: entries.to_vec(),
    };
    if let Ok(text) = serde_json::to_string_pretty(&manifest) {
        let _ = std::fs::write(backup_dir.join("manifest.json"), text);
    }
}

fn load_drive_backup_entries(backup_dir: &Path) -> Result<Vec<DriveBackupEntry>, String> {
    let json_path = backup_dir.join("manifest.json");
    if json_path.exists() {
        if let Ok(text) = std::fs::read_to_string(&json_path) {
            if let Ok(manifest) = serde_json::from_str::<DriveBackupManifest>(&text) {
                return Ok(manifest.entries);
            }
        }
        // Teilweise geschriebene manifest.json: auf das zeilenweise
        // Protokoll ausweichen, das vor jedem Verschieben geflusht wurde.
    }
    let jsonl_path = backup_dir.join("manifest.jsonl");
    let text = std::fs::read_to_string(&jsonl_path)
        .map_err(|e| format!("Sicherung nicht lesbar: {e}"))?;
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<DriveBackupEntry>(line) {
            entries.push(entry);
        }
    }
    if entries.is_empty() {
        Err("Keine Sicherungseinträge gefunden.".to_string())
    } else {
        Ok(entries)
    }
}

fn drive_backup_count(backup_dir: &Path) -> Option<usize> {
    load_drive_backup_entries(backup_dir).ok().map(|e| e.len())
}

fn drive_restore_from_backup(
    backup_dir: &Path,
    cancel: &AtomicBool,
) -> Result<DriveRestoreReport, String> {
    let entries = load_drive_backup_entries(backup_dir)?;
    let total = entries.len();
    let mut report = DriveRestoreReport {
        manifest: backup_dir.to_string_lossy().to_string(),
        restored: 0,
        skipped: 0,
        errors: 0,
        cancelled: false,
        failures: Vec::new(),
    };
    if let Ok(mut g) = DRIVE_RESTORE_PROGRESS.lock() {
        *g = Some(DriveRestoreProgress {
            current: String::new(),
            done: 0,
            total,
            restored: 0,
            skipped: 0,
            errors: 0,
        });
    }
    let mut done = 0usize;
    for entry in entries {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        if let Ok(mut g) = DRIVE_RESTORE_PROGRESS.lock() {
            if let Some(p) = g.as_mut() {
                p.current = entry.original.clone();
                p.done = done;
            }
        }
        let original = Path::new(&entry.original);
        let backup = Path::new(&entry.backup);
        if original.exists() {
            report.skipped += 1;
        } else if !backup.exists() {
            report.errors += 1;
            report
                .failures
                .push(format!("Sicherung fehlt: {}", entry.backup));
        } else {
            let result = (|| -> std::io::Result<()> {
                if let Some(parent) = original.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                copy_new_file(backup, original)?;
                if !files_equal(backup, original)? {
                    let _ = std::fs::remove_file(original);
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "wiederhergestellte Datei stimmt nicht mit der Sicherung überein",
                    ));
                }
                if let Ok(f) = std::fs::File::open(original) {
                    let _ = f.sync_all();
                }
                Ok(())
            })();
            match result {
                Ok(()) => report.restored += 1,
                Err(e) => {
                    report.errors += 1;
                    report
                        .failures
                        .push(format!("Wiederherstellen fehlgeschlagen: {}: {e}", entry.original));
                }
            }
        }
        done += 1;
        if let Ok(mut g) = DRIVE_RESTORE_PROGRESS.lock() {
            if let Some(p) = g.as_mut() {
                p.done = done;
                p.restored = report.restored;
                p.skipped = report.skipped;
                p.errors = report.errors;
            }
        }
    }
    Ok(report)
}

fn start_drive_restore(backup_dir: String) {
    if DRIVE_RESTORE_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    DRIVE_RESTORE_CANCEL.store(false, Ordering::SeqCst);
    if let Ok(mut g) = DRIVE_RESTORE_RESULT.lock() {
        *g = None;
    }
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            drive_restore_from_backup(Path::new(&backup_dir), &DRIVE_RESTORE_CANCEL)
        }))
        .unwrap_or_else(|_| Err("Wiederherstellung abgebrochen (interner Fehler)".to_string()));
        if let Ok(mut g) = DRIVE_RESTORE_RESULT.lock() {
            *g = Some(result);
        }
        DRIVE_RESTORE_BUSY.store(false, Ordering::SeqCst);
        wake_ui();
    });
}

fn version_tuple(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next().unwrap_or(s);
    let mut it = core.split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next().unwrap_or("0").parse().unwrap_or(0);
    let patch = it.next().unwrap_or("0").parse().unwrap_or(0);
    Some((major, minor, patch))
}

fn update_is_newer(remote: &str, local: &str) -> bool {
    match (version_tuple(remote), version_tuple(local)) {
        (Some(r), Some(l)) => r > l,
        _ => false,
    }
}

fn update_asset_url_ok(url: &str) -> bool {
    url.starts_with(&format!(
        "https://github.com/{UPDATE_REPO}/releases/download/"
    )) || url.starts_with(&format!(
        "https://api.github.com/repos/{UPDATE_REPO}/releases/assets/"
    ))
}

fn update_page_url_ok(url: &str) -> bool {
    url.starts_with(&format!("https://github.com/{UPDATE_REPO}/releases/"))
}

fn update_agent(timeout_secs: u64) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(timeout_secs)))
        .https_only(true)
        .build();
    ureq::Agent::new_with_config(config)
}

fn check_github_update() -> Result<Option<UpdateInfo>, String> {
    let agent = update_agent(20);
    let body = agent
        .get(UPDATE_API)
        .header("User-Agent", &format!("EasyDesk/{}", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("GitHub nicht erreichbar: {e}"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("GitHub-Antwort nicht lesbar: {e}"))?;
    if body.len() > 1_500_000 {
        return Err("GitHub-Antwort ist zu groß.".to_string());
    }
    let value: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("GitHub-Antwort ungültig: {e}"))?;
    let tag = value
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Release ohne Versions-Tag.".to_string())?
        .trim();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if !update_is_newer(&version, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let html_url = value
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if !update_page_url_ok(&html_url) {
        return Err("Unerwartete Release-URL.".to_string());
    }
    let assets = value
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let find_asset = |name: &str| {
        assets
            .iter()
            .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(name))
    };
    let exe = find_asset("EasyDesk.exe")
        .ok_or_else(|| "Release enthält keine EasyDesk.exe.".to_string())?;
    let sha = find_asset("EasyDesk.exe.sha256")
        .ok_or_else(|| "Release enthält keine SHA256-Datei.".to_string())?;
    let exe_url = exe
        .get("browser_download_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let sha_url = sha
        .get("browser_download_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if !update_asset_url_ok(&exe_url) || !update_asset_url_ok(&sha_url) {
        return Err("Unerwartete Download-URL im Release.".to_string());
    }
    let asset_size = exe.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
    if asset_size == 0 || asset_size > UPDATE_MAX_BYTES {
        return Err("Release-EXE hat eine unerwartete Größe.".to_string());
    }
    let notes = value
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(8000)
        .collect::<String>();
    let published_at = value
        .get("published_at")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Ok(Some(UpdateInfo {
        version,
        tag: tag.to_string(),
        html_url,
        notes,
        exe_url,
        sha_url,
        asset_size,
        published_at,
    }))
}

fn start_update_check() {
    if UPDATE_CHECK_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Ok(mut g) = UPDATE_CHECK_RESULT.lock() {
        *g = None;
    }
    std::thread::spawn(|| {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            check_github_update,
        ))
        .unwrap_or_else(|_| Err("Update-Prüfung abgebrochen (interner Fehler)".to_string()));
        if let Ok(mut g) = UPDATE_CHECK_RESULT.lock() {
            *g = Some(result);
        }
        UPDATE_CHECK_BUSY.store(false, Ordering::SeqCst);
        wake_ui();
    });
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 512 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn update_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("EasyDesk").join("update")
}

fn cleanup_update_temp() {
    let dir = update_dir();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with("updater-") || name.ends_with(".part") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

fn download_update(info: &UpdateInfo, cancel: &AtomicBool) -> Result<UpdateReady, String> {
    if !update_asset_url_ok(&info.exe_url) || !update_asset_url_ok(&info.sha_url) {
        return Err("Download-URL ist nicht erlaubt.".to_string());
    }
    let agent = update_agent(300);
    let sha_text = agent
        .get(&info.sha_url)
        .header("User-Agent", &format!("EasyDesk/{}", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("SHA256-Datei nicht erreichbar: {e}"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("SHA256-Datei nicht lesbar: {e}"))?;
    if sha_text.len() > 4096 {
        return Err("SHA256-Datei ist zu groß.".to_string());
    }
    let expected = sha_text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("SHA256-Datei ist ungültig.".to_string());
    }
    let tag_dir = update_dir().join(sanitize_component(&info.tag));
    std::fs::create_dir_all(&tag_dir).map_err(|e| format!("Update-Ordner: {e}"))?;
    let final_path = tag_dir.join("EasyDesk.exe");
    let part_path = tag_dir.join("EasyDesk.exe.part");
    let _ = std::fs::remove_file(&part_path);
    if let Ok(mut g) = UPDATE_DOWNLOAD_PROGRESS.lock() {
        *g = (0, info.asset_size.max(1));
    }
    let mut response = agent
        .get(&info.exe_url)
        .header("User-Agent", &format!("EasyDesk/{}", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("Update-Download fehlgeschlagen: {e}"))?;
    let mut reader = response.body_mut().as_reader();
    let mut out = std::fs::File::create(&part_path)
        .map_err(|e| format!("Update-Datei nicht anlegbar: {e}"))?;
    use std::io::{Read, Write};
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(&part_path);
            return Err("Download abgebrochen.".to_string());
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Update-Download unterbrochen: {e}"))?;
        if n == 0 {
            break;
        }
        done = done.saturating_add(n as u64);
        if done > UPDATE_MAX_BYTES {
            let _ = std::fs::remove_file(&part_path);
            return Err("Update ist größer als erlaubt.".to_string());
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("Update-Datei nicht schreibbar: {e}"))?;
        if let Ok(mut g) = UPDATE_DOWNLOAD_PROGRESS.lock() {
            *g = (done, info.asset_size.max(done).max(1));
        }
    }
    out.sync_all()
        .map_err(|e| format!("Update-Datei nicht synchronisierbar: {e}"))?;
    drop(out);
    let actual = sha256_file(&part_path)
        .map_err(|e| format!("SHA256 der Update-Datei: {e}"))?;
    if actual != expected {
        let _ = std::fs::remove_file(&part_path);
        return Err("SHA256 stimmt nicht überein. Update verworfen.".to_string());
    }
    let _ = std::fs::remove_file(&final_path);
    std::fs::rename(&part_path, &final_path)
        .map_err(|e| format!("Update-Datei nicht abschließbar: {e}"))?;
    Ok(UpdateReady {
        version: info.version.clone(),
        tag: info.tag.clone(),
        path: final_path,
        sha256: expected,
    })
}

fn start_update_download(info: UpdateInfo) {
    if UPDATE_DOWNLOAD_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    UPDATE_DOWNLOAD_CANCEL.store(false, Ordering::SeqCst);
    if let Ok(mut g) = UPDATE_DOWNLOAD_RESULT.lock() {
        *g = None;
    }
    if let Ok(mut g) = UPDATE_DOWNLOAD_PROGRESS.lock() {
        *g = (0, info.asset_size.max(1));
    }
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            download_update(&info, &UPDATE_DOWNLOAD_CANCEL)
        }))
        .unwrap_or_else(|_| Err("Update-Download abgebrochen (interner Fehler)".to_string()));
        if let Ok(mut g) = UPDATE_DOWNLOAD_RESULT.lock() {
            *g = Some(result);
        }
        UPDATE_DOWNLOAD_BUSY.store(false, Ordering::SeqCst);
        wake_ui();
    });
}

#[cfg(target_os = "windows")]
fn updater_message(text: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: isize, text: *const u16, title: *const u16, flags: u32) -> i32;
    }
    let text: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let title: Vec<u16> = "EasyDesk Update"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe { MessageBoxW(0, text.as_ptr(), title.as_ptr(), 0x0000_0010) };
}

#[cfg(not(target_os = "windows"))]
fn updater_message(text: &str) {
    eprintln!("{text}");
}

fn updater_log(text: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(update_dir());
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(update_dir().join("update.log"))
    {
        let _ = writeln!(f, "{} {text}", now_secs());
    }
}

#[cfg(target_os = "windows")]
fn wait_for_pid(pid: u32) {
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn WaitForSingleObject(handle: isize, millis: u32) -> u32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    if pid == 0 {
        return;
    }
    let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
    if handle != 0 {
        unsafe {
            let _ = WaitForSingleObject(handle, 120_000);
            let _ = CloseHandle(handle);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn wait_for_pid(_pid: u32) {}

fn run_updater(current: &Path, new: &Path, pid: u32, expected: &str) -> Result<(), String> {
    if !current.exists() {
        return Err(format!("Aktuelle EXE fehlt: {}", current.display()));
    }
    if !new.exists() {
        return Err(format!("Neue EXE fehlt: {}", new.display()));
    }
    if current == new {
        return Err("Aktuelle und neue EXE sind identisch.".to_string());
    }
    let actual = sha256_file(new).map_err(|e| format!("Neue EXE nicht lesbar: {e}"))?;
    if actual != expected.to_ascii_lowercase() {
        return Err("Neue EXE hat eine falsche SHA256.".to_string());
    }
    updater_log(&format!(
        "Update startet: {} -> {} (PID {pid})",
        new.display(),
        current.display()
    ));
    wait_for_pid(pid);
    std::thread::sleep(std::time::Duration::from_millis(800));
    let file_name = current
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "EasyDesk.exe".to_string());
    let old = current.with_file_name(format!("{file_name}.old"));
    let _ = std::fs::remove_file(&old);
    let mut renamed = false;
    for _ in 0..20 {
        if std::fs::rename(current, &old).is_ok() {
            renamed = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    if !renamed {
        return Err("Aktuelle EXE ist noch gesperrt.".to_string());
    }
    let mut copied = false;
    let mut last_err = String::new();
    for _ in 0..20 {
        match std::fs::copy(new, current) {
            Ok(_) => {
                copied = true;
                break;
            }
            Err(e) => {
                last_err = e.to_string();
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
    if !copied {
        let _ = std::fs::rename(&old, current);
        return Err(format!("Neue EXE nicht kopierbar: {last_err}"));
    }
    let verified = sha256_file(current)
        .map(|h| h == expected.to_ascii_lowercase())
        .unwrap_or(false);
    if !verified {
        let _ = std::fs::remove_file(current);
        let _ = std::fs::rename(&old, current);
        return Err("Kopie der neuen EXE ist beschädigt.".to_string());
    }
    match std::process::Command::new(current).spawn() {
        Ok(_) => {
            let _ = std::fs::remove_file(new);
            updater_log("Update erfolgreich; neue EXE gestartet.");
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(current);
            let _ = std::fs::rename(&old, current);
            let _ = std::process::Command::new(current).spawn();
            Err(format!("Neue EXE nicht startbar: {e}"))
        }
    }
}

fn apply_update_if_requested() -> bool {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args
        .get(1)
        .map(|a| a.to_string_lossy() == "--apply-update")
        .unwrap_or(false)
    {
        let result = if args.len() < 6 {
            Err("Ungültige Update-Argumente.".to_string())
        } else {
            let current = PathBuf::from(&args[2]);
            let new = PathBuf::from(&args[3]);
            let pid = args[4]
                .to_string_lossy()
                .parse::<u32>()
                .unwrap_or(0);
            let sha = args[5].to_string_lossy().to_string();
            run_updater(&current, &new, pid, &sha)
        };
        if let Err(e) = result {
            updater_log(&format!("Update fehlgeschlagen: {e}"));
            updater_message(&format!(
                "EasyDesk konnte nicht aktualisiert werden:\n{e}\n\nDie bisherige Version bleibt erhalten."
            ));
        }
        return true;
    }
    false
}

fn drive_stamp_text(stamp: u64) -> String {
    let year = stamp / 100_000_000;
    let month = (stamp / 1_000_000) % 100;
    let day = (stamp / 10_000) % 100;
    let hour = (stamp / 100) % 100;
    let minute = stamp % 100;
    format!("{year:04}-{month:02}-{day:02}_{hour:02}{minute:02}")
}

fn drive_group_from_files(
    mut files: Vec<ScanFile>,
    exact: bool,
) -> (Option<DriveDupGroup>, bool) {
    // Doppelte Absicherung: selbst wenn ein Kandidat durch das Verzeichnis-
    // filter gerutscht wäre, landet keine Systemdatei in den Ergebnissen.
    files.retain(|f| !drive_dup_is_system_path(&f.path));
    if files.len() < 2 {
        return (None, false);
    }
    let truncated = files.len() > DRIVE_DUP_MAX_GROUP_FILES;
    if truncated {
        files.truncate(DRIVE_DUP_MAX_GROUP_FILES);
    }
    // Älteste zuerst; sie bleibt standardmäßig erhalten.
    files.sort_by(|a, b| {
        a.modified
            .unwrap_or(u64::MAX)
            .cmp(&b.modified.unwrap_or(u64::MAX))
            .then_with(|| a.path.cmp(&b.path))
    });
    let size = files[0].size;
    let files: Vec<DriveDupFile> = files
        .into_iter()
        .map(|f| DriveDupFile {
            name: f
                .path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| f.path.to_string_lossy().to_string()),
            path: f.path.to_string_lossy().to_string(),
            size: f.size,
            modified: f.modified,
        })
        .collect();
    (
        Some(DriveDupGroup {
            size,
            exact,
            files,
            keep: 0,
        }),
        truncated,
    )
}

fn scan_drive_duplicates(
    roots: Vec<String>,
    min_size: u64,
    skip_cache: bool,
    excludes: Vec<PathBuf>,
) -> Result<DriveDupReport, String> {
    let started = Instant::now();
    let mut scanned = 0usize;
    let mut errors = 0usize;
    let mut limited = false;
    let mut cancelled = false;
    let mut all_files: Vec<ScanFile> = Vec::new();

    'scan: for root in &roots {
        if drive_dup_cancel() {
            cancelled = true;
            break;
        }
        let root_path = PathBuf::from(root);
        if !root_path.exists() {
            errors += 1;
            continue;
        }
        let mut stack = vec![root_path.clone()];
        while let Some(dir) = stack.pop() {
            if drive_dup_cancel() {
                cancelled = true;
                break 'scan;
            }
            if all_files.len() >= DRIVE_DUP_MAX_FILES
                || started.elapsed() > DRIVE_DUP_SCAN_LIMIT
            {
                limited = true;
                break 'scan;
            }
            drive_scan_progress_mut(|p| {
                p.phase = "Dateien sammeln".to_string();
                p.current = dir.to_string_lossy().to_string();
                p.scanned = scanned;
                p.candidates = all_files.len();
            });
            let rd = match std::fs::read_dir(&dir) {
                Ok(rd) => rd,
                Err(_) => {
                    errors += 1;
                    continue;
                }
            };
            for entry in rd.flatten() {
                if drive_dup_cancel() {
                    cancelled = true;
                    break 'scan;
                }
                let path = entry.path();
                let meta = match std::fs::symlink_metadata(&path) {
                    Ok(m) => m,
                    Err(_) => {
                        errors += 1;
                        continue;
                    }
                };
                if file_is_reparse_point(&meta) {
                    continue;
                }
                if meta.is_dir() {
                    if drive_dup_skip_dir(&path, skip_cache, &excludes) {
                        continue;
                    }
                    stack.push(path);
                    continue;
                }
                if !meta.is_file() {
                    continue;
                }
                // Systemdateien und geschützte Pfade kommen NIE in die
                // Kandidatenliste, auch wenn das AppData-Option aus ist.
                if drive_dup_protected_path(&path)
                    || file_is_system(&meta)
                    || file_is_reparse_point(&meta)
                    || file_is_cloud_placeholder(&meta)
                {
                    continue;
                }
                scanned += 1;
                if scanned % 500 == 0 {
                    drive_scan_progress_mut(|p| {
                        p.scanned = scanned;
                        p.current = path.to_string_lossy().to_string();
                    });
                }
                let size = meta.len();
                if size < min_size.max(1) {
                    continue;
                }
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs());
                all_files.push(ScanFile {
                    path,
                    size,
                    modified,
                });
                if all_files.len() >= DRIVE_DUP_MAX_FILES {
                    limited = true;
                    break 'scan;
                }
            }
        }
    }

    // Nach Größe gruppieren: nur gleiche Größen können Duplikate sein.
    let mut by_size: HashMap<u64, Vec<ScanFile>> = HashMap::new();
    for f in all_files {
        by_size.entry(f.size).or_default().push(f);
    }
    let mut size_groups: Vec<Vec<ScanFile>> = by_size
        .into_values()
        .filter(|v| v.len() >= 2)
        .collect();
    // Größtes Sparpotenzial zuerst; das Limit soll nicht die dicken
    // Gruppen abschneiden.
    size_groups.sort_by_key(|v| {
        std::cmp::Reverse(v[0].size.saturating_mul(v.len() as u64))
    });
    let candidates: usize = size_groups.iter().map(|v| v.len()).sum();

    drive_scan_progress_mut(|p| {
        p.phase = "Inhalte vergleichen".to_string();
        p.current.clear();
        p.scanned = scanned;
        p.candidates = candidates;
        p.hashed = 0;
    });

    let mut compared = 0usize;
    let mut groups: Vec<DriveDupGroup> = Vec::new();
    let mut group_limit_hit = false;

    'sizes: for size_group in size_groups {
        if drive_dup_cancel() {
            cancelled = true;
            break;
        }
        if started.elapsed() > DRIVE_DUP_SCAN_LIMIT {
            limited = true;
            break;
        }
        // Stufe 1: schneller Hash über Kopf und Ende.
        let mut quick: HashMap<u64, Vec<ScanFile>> = HashMap::new();
        for f in size_group {
            if drive_dup_cancel() {
                cancelled = true;
                break 'sizes;
            }
            drive_scan_progress_mut(|p| p.current = f.path.to_string_lossy().to_string());
            match drive_dup_quick_hash(&f.path, f.size) {
                Ok(h) => quick.entry(h).or_default().push(f),
                Err(_) => errors += 1,
            }
            compared += 1;
            drive_scan_progress_mut(|p| p.hashed = compared);
        }
        for quick_group in quick.into_values() {
            if quick_group.len() < 2 {
                continue;
            }
            let size = quick_group[0].size;
            if size <= DRIVE_DUP_FULL_HASH_LIMIT {
                // Stufe 2: kleine Kandidaten vollständig hashen.
                let mut full: HashMap<u64, Vec<ScanFile>> = HashMap::new();
                for f in quick_group {
                    if drive_dup_cancel() {
                        cancelled = true;
                        break 'sizes;
                    }
                    drive_scan_progress_mut(|p| {
                        p.current = f.path.to_string_lossy().to_string()
                    });
                    match drive_dup_full_hash(&f.path, f.size, &DRIVE_SCAN_CANCEL) {
                        Ok(Some(h)) => {
                            full.entry(h).or_default().push(f);
                        }
                        Ok(None) => {
                            cancelled = true;
                            break 'sizes;
                        }
                        Err(_) => errors += 1,
                    }
                }
                for group_files in full.into_values() {
                    let (group, truncated) = drive_group_from_files(group_files, true);
                    if truncated {
                        limited = true;
                    }
                    if let Some(g) = group {
                        groups.push(g);
                        if groups.len() >= DRIVE_DUP_MAX_GROUPS {
                            group_limit_hit = true;
                            break 'sizes;
                        }
                    }
                }
            } else {
                // Große Dateien: Kopf/Ende reicht für die Vorschau; vor
                // dem Verschieben wird byteweise verglichen.
                let (group, truncated) = drive_group_from_files(quick_group, false);
                if truncated {
                    limited = true;
                }
                if let Some(g) = group {
                    groups.push(g);
                    if groups.len() >= DRIVE_DUP_MAX_GROUPS {
                        group_limit_hit = true;
                        break 'sizes;
                    }
                }
            }
            drive_scan_progress_mut(|p| p.groups = groups.len());
        }
    }
    if group_limit_hit {
        limited = true;
    }

    groups.sort_by(|a, b| {
        let wa = a.size.saturating_mul(a.files.len().saturating_sub(1) as u64);
        let wb = b.size.saturating_mul(b.files.len().saturating_sub(1) as u64);
        wb.cmp(&wa)
    });
    if groups.len() > DRIVE_DUP_MAX_GROUPS {
        groups.truncate(DRIVE_DUP_MAX_GROUPS);
        limited = true;
    }

    drive_scan_progress_mut(|p| {
        p.phase = "Fertig".to_string();
        p.groups = groups.len();
        p.hashed = compared;
    });

    Ok(DriveDupReport {
        roots,
        groups,
        scanned,
        candidates,
        compared,
        errors,
        limited,
        cancelled,
        elapsed_secs: started.elapsed().as_secs(),
        min_size,
    })
}

fn start_drive_scan(
    roots: Vec<String>,
    min_size: u64,
    skip_cache: bool,
    excludes: Vec<PathBuf>,
) {
    if DRIVE_SCAN_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    DRIVE_SCAN_CANCEL.store(false, Ordering::SeqCst);
    if let Ok(mut g) = DRIVE_SCAN_RESULT.lock() {
        *g = None;
    }
    if let Ok(mut g) = DRIVE_SCAN_PROGRESS.lock() {
        *g = Some(DriveScanProgress {
            phase: "Vorbereiten".to_string(),
            current: String::new(),
            scanned: 0,
            candidates: 0,
            hashed: 0,
            groups: 0,
            bytes: 0,
            started: Instant::now(),
        });
    }
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            scan_drive_duplicates(roots, min_size, skip_cache, excludes)
        }))
        .unwrap_or_else(|_| Err("Scan abgebrochen (interner Fehler)".to_string()));
        if let Ok(mut g) = DRIVE_SCAN_RESULT.lock() {
            *g = Some(result);
        }
        DRIVE_SCAN_BUSY.store(false, Ordering::SeqCst);
        wake_ui();
    });
}

fn drive_action_plans(report: &DriveDupReport) -> Vec<DriveMovePlan> {
    let mut plans = Vec::new();
    for group in &report.groups {
        if group.files.len() < 2 {
            continue;
        }
        let keep_idx = group.keep.min(group.files.len() - 1);
        let keep = &group.files[keep_idx];
        let files: Vec<String> = group
            .files
            .iter()
            .enumerate()
            .filter(|(i, f)| {
                *i != keep_idx && !drive_dup_is_system_path(Path::new(&f.path))
            })
            .map(|(_, f)| f.path.clone())
            .collect();
        if files.is_empty() {
            continue;
        }
        plans.push(DriveMovePlan {
            keep_path: keep.path.clone(),
            name: keep.name.clone(),
            category: drive_dup_category(&keep.name).to_string(),
            size: group.size,
            files,
        });
    }
    plans
}

fn drive_move_total(plans: &[DriveMovePlan]) -> usize {
    plans.iter().map(|p| p.files.len()).sum()
}

fn drive_action_backup(
    file: &Path,
    backup_root: &Path,
    manifest: &mut std::fs::File,
    entries: &mut Vec<DriveBackupEntry>,
) -> Result<(PathBuf, u64), String> {
    let backup = drive_backup_file(file, backup_root)
        .map_err(|e| format!("Sicherung fehlgeschlagen: {}: {e}", file.display()))?;
    let size = std::fs::metadata(&backup).map(|m| m.len()).unwrap_or(0);
    let entry = DriveBackupEntry {
        original: file.to_string_lossy().to_string(),
        backup: backup.to_string_lossy().to_string(),
        size,
    };
    drive_manifest_append(manifest, &entry)
        .map_err(|e| format!("Sicherungsprotokoll: {e}"))?;
    entries.push(entry);
    Ok((backup, size))
}

fn drive_run_action(
    mode: DriveDupAction,
    plans: Vec<DriveMovePlan>,
    target: PathBuf,
) -> Result<DriveMoveReport, String> {
    let total = drive_move_total(&plans);
    let mut report = DriveMoveReport {
        mode,
        target: String::new(),
        moved: 0,
        skipped: 0,
        errors: 0,
        cancelled: false,
        done_paths: Vec::new(),
        failures: Vec::new(),
        backup_dir: String::new(),
        backed_up: 0,
        backup_bytes: 0,
    };
    if total == 0 {
        return Ok(report);
    }
    if !drive_dup_target_allowed(&target) {
        return Err(
            "Der Zielordner liegt in einem System-, Programm- oder AppData-Pfad."
                .to_string(),
        );
    }
    let stamp = drive_stamp_text(local_now_stamp());
    let backup_parent = target.join("Sicherung");
    if let Err(e) = std::fs::create_dir_all(&backup_parent) {
        return Err(format!(
            "Sicherungsordner konnte nicht angelegt werden: {}: {e}",
            backup_parent.display()
        ));
    }
    // Eindeutiger Ordner, damit zwei Aktionen in derselben Minute nicht
    // dieselben Protokolle und Dateien vermischen.
    let backup_root = unique_dir(&backup_parent, &stamp);
    // Ohne beschreibbares Sicherungsprotokoll wird nichts bewegt.
    let mut manifest_file = drive_manifest_open(&backup_root)
        .map_err(|e| format!("Sicherungsordner konnte nicht angelegt werden: {e}"))?;
    let mut entries: Vec<DriveBackupEntry> = Vec::new();
    report.backup_dir = backup_root.to_string_lossy().to_string();
    let phase = match mode {
        DriveDupAction::Collect => "Sicherung + Sammeln",
        DriveDupAction::Recycle => "Sicherung + Papierkorb",
    };
    let mut done = 0usize;
    let mut bytes = 0u64;
    match mode {
        DriveDupAction::Collect => {
            let root = unique_dir(&target, &stamp);
            report.target = root.to_string_lossy().to_string();
            for (plan_idx, plan) in plans.iter().enumerate() {
                if DRIVE_MOVE_CANCEL.load(Ordering::Relaxed) {
                    report.cancelled = true;
                    break;
                }
                let cat_dir = root.join(&plan.category);
                let folder_name = format!(
                    "{:03} - {}",
                    plan_idx + 1,
                    sanitize_component(&plan.name)
                );
                let mut folder: Option<PathBuf> = None;
                let mut manifest: Vec<String> = Vec::new();
                for file in &plan.files {
                    if DRIVE_MOVE_CANCEL.load(Ordering::Relaxed) {
                        report.cancelled = true;
                        break;
                    }
                    drive_move_progress_mut(|p| {
                        p.phase = phase.to_string();
                        p.current = file.clone();
                        p.done = done;
                        p.bytes = bytes;
                    });
                    // Letzte Sicherung: Systempfade werden auch hier nie
                    // angefasst, selbst wenn ein Plan manipuliert wäre.
                    if drive_dup_is_system_path(Path::new(file)) {
                        report.skipped += 1;
                        report
                            .failures
                            .push(format!("Systempfad geschützt: {file}"));
                        done += 1;
                        drive_move_progress_mut(|p| {
                            p.done = done;
                            p.skipped = report.skipped;
                        });
                        continue;
                    }
                    // Vor dem Verschieben byteweise prüfen.
                    match files_equal(Path::new(&plan.keep_path), Path::new(file)) {
                        Ok(true) => {}
                        Ok(false) => {
                            report.skipped += 1;
                            report
                                .failures
                                .push(format!("Nicht identisch, übersprungen: {file}"));
                            done += 1;
                            continue;
                        }
                        Err(e) => {
                            report.errors += 1;
                            report.failures.push(format!("Vergleich fehlgeschlagen: {file}: {e}"));
                            done += 1;
                            continue;
                        }
                    }
                    // 1. Sicherung anlegen und protokollieren.
                    let (backup_path, backup_size) = match drive_action_backup(
                        Path::new(file),
                        &backup_root,
                        &mut manifest_file,
                        &mut entries,
                    ) {
                        Ok(v) => v,
                        Err(e) => {
                            report.errors += 1;
                            report.failures.push(e);
                            done += 1;
                            drive_move_progress_mut(|p| {
                                p.done = done;
                                p.errors = report.errors;
                            });
                            continue;
                        }
                    };
                    report.backed_up += 1;
                    report.backup_bytes = report.backup_bytes.saturating_add(backup_size);
                    bytes = bytes.saturating_add(backup_size);
                    // 2. Unmittelbar vor dem Verschieben erneut vergleichen
                    //    (Datei könnte sich während der Sicherung geändert haben).
                    match files_equal(Path::new(file), &backup_path) {
                        Ok(true) => {}
                        Ok(false) => {
                            report.skipped += 1;
                            report
                                .failures
                                .push(format!("Nach Sicherung geändert, übersprungen: {file}"));
                            done += 1;
                            drive_move_progress_mut(|p| {
                                p.done = done;
                                p.skipped = report.skipped;
                                p.backed_up = report.backed_up;
                                p.bytes = bytes;
                            });
                            continue;
                        }
                        Err(e) => {
                            report.errors += 1;
                            report
                                .failures
                                .push(format!("Sicherung nicht vergleichbar: {file}: {e}"));
                            done += 1;
                            continue;
                        }
                    }
                    // 3. Erst jetzt den Zielordner anlegen und verschieben.
                    if folder.is_none() {
                        if let Err(e) = std::fs::create_dir_all(&cat_dir) {
                            report.errors += 1;
                            report.failures.push(format!(
                                "Zielordner nicht anlegbar: {}: {e}",
                                cat_dir.display()
                            ));
                            done += 1;
                            continue;
                        }
                        let f = unique_dir(&cat_dir, &folder_name);
                        if let Err(e) = std::fs::create_dir_all(&f) {
                            report.errors += 1;
                            report.failures.push(format!(
                                "Zielordner nicht anlegbar: {}: {e}",
                                f.display()
                            ));
                            done += 1;
                            continue;
                        }
                        folder = Some(f);
                    }
                    let folder = folder.as_ref().unwrap();
                    let name = Path::new(file)
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Datei".to_string());
                    let dst = unique_file(folder, &name);
                    match move_dup_file(Path::new(file), &dst) {
                        Ok(()) => {
                            report.moved += 1;
                            report.done_paths.push(file.clone());
                            manifest.push(format!(
                                "{} -> {}",
                                file,
                                dst.to_string_lossy()
                            ));
                        }
                        Err(e) => {
                            report.errors += 1;
                            report
                                .failures
                                .push(format!("Verschieben fehlgeschlagen: {file}: {e}"));
                        }
                    }
                    done += 1;
                    drive_move_progress_mut(|p| {
                        p.phase = phase.to_string();
                        p.done = done;
                        p.moved = report.moved;
                        p.skipped = report.skipped;
                        p.errors = report.errors;
                        p.backed_up = report.backed_up;
                        p.bytes = bytes;
                    });
                }
                if let Some(folder) = folder {
                    let mut text = format!("Behalten: {}\n", plan.keep_path);
                    text.push_str("Verschobene Duplikate:\n");
                    for line in &manifest {
                        text.push_str("- ");
                        text.push_str(line);
                        text.push('\n');
                    }
                    text.push_str(&format!(
                        "Sicherung: {}\n",
                        backup_root.display()
                    ));
                    let _ = std::fs::write(folder.join("quellen.txt"), text);
                }
                if report.cancelled {
                    break;
                }
            }
        }
        DriveDupAction::Recycle => {
            report.target.clear();
            let mut valid: Vec<String> = Vec::new();
            for plan in &plans {
                if DRIVE_MOVE_CANCEL.load(Ordering::Relaxed) {
                    report.cancelled = true;
                    break;
                }
                for file in &plan.files {
                    if DRIVE_MOVE_CANCEL.load(Ordering::Relaxed) {
                        report.cancelled = true;
                        break;
                    }
                    drive_move_progress_mut(|p| {
                        p.phase = phase.to_string();
                        p.current = file.clone();
                        p.done = done;
                        p.bytes = bytes;
                    });
                    if drive_dup_is_system_path(Path::new(file)) {
                        report.skipped += 1;
                        report
                            .failures
                            .push(format!("Systempfad geschützt: {file}"));
                        done += 1;
                        drive_move_progress_mut(|p| {
                            p.done = done;
                            p.skipped = report.skipped;
                        });
                        continue;
                    }
                    match files_equal(Path::new(&plan.keep_path), Path::new(file)) {
                        Ok(true) => {
                            match drive_action_backup(
                                Path::new(file),
                                &backup_root,
                                &mut manifest_file,
                                &mut entries,
                            ) {
                                Ok((backup_path, backup_size)) => {
                                    report.backed_up += 1;
                                    report.backup_bytes =
                                        report.backup_bytes.saturating_add(backup_size);
                                    bytes = bytes.saturating_add(backup_size);
                                    if files_equal(Path::new(file), &backup_path).unwrap_or(false) {
                                        valid.push(file.clone());
                                    } else {
                                        report.skipped += 1;
                                        report.failures.push(format!(
                                            "Nach Sicherung geändert, übersprungen: {file}"
                                        ));
                                    }
                                }
                                Err(e) => {
                                    report.errors += 1;
                                    report.failures.push(e);
                                }
                            }
                        }
                        Ok(false) => {
                            report.skipped += 1;
                            report
                                .failures
                                .push(format!("Nicht identisch, übersprungen: {file}"));
                        }
                        Err(e) => {
                            report.errors += 1;
                            report.failures.push(format!("Vergleich fehlgeschlagen: {file}: {e}"));
                        }
                    }
                    done += 1;
                    drive_move_progress_mut(|p| {
                        p.phase = phase.to_string();
                        p.done = done;
                        p.skipped = report.skipped;
                        p.errors = report.errors;
                        p.backed_up = report.backed_up;
                        p.bytes = bytes;
                    });
                }
                if report.cancelled {
                    break;
                }
            }
            if !report.cancelled && !valid.is_empty() {
                if recycle_paths(&valid) {
                    report.moved = valid.len();
                    report.done_paths = valid;
                } else {
                    report.errors += valid.len();
                    report
                        .failures
                        .push("Papierkorb: Windows hat die Aktion abgebrochen.".to_string());
                }
            }
        }
    }
    drop(manifest_file);
    if report.backed_up > 0 {
        drive_manifest_finish(&backup_root, mode, &entries);
    } else {
        let _ = std::fs::remove_dir_all(&backup_root);
        report.backup_dir.clear();
    }
    if mode == DriveDupAction::Collect && report.moved == 0 {
        report.target.clear();
    }
    drive_move_progress_mut(|p| {
        p.phase = "Fertig".to_string();
        p.done = done;
        p.moved = report.moved;
        p.skipped = report.skipped;
        p.errors = report.errors;
        p.backed_up = report.backed_up;
        p.bytes = bytes;
    });
    Ok(report)
}

fn start_drive_move(mode: DriveDupAction, plans: Vec<DriveMovePlan>, target: String) {
    if DRIVE_MOVE_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    DRIVE_MOVE_CANCEL.store(false, Ordering::SeqCst);
    if let Ok(mut g) = DRIVE_MOVE_RESULT.lock() {
        *g = None;
    }
    let total = drive_move_total(&plans);
    if let Ok(mut g) = DRIVE_MOVE_PROGRESS.lock() {
        *g = Some(DriveMoveProgress {
            phase: "Sicherung wird vorbereitet".to_string(),
            current: String::new(),
            done: 0,
            total,
            moved: 0,
            skipped: 0,
            errors: 0,
            backed_up: 0,
            bytes: 0,
        });
    }
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            drive_run_action(mode, plans, PathBuf::from(target))
        }))
        .unwrap_or_else(|_| Err("Aktion abgebrochen (interner Fehler)".to_string()));
        if let Ok(mut g) = DRIVE_MOVE_RESULT.lock() {
            *g = Some(result);
        }
        DRIVE_MOVE_BUSY.store(false, Ordering::SeqCst);
        wake_ui();
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Boxes,
    Documents,
    Cleanup,
    Ai,
    Wallpapers,
    Personalization,
    Widgets,
    Updates,
}

impl Page {
    const ALL: [Page; 8] = [
        Page::Boxes,
        Page::Documents,
        Page::Cleanup,
        Page::Ai,
        Page::Wallpapers,
        Page::Personalization,
        Page::Widgets,
        Page::Updates,
    ];

    fn label(self) -> &'static str {
        match self {
            Page::Boxes => "Boxen",
            Page::Documents => "Dokumente",
            Page::Cleanup => "Aufräumen",
            Page::Ai => "KI",
            Page::Wallpapers => "Hintergrundbilder",
            Page::Personalization => "Personalisierung",
            Page::Widgets => "Widgets",
            Page::Updates => "Update",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Box,
    Folders,
    Appearance,
    Organization,
    QuickActions,
    Layout,
}

impl Tab {
    const ALL: [Tab; 6] = [
        Tab::Box,
        Tab::Folders,
        Tab::Appearance,
        Tab::Organization,
        Tab::QuickActions,
        Tab::Layout,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::Box => "Box",
            Tab::Folders => "Ordner",
            Tab::Appearance => "Erscheinungsbild",
            Tab::Organization => "Organisation",
            Tab::QuickActions => "Schnelle Aktionen",
            Tab::Layout => "Layout",
        }
    }
}

/// Ablage für Verknüpfungen, die in einer Box liegen. Dadurch verschwinden
/// sie vom echten Desktop (keine Doppelungen), genau wie bei iTop.
fn box_store_dir() -> std::path::PathBuf {
    model::app_dir().join("Boxen")
}

/// Alle Datei-Verschiebungen seit dem letzten Undo-Punkt. Damit lässt sich
/// eine Aktion komplett rückgängig machen.
static FILE_MOVES: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

fn take_file_moves() -> Vec<(String, String)> {
    match FILE_MOVES.lock() {
        Ok(mut g) => std::mem::take(&mut *g),
        Err(_) => Vec::new(),
    }
}

fn record_move(from: &str, to: &str) {
    if let Ok(mut g) = FILE_MOVES.lock() {
        g.push((from.to_string(), to.to_string()));
    }
}

fn is_on_desktop(p: &std::path::Path) -> bool {
    let s = p.to_string_lossy().to_ascii_lowercase();
    s.contains("\\desktop\\") || s.contains("\\public\\desktop\\")
}

fn unique_path(dir: &std::path::Path, name: &std::ffi::OsStr) -> std::path::PathBuf {
    let mut dst = dir.join(name);
    if !dst.exists() {
        return dst;
    }
    let p = std::path::Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Eintrag".to_string());
    let ext = p
        .extension()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut i = 1;
    loop {
        let n = if ext.is_empty() {
            format!("{stem}-{i}")
        } else {
            format!("{stem}-{i}.{ext}")
        };
        dst = dir.join(n);
        if !dst.exists() {
            return dst;
        }
        i += 1;
    }
}

/// Verschiebt ein Desktop-Element (Verknüpfung, Datei oder Ordner) in die
/// Box-Ablage, damit es nicht doppelt erscheint.
/// Teilt dem Windows-Explorer sofort mit, dass sich ein Ordner (Desktop)
/// geändert hat. Ohne diesen Aufruf zeigt der Desktop verschobene Dateien
/// erst nach einigen Sekunden an bzw. entfernt sie verzögert.
#[cfg(target_os = "windows")]
fn shell_refresh_dir(dir: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(
            event: i32,
            flags: u32,
            item1: *const std::ffi::c_void,
            item2: *const std::ffi::c_void,
        );
    }
    let wide: Vec<u16> = dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        // SHCNE_UPDATEDIR = 0x00001000, SHCNF_PATHW = 0x0005
        SHChangeNotify(
            0x0000_1000,
            0x0005,
            wide.as_ptr() as *const std::ffi::c_void,
            std::ptr::null(),
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn shell_refresh_dir(_dir: &std::path::Path) {}

/// Schutz für manuelle Ordner-Drops: Windows-, Programm- und Systemordner
/// werden nicht als Quelle oder Ziel angenommen. AppData (Box-Ablage) bleibt
/// erlaubt, weil die Boxen dort liegen.
fn folder_move_is_system(path: &Path) -> bool {
    let s = path.to_string_lossy().to_ascii_lowercase().replace('/', "\\");
    let probe = format!("{s}\\_check_");
    [
        "\\windows\\",
        "\\program files\\",
        "\\program files (x86)\\",
        "\\programdata\\",
        "\\recovery\\",
        "\\boot\\",
        "\\efi\\",
        "\\system volume information\\",
        "\\$recycle.bin\\",
        "\\windowsapps\\",
        "\\winsxs\\",
    ]
    .iter()
    .any(|part| probe.contains(part))
}

/// Zieht gespeicherte Pfade nach dem physischen Umbenennen eines Ordners nach.
/// Auch Unterpfade (Ordner in Ordnern) werden umgeschrieben, damit keine
/// Einträge als "fehlend" gelten. Die Farbe des Ordners bleibt erhalten.
fn retarget_item_paths(ws: &mut Workspace, old_text: &str, new_text: &str, new_name: &str) {
    for z in &mut ws.zones {
        for it in &mut z.items {
            if it.path == old_text {
                it.path = new_text.to_string();
                it.name = new_name.to_string();
                it.kind = ItemKind::Folder;
            } else if let Some(rest) = it.path.strip_prefix(old_text) {
                if rest.starts_with('\\') || rest.starts_with('/') {
                    it.path = format!("{new_text}{rest}");
                }
            }
        }
    }
}

/// Verschiebt eine Datei oder einen Ordner in einen anderen Ordner.
/// Vorhandene Namen werden nicht überschrieben, sondern durchnummeriert.
fn move_path_into_folder(src: &Path, folder: &Path) -> Result<PathBuf, String> {
    if !src.exists() {
        return Err("Quelle fehlt".to_string());
    }
    if !folder.is_dir() {
        return Err("Ziel ist kein Ordner".to_string());
    }
    let src_abs = src
        .canonicalize()
        .map_err(|e| format!("Quelle nicht lesbar: {e}"))?;
    let folder_abs = folder
        .canonicalize()
        .map_err(|e| format!("Zielordner nicht lesbar: {e}"))?;
    if folder_move_is_system(&src_abs) || folder_move_is_system(&folder_abs) {
        return Err("Windows-, Programm- und Systemordner sind geschützt".to_string());
    }
    if src_abs == folder_abs {
        return Err("Quelle und Ziel sind identisch".to_string());
    }
    if src_abs.is_dir() && folder_abs.starts_with(&src_abs) {
        return Err("Ein Ordner kann nicht in sich selbst verschoben werden".to_string());
    }
    if src
        .parent()
        .and_then(|p| p.canonicalize().ok())
        .map(|p| p == folder_abs)
        .unwrap_or(false)
    {
        return Err("Liegt bereits in diesem Ordner".to_string());
    }
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "Name fehlt".to_string())?;
    let dest = if src_abs.is_dir() {
        unique_dir(folder, &name)
    } else {
        unique_file(folder, &name)
    };
    let result = if src_abs.is_dir() {
        std::fs::rename(&src_abs, &dest).or_else(|_| {
            copy_dir_all(&src_abs, &dest)?;
            std::fs::remove_dir_all(&src_abs)
        })
    } else {
        std::fs::rename(&src_abs, &dest).or_else(|_| {
            std::fs::copy(&src_abs, &dest)?;
            std::fs::remove_file(&src_abs)
        })
    };
    if let Err(e) = result {
        if dest.is_dir() {
            let _ = std::fs::remove_dir_all(&dest);
        } else {
            let _ = std::fs::remove_file(&dest);
        }
        return Err(format!("Verschieben fehlgeschlagen: {e}"));
    }
    record_move(&src.to_string_lossy(), &dest.to_string_lossy());
    if let Some(parent) = src.parent() {
        shell_refresh_dir(parent);
    }
    shell_refresh_dir(folder);
    Ok(dest)
}

fn move_shortcut_into_box(path: &str) -> String {
    let p = std::path::Path::new(path);
    if !p.exists() || !is_on_desktop(p) {
        return path.to_string();
    }
    let dir = box_store_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return path.to_string();
    }
    let name = match p.file_name() {
        Some(n) => n.to_os_string(),
        None => return path.to_string(),
    };
    let dst = unique_path(&dir, &name);
    match std::fs::rename(p, &dst) {
        Ok(_) => {
            record_move(path, &dst.to_string_lossy());
            // Explorer sofort aktualisieren: Symbol verschwindet vom Desktop.
            if let Some(parent) = p.parent() {
                shell_refresh_dir(parent);
            }
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("verschoben.log"))
                .and_then(|mut f| {
                    use std::io::Write;
                    writeln!(f, "{} -> {}", path, dst.to_string_lossy())
                });
            dst.to_string_lossy().to_string()
        }
        Err(_) => path.to_string(),
    }
}

/// Holt ein Element aus der Box-Ablage zurück auf den Desktop.
fn move_shortcut_back(path: &str) -> String {
    let p = std::path::Path::new(path);
    let store = box_store_dir();
    if !p.starts_with(&store) {
        return path.to_string();
    }
    let desk = desktop_dirs()
        .into_iter()
        .find(|p| p.exists())
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|h| std::path::PathBuf::from(h).join("Desktop"))
        })
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    if std::fs::create_dir_all(&desk).is_err() {
        return path.to_string();
    }
    let name = match p.file_name() {
        Some(n) => n.to_os_string(),
        None => return path.to_string(),
    };
    let dst = unique_path(&desk, &name);
    match std::fs::rename(p, &dst) {
        Ok(_) => {
            record_move(path, &dst.to_string_lossy());
            // Explorer sofort aktualisieren: Symbol erscheint auf dem Desktop.
            shell_refresh_dir(&desk);
            dst.to_string_lossy().to_string()
        }
        Err(_) => path.to_string(),
    }
}

fn move_item_into_box(it: &mut model::Item) {
    let new_path = move_shortcut_into_box(&it.path);
    if new_path != it.path {
        it.path = new_path;
    }
}

fn move_item_back(it: &mut model::Item) {
    let new_path = move_shortcut_back(&it.path);
    if new_path != it.path {
        it.path = new_path;
    }
}

fn sort_zone_items(z: &mut model::Zone, key: u8) {
    let kind_key = |p: &str| -> String {
        let path = std::path::Path::new(p);
        if path.is_dir() {
            return "#ordner".to_string();
        }
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default()
    };
    let time_key = |p: &str| -> u64 {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0)
    };
    match key {
        1 => {
            z.items
                .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            z.sort = model::SortKey::Name;
        }
        5 => {
            z.items
                .sort_by(|a, b| b.name.to_lowercase().cmp(&a.name.to_lowercase()));
            z.sort = model::SortKey::Name;
        }
        2 => {
            z.items
                .sort_by(|a, b| kind_key(&a.path).cmp(&kind_key(&b.path)).then(a.name.cmp(&b.name)));
            z.sort = model::SortKey::Kind;
        }
        3 => {
            z.items
                .sort_by(|a, b| time_key(&b.path).cmp(&time_key(&a.path)));
            z.sort = model::SortKey::Date;
        }
        _ => {
            z.sort = model::SortKey::Manual;
        }
    }
}

fn latest_backup() -> Option<std::path::PathBuf> {
    let desk = std::env::var_os("USERPROFILE")
        .map(|h| std::path::PathBuf::from(h).join("Desktop"))?;
    let mut best: Option<std::path::PathBuf> = None;
    for entry in std::fs::read_dir(desk).ok()?.flatten() {
        let p = entry.path();
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if p.is_dir()
            && (name.starts_with("EasyDesk-Backup-")
                || name.starts_with("iEasyDesk-Backup-"))
            && p.join("zonen.json").exists()
        {
            if best.as_ref().map_or(true, |b| p > *b) {
                best = Some(p);
            }
        }
    }
    best
}

fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_all(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

/// Sichert Konfiguration und Box-Ablage in einen Ordner auf dem Desktop.
fn backup_to_desktop() -> std::io::Result<std::path::PathBuf> {
    let desk = std::env::var_os("USERPROFILE")
        .map(|h| std::path::PathBuf::from(h).join("Desktop"))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dst = desk.join(format!("EasyDesk-Backup-{secs}"));
    std::fs::create_dir_all(&dst)?;
    let dir = model::app_dir();
    for name in ["zonen.json", "config.ini"] {
        let p = dir.join(name);
        if p.exists() {
            std::fs::copy(&p, dst.join(name))?;
        }
    }
    let store = dir.join("Boxen");
    if store.exists() {
        copy_dir_all(&store, &dst.join("Boxen"))?;
    }
    Ok(dst)
}

#[cfg(windows)]
fn local_now_stamp() -> u64 {
    #[repr(C)]
    struct St {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(t: *mut St);
    }
    let mut t = St {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    unsafe { GetLocalTime(&mut t) };
    t.year as u64 * 100_000_000
        + t.month as u64 * 1_000_000
        + t.day as u64 * 10_000
        + t.hour as u64 * 100
        + t.minute as u64
}

fn ics_stamp(v: &str) -> Option<u64> {
    let s: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
    if s.len() < 8 {
        return None;
    }
    let y: u64 = s.get(0..4)?.parse().ok()?;
    let mo: u64 = s.get(4..6)?.parse().ok()?;
    let d: u64 = s.get(6..8)?.parse().ok()?;
    let (h, mi) = if s.len() >= 12 {
        (
            s.get(9..11)?.parse().ok()?,
            s.get(11..13)?.parse().ok()?,
        )
    } else {
        (0, 0)
    };
    Some(y * 100_000_000 + mo * 1_000_000 + d * 10_000 + h * 100 + mi)
}

fn format_ics(stamp: u64, summary: &str) -> String {
    let day = (stamp / 10_000) % 100;
    let month = (stamp / 1_000_000) % 100;
    let hour = (stamp / 100) % 100;
    let minute = stamp % 100;
    let now = local_now_stamp();
    let date = if stamp / 10_000 == now / 10_000 {
        "Heute".to_string()
    } else {
        format!("{day:02}.{month:02}.")
    };
    let time = if hour == 0 && minute == 0 {
        String::new()
    } else {
        format!(" {hour:02}:{minute:02}")
    };
    let s = summary.trim();
    if s.is_empty() {
        format!("{date}{time}")
    } else {
        format!("{date}{time}\n{s}")
    }
}

/// Liest den nächsten kommenden Termin aus einer ICS-Datei.
fn ics_next_event(path: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let now = local_now_stamp();
    let mut best: Option<(u64, String)> = None;
    let mut dt = String::new();
    let mut summary = String::new();
    let mut in_event = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.eq_ignore_ascii_case("BEGIN:VEVENT") {
            in_event = true;
            dt.clear();
            summary.clear();
            continue;
        }
        if line.eq_ignore_ascii_case("END:VEVENT") {
            if in_event {
                if let Some(stamp) = ics_stamp(&dt) {
                    if stamp >= now && best.as_ref().map_or(true, |(b, _)| stamp < *b) {
                        best = Some((stamp, format_ics(stamp, &summary)));
                    }
                }
            }
            in_event = false;
            continue;
        }
        if !in_event {
            continue;
        }
        if let Some((key, val)) = line.split_once(':') {
            let key_up = key.to_ascii_uppercase();
            if key_up.starts_with("DTSTART") {
                dt = val.to_string();
            } else if key_up == "SUMMARY" {
                summary = val.replace("\\,", ",").replace("\\n", " ").replace("\\;", ";");
            }
        }
    }
    best.map(|(_, s)| s)
}

#[derive(Clone)]
struct HistoryEntry {
    before: Workspace,
    after: Workspace,
    moves: Vec<(String, String)>,
    label: String,
}

struct App {
    ws: Workspace,
    sel_zone: Option<u64>,
    sel_item: Option<(u64, usize)>,
    drag: Option<Drag>,
    unlocked: HashSet<u64>,
    pass_for: Option<u64>,
    pass_input: String,
    pass_err: String,
    add_for: Option<u64>,
    add_path: String,
    /// Ordner in einer Box anlegen.
    new_folder_for: Option<u64>,
    new_folder_name: String,
    new_folder_focus: bool,
    /// Ordner umbenennen: (Zone, bisheriger Pfad) und neuer Name.
    rename_item_for: Option<(u64, String)>,
    rename_item_text: String,
    rename_item_focus: bool,
    /// Inline-Fehler im Umbenennen-Dialog (z. B. Name bereits vergeben).
    rename_item_error: String,
    rename_for: Option<u64>,
    /// Fokus sofort ins Umbenennen-Feld setzen (nach Doppelklick).
    rename_focus: bool,
    rename_text: String,
    search: String,
    /// 0 = alles, 1 = nur Boxen, 2 = nur Desktop.
    search_scope: u8,
    /// Kategorie-Filter; leer = alle.
    search_filter: String,
    search_content: bool,
    doc_query: String,
    doc_results: Vec<DocHit>,
    doc_status: String,
    doc_busy: bool,
    doc_ai_busy: bool,
    doc_ai_status: String,
    ocr_busy: bool,
    ocr_status: String,
    show_settings: bool,
    show_about: bool,
    menu: Option<CtxMenu>,
    status: String,
    /// Letzter Status und Zeitpunkt der Änderung für den kurzen Hinweis.
    last_status: String,
    status_since: Instant,
    frames: u32,
    shot_path: Option<String>,
    shot_done: bool,
    dwin: Vec<desk::Win>,
    saved: bool,
    page: Page,
    /// Zuletzt in der Seitenleiste markierte Seite. Dient dem Auto-Scroll,
    /// wenn die Seite von außen (z. B. Befehlspalette) gewechselt wird.
    nav_page: Option<Page>,
    tab: Tab,
    desktop_mode: bool,
    create_dialog: bool,
    new_box_name: String,
    new_box_color: usize,
    new_box_transparency: u8,
    snapshot_name: String,
    allow_exit: bool,
    /// Beim echten Beenden wurden die Box-Dateien bereits zurückgelegt.
    exit_restore_done: bool,
    /// Mehrstufiger Verlauf; der letzte Eintrag ist die aktuelle Aktion.
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
    /// Zustand vor der gerade laufenden Aktion.
    pending_history: Option<Workspace>,
    /// Nächster Termin aus der ICS-Datei (für das Termin-Widget).
    calendar_text: String,
    search_focus: bool,
    last_portal_refresh: Option<std::time::Instant>,
    wallpaper_path: String,
    /// Vorschau des aktuellen Hintergrundbilds (wird bei Pfadwechsel neu geladen).
    wallpaper_preview: Option<egui::TextureHandle>,
    wallpaper_preview_path: String,
    wallpaper_preview_error: String,
    hotkeys_applied: bool,
    zones_clamped: bool,
    auto_import_pending: bool,
    current_resolution: String,
    wwin: Vec<widgets::Win>,
    last_ppp: f32,
    /// Wurde die Startposition/Größe des Fensters bereits geprüft?
    window_checked: bool,
    desk_icons: Vec<Item>,
    cleanup_report: Option<CleanupReport>,
    cleanup_confirm_recycle: Option<Vec<String>>,
    /// Duplikatsuche über ganze Laufwerke.
    drive_choices: Vec<DriveChoice>,
    drive_choices_loaded: bool,
    drive_report: Option<DriveDupReport>,
    drive_progress: Option<DriveScanProgress>,
    drive_busy: bool,
    drive_error: String,
    drive_confirm: Option<DriveDupAction>,
    drive_move_progress: Option<DriveMoveProgress>,
    drive_move_busy: bool,
    drive_move_result: Option<DriveMoveReport>,
    drive_restore_busy: bool,
    drive_restore_progress: Option<DriveRestoreProgress>,
    drive_restore_result: Option<DriveRestoreReport>,
    drive_restore_confirm: bool,
    drive_visible_groups: usize,
    update_busy: bool,
    update_info: Option<UpdateInfo>,
    update_error: String,
    update_status: String,
    update_download_busy: bool,
    update_download_progress: (u64, u64),
    update_ready: Option<UpdateReady>,
    update_install_confirm: bool,
    diagnostics: Vec<String>,
    diagnosed: bool,
    confirm_restore: bool,
    /// Befehlspalette (Strg+K), optional mit lokalem Ollama.
    command_open: bool,
    command_text: String,
    command_focus: bool,
    command_status: String,
    command_preview: Option<CommandPlan>,
    command_busy: bool,
}

// ---------------------------------------------------------------------------
// Farben und kleine Zeichenhelfer der neuen Oberfläche
// ---------------------------------------------------------------------------

const PURPLE: Color32 = Color32::from_rgb(132, 78, 220);
const PURPLE_LIGHT: Color32 = Color32::from_rgb(158, 108, 238);
const PANEL_BG: Color32 = Color32::from_rgb(24, 24, 38);
const CARD_BG: Color32 = Color32::from_rgb(18, 18, 29);
const TEXT: Color32 = Color32::from_rgb(228, 229, 240);
const TEXT_DIM: Color32 = Color32::from_rgb(154, 156, 176);

const SWATCHES: [u32; 8] = [
    0xE67E22, 0xE74C3C, 0xC0392B, 0xD81B60, 0xE91E63, 0x8E6AC8, 0x27AE60, 0x16A085,
];

/// Namen zu `SWATCHES`; werden als Tooltip angezeigt, damit die Auswahl
/// nicht allein von der Farbwahrnehmung abhängt.
const SWATCH_NAMES: [&str; 8] = [
    "Orange",
    "Rot",
    "Dunkelrot",
    "Pink",
    "Magenta",
    "Violett",
    "Grün",
    "Türkis",
];

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

fn paint_gradient(painter: &egui::Painter, rect: Rect) {
    let top = (43u8, 37u8, 71u8);
    let bottom = (23u8, 24u8, 38u8);
    let steps = 96;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let c = Color32::from_rgb(
            lerp_u8(top.0, bottom.0, t),
            lerp_u8(top.1, bottom.1, t),
            lerp_u8(top.2, bottom.2, t),
        );
        let y0 = rect.top() + rect.height() * i as f32 / steps as f32;
        let y1 = rect.top() + rect.height() * (i + 1) as f32 / steps as f32;
        painter.rect_filled(
            Rect::from_min_max(egui::pos2(rect.left(), y0), egui::pos2(rect.right(), y1)),
            Rounding::same(0.0),
            c,
        );
    }
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(CARD_BG)
        .rounding(Rounding::same(12.0))
        .inner_margin(egui::Margin::symmetric(22.0, 16.0))
        .show(ui, add);
}

fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(42.0, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let bg = Color32::from_rgb(
        lerp_u8(58, PURPLE.r(), t),
        lerp_u8(58, PURPLE.g(), t),
        lerp_u8(70, PURPLE.b(), t),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(11.0), bg);
    let knob_x = rect.left() + 11.0 + t * (rect.width() - 22.0);
    painter.circle_filled(
        egui::pos2(knob_x, rect.center().y),
        8.0,
        Color32::WHITE,
    );
    resp
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.add_space(12.0);
    ui.label(egui::RichText::new(text).size(15.0).strong().color(TEXT));
    ui.add_space(4.0);
}

fn nav_icon(painter: &egui::Painter, c: Pos2, page: Page, color: Color32) {
    let stroke = Stroke::new(1.6_f32, color);
    match page {
        Page::Boxes => {
            let top = egui::pos2(c.x, c.y - 12.0);
            let right = egui::pos2(c.x + 11.0, c.y - 5.0);
            let bottom = egui::pos2(c.x, c.y + 2.0);
            let left = egui::pos2(c.x - 11.0, c.y - 5.0);
            painter.add(egui::Shape::convex_polygon(
                vec![top, right, bottom, left],
                Color32::TRANSPARENT,
                stroke,
            ));
            painter.line_segment([left, egui::pos2(c.x, c.y + 9.0)], stroke);
            painter.line_segment([right, egui::pos2(c.x, c.y + 9.0)], stroke);
            painter.line_segment(
                [egui::pos2(c.x, c.y + 9.0), bottom],
                stroke,
            );
        }
        Page::Documents => {
            // Dokument: Blatt mit Eselsohr und vier Textzeilen.
            let left = c.x - 8.0;
            let right = c.x + 8.0;
            let top = c.y - 12.0;
            let bottom = c.y + 12.0;
            let fold = 5.0;
            painter.line_segment([egui::pos2(left, top), egui::pos2(right - fold, top)], stroke);
            painter.line_segment(
                [egui::pos2(right - fold, top), egui::pos2(right, top + fold)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(right, top + fold), egui::pos2(right, bottom)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(right, bottom), egui::pos2(left, bottom)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(left, bottom), egui::pos2(left, top)],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(right - fold, top),
                    egui::pos2(right - fold, top + fold),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(right - fold, top + fold),
                    egui::pos2(right, top + fold),
                ],
                stroke,
            );
            for dy in [-6.0, -2.0, 2.0, 6.0] {
                painter.line_segment(
                    [
                        egui::pos2(left + 4.0, c.y + dy),
                        egui::pos2(right - 4.0, c.y + dy),
                    ],
                    Stroke::new(1.2_f32, color),
                );
            }
        }
        Page::Cleanup => {
            // Besen: Stiel plus drei Borstenstriche.
            painter.line_segment(
                [
                    egui::pos2(c.x + 8.0, c.y - 12.0),
                    egui::pos2(c.x - 2.0, c.y + 2.0),
                ],
                Stroke::new(2.2_f32, color),
            );
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x - 8.0, c.y + 2.0),
                    egui::pos2(c.x + 3.0, c.y + 6.0),
                    egui::pos2(c.x + 1.0, c.y + 11.0),
                    egui::pos2(c.x - 10.0, c.y + 7.0),
                ],
                Color32::TRANSPARENT,
                stroke,
            ));
            for dx in [-5.0, 0.0, 5.0] {
                painter.line_segment(
                    [
                        egui::pos2(c.x + dx - 1.0, c.y + 9.0),
                        egui::pos2(c.x + dx - 2.0, c.y + 14.0),
                    ],
                    Stroke::new(1.2_f32, color),
                );
            }
        }
        Page::Ai => {
            // Vierstrahliger Funke: lokal, klein, ohne Cloud.
            let long = 12.0;
            let short = 5.0;
            for (dx, dy, len) in [
                (0.0, -1.0, long),
                (0.0, 1.0, long),
                (-1.0, 0.0, long),
                (1.0, 0.0, long),
                (-0.7, -0.7, short),
                (0.7, -0.7, short),
                (-0.7, 0.7, short),
                (0.7, 0.7, short),
            ] {
                painter.line_segment(
                    [
                        egui::pos2(c.x + dx * 4.0, c.y + dy * 4.0),
                        egui::pos2(c.x + dx * len, c.y + dy * len),
                    ],
                    Stroke::new(1.8_f32, color),
                );
            }
            painter.circle_filled(c, 2.2, color);
        }
        Page::Wallpapers => {
            let r = Rect::from_center_size(c, egui::vec2(24.0, 18.0));
            painter.rect_stroke(r, Rounding::same(2.0), stroke);
            painter.line_segment(
                [
                    egui::pos2(r.left() + 3.0, r.bottom() - 3.0),
                    egui::pos2(r.center().x - 2.0, r.center().y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(r.center().x - 2.0, r.center().y),
                    egui::pos2(r.right() - 4.0, r.bottom() - 3.0),
                ],
                stroke,
            );
            painter.circle_stroke(
                egui::pos2(r.right() - 6.0, r.top() + 5.0),
                2.2,
                stroke,
            );
        }
        Page::Personalization => {
            let r = Rect::from_center_size(c, egui::vec2(22.0, 16.0));
            painter.rect_stroke(r, Rounding::same(2.0), stroke);
            painter.line_segment(
                [
                    egui::pos2(c.x - 7.0, c.y + 9.0),
                    egui::pos2(c.x + 6.0, c.y - 8.0),
                ],
                Stroke::new(2.2_f32, color),
            );
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x + 6.0, c.y - 8.0),
                    egui::pos2(c.x + 9.0, c.y - 4.0),
                    egui::pos2(c.x + 5.0, c.y - 3.0),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Page::Widgets => {
            let s = 8.0;
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let r = Rect::from_center_size(
                    egui::pos2(c.x + dx * (s / 2.0 + 2.0), c.y + dy * (s / 2.0 + 2.0)),
                    egui::vec2(s, s),
                );
                painter.rect_stroke(r, Rounding::same(1.5), stroke);
            }
        }
        Page::Updates => {
            // Pfeil nach unten in eine Ablage: Update herunterladen.
            painter.line_segment(
                [egui::pos2(c.x, c.y - 13.0), egui::pos2(c.x, c.y + 4.0)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(c.x - 6.0, c.y - 2.0), egui::pos2(c.x, c.y + 4.0)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(c.x + 6.0, c.y - 2.0), egui::pos2(c.x, c.y + 4.0)],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - 9.0, c.y + 11.0),
                    egui::pos2(c.x + 9.0, c.y + 11.0),
                ],
                stroke,
            );
        }
    }
}

fn draw_box_preview(ui: &mut egui::Ui, zone: &Zone, settings: &Settings, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 170.0), Sense::hover());
    let painter = ui.painter();
    // Wallpaper-Andeutung wie in der Vorschau des Originals.
    painter.rect_filled(rect, Rounding::same(8.0), Color32::from_rgb(120, 170, 190));
    painter.rect_filled(
        Rect::from_min_max(
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.bottom()),
        ),
        Rounding::same(8.0),
        Color32::from_rgb(70, 120, 135),
    );
    let (fr, fg, fb) = zone.frame_rgb();
    let accent = Color32::from_rgb(fr, fg, fb);
    let boxrect = Rect::from_center_size(rect.center(), egui::vec2(250.0, 110.0));
    let (br, bg, bb) = zone.body_rgb();
    let alpha = 255u8.saturating_sub(settings.transparency.min(90) * 2);
    painter.rect_filled(
        boxrect,
        Rounding::same(8.0),
        Color32::from_rgba_unmultiplied(br, bg, bb, alpha),
    );
    painter.rect_stroke(boxrect, Rounding::same(8.0), Stroke::new(1.0_f32, accent));
    let title_h = if settings.title_mode == TitleMode::Never {
        0.0
    } else {
        24.0
    };
    if title_h > 0.0 {
        painter.text(
            egui::pos2(boxrect.center().x, boxrect.top() + title_h / 2.0),
            Align2::CENTER_CENTER,
            ellipsize(&zone.title, 22),
            FontId::proportional(12.0),
            Color32::WHITE,
        );
    }
    for i in 0..4 {
        let x = boxrect.left() + 30.0 + i as f32 * 55.0;
        let r = Rect::from_min_size(
            egui::pos2(x, boxrect.top() + title_h + 16.0),
            egui::vec2(38.0, 38.0),
        );
        painter.rect_filled(r, Rounding::same(8.0), Color32::from_rgb(205, 210, 222));
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            ["N", "A", "R", "M"][i],
            FontId::proportional(17.0),
            Color32::from_rgb(38, 42, 52),
        );
    }
}

/// Steuerelemente für Farbe, Transparenz und Titel einer Box. Als eigene
/// Funktion, damit sie bei schmalen Fenstern unter die Vorschau gestapelt
/// werden können.
fn draw_box_style_controls(
    ui: &mut egui::Ui,
    zone: &mut Zone,
    settings: &mut Settings,
    changed: &mut bool,
    toggle_private: &mut bool,
    portal_apply: &mut bool,
) {
    let field_w = ui.available_width().max(120.0).min(320.0);
    ui.label(egui::RichText::new("Farbe").size(12.0).color(TEXT));
    ui.horizontal_wrapped(|ui| {
        for (i, rgb) in SWATCHES.iter().enumerate() {
            let color = Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, *rgb as u8);
            let (r, resp) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), Sense::click());
            ui.painter().rect_filled(r, Rounding::same(5.0), color);
            if zone.frame == *rgb {
                ui.painter().rect_stroke(
                    r,
                    Rounding::same(5.0),
                    Stroke::new(2.0_f32, Color32::WHITE),
                );
            }
            let resp = resp.on_hover_text(SWATCH_NAMES[i % SWATCH_NAMES.len()]);
            if resp.clicked() {
                zone.frame = *rgb;
                if zone.frame_width == 0 {
                    zone.frame_width = 1;
                }
                *changed = true;
            }
            let _ = i;
        }
    });
    ui.add_space(8.0);
    if ui
        .add(
            egui::Slider::new(&mut settings.transparency, 0..=90)
                .suffix(" %")
                .text("Hintergrund-Transparenz"),
        )
        .changed()
    {
        *changed = true;
    }
    ui.add_space(4.0);
    ui.label(egui::RichText::new("Titel anzeigen").size(12.0).color(TEXT));
    ui.horizontal_wrapped(|ui| {
        for mode in TitleMode::ALL {
            if ui
                .selectable_value(&mut settings.title_mode, mode, mode.label())
                .changed()
            {
                *changed = true;
            }
        }
    });
    if ui
        .checkbox(&mut settings.save_title_in_tab, "Titel im Tab-Modus anzeigen")
        .changed()
    {
        *changed = true;
    }
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Doppelklick auf Titel").size(12.0).color(TEXT));
    ui.horizontal_wrapped(|ui| {
        for action in TitleDoubleClick::ALL {
            if ui
                .selectable_value(&mut settings.title_double_click, action, action.label())
                .changed()
            {
                *changed = true;
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.checkbox(&mut zone.private, "Privatsphäre").changed() {
            *changed = true;
            *toggle_private = true;
        }
        if zone.private {
            ui.label(egui::RichText::new("\u{1F512}").color(TEXT_DIM));
        }
    });
    ui.add_space(4.0);
    ui.collapsing("Erweitert: Ordner-Portal und Tab-Gruppe", |ui| {
        ui.label(egui::RichText::new("Ordner-Portal").size(12.0).color(TEXT));
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut zone.portal)
                    .hint_text(r"C:\Pfad\zum\Ordner")
                    .desired_width(field_w.min(ui.available_width())),
            );
            if ui.button("Übernehmen").clicked() {
                *changed = true;
                *portal_apply = true;
            }
            if ui.button("Entfernen").clicked() {
                zone.portal.clear();
                *changed = true;
                *portal_apply = true;
            }
        });
        ui.label(
            egui::RichText::new(
                "Zeigt den Ordnerinhalt in dieser Box und aktualisiert ihn alle 3 Sekunden.",
            )
            .size(10.5)
            .color(TEXT_DIM),
        );
        ui.separator();
        ui.label(egui::RichText::new("Tab-Gruppe").size(12.0).color(TEXT));
        if ui
            .add(
                egui::TextEdit::singleline(&mut zone.tab_group)
                    .hint_text("Leer = eigene Box; gleicher Name = Tabs")
                    .desired_width(field_w.min(ui.available_width())),
            )
            .changed()
        {
            *changed = true;
        }
        ui.label(
            egui::RichText::new(
                "Boxen mit derselben Tab-Gruppe teilen sich auf dem Desktop eine Titelleiste mit Registerkarten.",
            )
            .size(10.5)
            .color(TEXT_DIM),
        );
    });
}

impl App {
    fn new(shot_path: Option<String>) -> Self {
        // Auch im Screenshot-Modus die echte Datei laden, damit die
        // Prüfung die tatsächliche Oberfläche zeigt und nicht nur Demo.
        let data_text = std::fs::read_to_string(data_file())
            .or_else(|_| std::fs::read_to_string(legacy_data_file()))
            .ok();
        let had_data = data_text.is_some();
        let mut ws = data_text
            .and_then(|s| serde_json::from_str::<Workspace>(&s).ok())
            .unwrap_or_else(Workspace::empty);
        ws.version = 1;
        // Nach der Umbenennung des Datenordners zeigen die gespeicherten
        // Box-Pfade sonst noch auf `%APPDATA%\iEasyDesk`.
        model::migrate_workspace_paths(&mut ws);
        // Ordner, die in alten Dateien noch als "Datei" gespeichert waren,
        // werden einmalig anhand des echten Pfads korrigiert. Danach genügt
        // für Menü, Farbe und Verwaltung der gespeicherte ItemKind.
        for z in &mut ws.zones {
            for it in &mut z.items {
                if std::path::Path::new(&it.path).is_dir() {
                    it.kind = ItemKind::Folder;
                }
            }
        }
        // Desktop-Symbole standardmäßig sichtbar lassen: EasyDesk zeichnet
        // (noch) nicht alle Symbole außerhalb der Boxen. Sonst verschwindet
        // der Desktop, sobald ein Symbol in einer Box liegt.
        ws.settings.hide_desktop_icons = false;
        // Alte Klartextpasswörter beim Start in DPAPI umwandeln.
        for z in &mut ws.zones {
            if !z.password.is_empty() && !z.password.starts_with("dpapi:") {
                let pw = z.password.clone();
                z.set_password(&pw);
            }
        }
        load_config(&mut ws);
        // Autostart-Eintrag auf den neuen Namen/Pfad umstellen. Der alte
        // Eintrag "iEasyDesk" wird dabei entfernt.
        if shot_path.is_none() && ws.settings.autostart {
            let _ = set_autostart(true);
        }
        // Bereits in Boxen liegende Desktop-Verknüpfungen in die Box-Ablage
        // verschieben: sonst erscheinen sie jetzt (mit echten Windows-Symbolen)
        // doppelt – einmal in der Box und einmal auf dem Desktop.
        if shot_path.is_none() {
            let mut moved = false;
            for z in &mut ws.zones {
                for it in &mut z.items {
                    let before = it.path.clone();
                    move_item_into_box(it);
                    if it.path != before {
                        moved = true;
                    }
                }
            }
            if moved {
                if let Ok(s) = serde_json::to_string_pretty(&ws) {
                    let _ = ensure_dir().and_then(|_| std::fs::write(data_file(), s));
                }
            }
        }
        let auto_import_pending =
            !had_data && ws.settings.auto_import_first && shot_path.is_none();
        let auto_update = shot_path.is_none()
            && ws.settings.update_check
            && now_secs().saturating_sub(ws.settings.update_last_check)
                >= UPDATE_CHECK_INTERVAL;
        if shot_path.is_none() {
            cleanup_update_temp();
        }
        if auto_update {
            start_update_check();
        }
        App {
            ws,
            sel_zone: None,
            sel_item: None,
            drag: None,
            unlocked: HashSet::new(),
            pass_for: None,
            pass_input: String::new(),
            pass_err: String::new(),
            add_for: None,
            add_path: String::new(),
            new_folder_for: None,
            new_folder_name: String::new(),
            new_folder_focus: false,
            rename_item_for: None,
            rename_item_text: String::new(),
            rename_item_focus: false,
            rename_item_error: String::new(),
            rename_for: None,
            rename_focus: false,
            rename_text: String::new(),
            search: std::env::var("EASYDESK_SEARCH")
                .or_else(|_| std::env::var("IEASYDESK_SEARCH"))
                .unwrap_or_default(),
            search_scope: 0,
            search_filter: String::new(),
            search_content: false,
            doc_query: String::new(),
            doc_results: Vec::new(),
            doc_status: "Bereit für die Dokumentensuche.".to_string(),
            doc_busy: false,
            doc_ai_busy: false,
            doc_ai_status: String::new(),
            ocr_busy: false,
            ocr_status: String::new(),
            show_settings: false,
            show_about: false,
            menu: None,
            status: "Bereit".to_string(),
            last_status: "Bereit".to_string(),
            status_since: Instant::now(),
            frames: 0,
            shot_path,
            shot_done: false,
            dwin: Vec::new(),
            saved: false,
            page: Page::Boxes,
            nav_page: None,
            tab: Tab::Box,
            desktop_mode: false,
            create_dialog: false,
            new_box_name: String::new(),
            new_box_color: 0,
            new_box_transparency: 35,
            snapshot_name: String::new(),
            allow_exit: false,
            exit_restore_done: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_history: None,
            calendar_text: String::new(),
            search_focus: false,
            last_portal_refresh: None,
            wallpaper_path: current_wallpaper(),
            wallpaper_preview: None,
            wallpaper_preview_path: String::new(),
            wallpaper_preview_error: String::new(),
            hotkeys_applied: false,
            zones_clamped: false,
            auto_import_pending,
            current_resolution: String::new(),
            wwin: Vec::new(),
            last_ppp: 1.0,
            window_checked: false,
            desk_icons: Vec::new(),
            cleanup_report: None,
            cleanup_confirm_recycle: None,
            drive_choices: Vec::new(),
            drive_choices_loaded: false,
            drive_report: None,
            drive_progress: None,
            drive_busy: false,
            drive_error: String::new(),
            drive_confirm: None,
            drive_move_progress: None,
            drive_move_busy: false,
            drive_move_result: None,
            drive_restore_busy: false,
            drive_restore_progress: None,
            drive_restore_result: None,
            drive_restore_confirm: false,
            drive_visible_groups: 10,
            update_busy: auto_update,
            update_info: None,
            update_error: String::new(),
            update_status: "Noch nicht geprüft.".to_string(),
            update_download_busy: false,
            update_download_progress: (0, 1),
            update_ready: None,
            update_install_confirm: false,
            diagnostics: Vec::new(),
            diagnosed: false,
            confirm_restore: false,
            command_open: false,
            command_text: String::new(),
            command_focus: false,
            command_status: String::new(),
            command_preview: None,
            command_busy: false,
        }
    }

    /// Prüft im ersten Frame, ob das Fenster vollständig im Arbeitsbereich
    /// des aktuellen Monitors liegt und mittig ist. Falls nicht (z. B. andere
    /// DPI oder Zweitmonitor), wird es einmalig passend verschoben/verkleinert.
    /// Kurzer, gut sichtbarer Hinweis auf die letzte Aktion. Der Status in der
    /// Seitenleiste bleibt dauerhaft; dieser Hinweis verschwindet nach einigen
    /// Sekunden oder per Klick.
    fn status_toast(&mut self, ctx: &egui::Context) {
        if self.status != self.last_status {
            self.last_status = self.status.clone();
            self.status_since = Instant::now();
        }
        if self.desktop_mode
            || self.status.trim().is_empty()
            || self.status == "Bereit"
            || self.status_since.elapsed().as_secs_f32() > 6.0
        {
            return;
        }
        let mut dismiss = false;
        egui::Area::new(egui::Id::new("status-toast"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-24.0, -24.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(CARD_BG)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(62, 62, 90)))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin::symmetric(16.0, 10.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(&self.status)
                                    .size(11.0)
                                    .color(TEXT),
                            );
                            if ui
                                .small_button("×")
                                .on_hover_text("Hinweis ausblenden")
                                .clicked()
                            {
                                dismiss = true;
                            }
                        });
                    });
            });
        if dismiss {
            self.status_since = Instant::now() - std::time::Duration::from_secs(30);
        }
    }

    fn ensure_window_fits(&mut self, ctx: &egui::Context) {
        if self.window_checked {
            return;
        }
        let (outer, inner) = ctx.input(|i| {
            let viewport = i.viewport();
            (viewport.outer_rect, viewport.inner_rect)
        });
        let (Some(outer), Some(inner)) = (outer, inner) else {
            return;
        };
        let ppp = ctx.pixels_per_point().max(0.5);
        let Some((work_x, work_y, work_w, work_h)) =
            monitor_work_area_logical(ppp, outer.center())
        else {
            self.window_checked = true;
            return;
        };
        let frame_w = (outer.width() - inner.width()).max(0.0);
        let frame_h = (outer.height() - inner.height()).max(0.0);
        let max_outer_w = (work_w - WINDOW_MARGIN * 2.0).max(WINDOW_MIN_W + frame_w);
        let max_outer_h = (work_h - WINDOW_MARGIN * 2.0).max(WINDOW_MIN_H + frame_h);
        let target_outer_w = (inner.width() + frame_w).min(max_outer_w);
        let target_outer_h = (inner.height() + frame_h).min(max_outer_h);
        let target_inner_w = (target_outer_w - frame_w).max(WINDOW_MIN_W);
        let target_inner_h = (target_outer_h - frame_h).max(WINDOW_MIN_H);
        let target_x = work_x + (work_w - target_outer_w) / 2.0;
        let target_y = work_y + (work_h - target_outer_h) / 2.0;
        let fits = outer.left() >= work_x - 1.0
            && outer.top() >= work_y - 1.0
            && outer.right() <= work_x + work_w + 1.0
            && outer.bottom() <= work_y + work_h + 1.0;
        let centered = (outer.left() - target_x).abs() <= 2.0
            && (outer.top() - target_y).abs() <= 2.0;
        let sized = (outer.width() - target_outer_w).abs() <= 2.0
            && (outer.height() - target_outer_h).abs() <= 2.0;
        if !fits || !centered || !sized {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                target_inner_w,
                target_inner_h,
            )));
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                target_x, target_y,
            )));
        }
        self.window_checked = true;
    }

    fn sync_desktop(&mut self, ctx: &egui::Context) {
        let ppp = ctx.pixels_per_point() as f32;
        if desk::itop_running() {
            desk::hide_all(&mut self.dwin);
            desk::set_desktop_icons_visible(true);
            self.status =
                "iTop Easy Desktop läuft. Bitte beenden, dann zeigt EasyDesk seine Boxen."
                    .to_string();
            return;
        }
        // Desktop-Symbole werden von der vollflächigen Ebene gezeichnet.
        desk::set_transparency(self.ws.settings.transparency);
        let ls = self.layouts();
        let mut anchors: std::collections::HashMap<String, (f32, f32, f32)> =
            std::collections::HashMap::new();
        for z in &self.ws.zones {
            let group = z.tab_group.trim();
            if !group.is_empty() {
                anchors
                    .entry(group.to_string())
                    .or_insert((z.x, z.y, z.w));
            }
        }
        let mut boxes = Vec::with_capacity(ls.len());
        for zl in &ls {
            if let Some(z) = self.ws.zones.iter().find(|z| z.id == zl.id) {
                let (r, g, b) = z.body_rgb();
                let (fr, fg, fb) = z.frame_rgb();
                let (cell_w, cell_h) = z.cell(&self.ws.settings);
                let icon = (z.icon_px(&self.ws.settings, cell_w) * ppp).max(16.0) as i32;
                let items = z
                    .items
                    .iter()
                    .map(|it| desk::DeskItem {
                        name: it.name.clone(),
                        path: it.path.clone(),
                        folder: it.is_folder(),
                        color: it.color,
                    })
                    .collect();
                let group = z.tab_group.trim().to_string();
                let _tabs: Vec<(u64, String)> = if group.is_empty() {
                    vec![(z.id, z.title.clone())]
                } else {
                    self.ws
                        .zones
                        .iter()
                        .filter(|q| q.tab_group.trim() == group)
                        .map(|q| (q.id, q.title.clone()))
                        .collect()
                };
                let (gx, gy, gw) = if group.is_empty() {
                    (zl.rect.left(), zl.rect.top(), zl.rect.width())
                } else {
                    anchors.get(&group).copied().unwrap_or((
                        zl.rect.left(),
                        zl.rect.top(),
                        zl.rect.width(),
                    ))
                };
                let grouped = !group.is_empty();
                boxes.push(desk::LayerBox {
                    zone: z.id,
                    title: z.title.clone(),
                    rect: (
                        (gx * ppp) as i32,
                        (gy * ppp) as i32,
                        (gw * ppp) as i32,
                        (zl.rect.height() * ppp) as i32,
                    ),
                    body: ((r as u32) << 16) | ((g as u32) << 8) | b as u32,
                    frame: ((fr as u32) << 16) | ((fg as u32) << 8) | fb as u32,
                    items,
                    icon,
                    label_size: (self.ws.settings.label_size.max(7.0) * ppp).max(9.0) as i32,
                    cols: z.cols(&self.ws.settings).max(1),
                    title_h: (if grouped || self.ws.settings.title_mode != TitleMode::Never {
                        30.0
                    } else {
                        0.0
                    } * ppp) as i32,
                    cell_h: (cell_h * ppp) as i32,
                    labels: self.ws.settings.labels,
                    title_mode: if grouped {
                        0
                    } else {
                        match self.ws.settings.title_mode {
                            TitleMode::Always => 0,
                            TitleMode::Hover => 1,
                            TitleMode::Never => 2,
                        }
                    },
                    double_click: self.ws.settings.title_double_click.as_u8(),
                    collapsed: z.collapsed,
                    border: z.frame_width.max(0),
                });
            }
        }
        let icons: Vec<desk::DeskItem> = self
            .desk_icons
            .iter()
            .map(|it| desk::DeskItem {
                name: it.name.clone(),
                path: it.path.clone(),
                folder: it.is_folder(),
                color: it.color,
            })
            .collect();
        let widgets = desk::LayerWidgets {
            clock: self.ws.settings.widget_clock,
            notes: self.ws.settings.widget_notes,
            pomodoro: self.ws.settings.widget_pomodoro,
            notes_text: self.ws.settings.notes_text.clone(),
            calendar: self.ws.settings.widget_calendar,
            calendar_text: self.calendar_text.clone(),
            clock_format: match self.ws.settings.clock_date_format {
                ClockDateFormat::Dmy => 0,
                ClockDateFormat::Ymd => 1,
                ClockDateFormat::Dm => 2,
            },
            pos: {
                let mut p = [(0, 0); 4];
                for (i, (x, y)) in self.ws.settings.widget_pos.iter().take(4).enumerate() {
                    p[i] = ((*x * ppp) as i32, (*y * ppp) as i32);
                }
                p
            },
        };
        desk::sync_layer_model(
            &boxes,
            &icons,
            &widgets,
            ppp,
            (
                self.ws.settings.snap,
                (self.ws.settings.snap_step.max(4.0) * ppp) as i32,
            ),
        );
    }

    fn apply_desktop_moves(&mut self, ctx: &egui::Context) {
        let ppp = ctx.pixels_per_point() as f32;
        let moves = desk::take_moves();
        let sizes = desk::take_sizes();
        if moves.is_empty() && sizes.is_empty() {
            return;
        }
        let mut changed = false;
        for (id, x, y) in moves {
            let Some(z) = self.ws.zones.iter().find(|z| z.id == id) else {
                continue;
            };
            let nx = x as f32 / ppp;
            let ny = y as f32 / ppp;
            if !self.zone_allowed(id, nx, ny, z.w, z.h) {
                continue;
            }
            let group = z.tab_group.trim().to_string();
            if group.is_empty() {
                if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                    z.x = nx;
                    z.y = ny;
                    changed = true;
                }
            } else {
                for z in self.ws.zones.iter_mut() {
                    if z.tab_group.trim() == group {
                        z.x = nx;
                        z.y = ny;
                    }
                }
                changed = true;
            }
        }
        let mut size_applied = false;
        for (id, w, h) in sizes {
            let Some(z) = self.ws.zones.iter().find(|z| z.id == id) else {
                continue;
            };
            let nw = (w as f32 / ppp).clamp(180.0, 1400.0);
            let nh = (h as f32 / ppp).max(80.0);
            if !self.zone_allowed(id, z.x, z.y, nw, nh) {
                continue;
            }
            let group = z.tab_group.trim().to_string();
            if group.is_empty() {
                if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                    z.w = nw;
                    z.h = nh;
                    changed = true;
                    size_applied = true;
                }
            } else {
                for z in self.ws.zones.iter_mut() {
                    if z.tab_group.trim() == group {
                        z.w = nw;
                        z.h = nh;
                    }
                }
                changed = true;
                size_applied = true;
            }
        }
        // Eine manuelle Größenänderung muss dauerhaft bleiben. Vorher
        // wurde die Höhe bei deaktiviertem `keep_box_size` sofort wieder
        // auf die automatische Inhaltshöhe gesetzt (Box sprang zurück).
        if size_applied && !self.ws.settings.keep_box_size {
            self.ws.settings.keep_box_size = true;
            self.status = "Manuelle Boxgröße wird beibehalten".to_string();
            changed = true;
        }
        let clamped = self.clamp_zones(ppp);
        if changed || clamped {
            self.persist();
        }
    }

    fn forget_zone_item_path(&mut self, zone: u64, path: &str) {
        if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == zone) {
            z.items.retain(|it| !it.path.eq_ignore_ascii_case(path));
        }
    }

    fn forget_desktop_item_path(&mut self, path: &str) {
        self.desk_icons
            .retain(|it| !it.path.eq_ignore_ascii_case(path));
    }

    /// Entfernt einen Pfad aus allen Boxen und der Desktop-Liste. Wird bei
    /// Drops aus dem Explorer gebraucht, weil dort die Quellbox unbekannt ist.
    fn forget_path_anywhere(&mut self, path: &str) {
        for z in &mut self.ws.zones {
            z.items.retain(|it| !it.path.eq_ignore_ascii_case(path));
        }
        self.forget_desktop_item_path(path);
    }

    /// Zieht Symbole auf einen Ordner in einer Box und verschiebt sie
    /// physisch in diesen Ordner. Die gezogenen Einträge verschwinden aus
    /// ihrer bisherigen Box bzw. vom Desktop; der Zielordner bleibt stehen.
    fn apply_folder_drops(&mut self) {
        let drops = desk::take_folder_drops();
        let multi_targets = desk::take_multi_folder_drops();
        if drops.is_empty() && multi_targets.is_empty() {
            return;
        }
        self.checkpoint();
        let mut moved = 0usize;
        let mut errors = 0usize;
        let mut last_error = String::new();
        for drop in drops {
            let target = Path::new(&drop.target_folder);
            match move_path_into_folder(Path::new(&drop.path), target) {
                Ok(_) => {
                    match drop.from_zone {
                        Some(z) => self.forget_zone_item_path(z, &drop.path),
                        None => self.forget_path_anywhere(&drop.path),
                    }
                    moved += 1;
                }
                Err(e) => {
                    errors += 1;
                    last_error = e;
                }
            }
        }
        for target in multi_targets {
            let target_path = PathBuf::from(&target);
            let selection = desk::take_selection();
            let mut entries: Vec<(u64, String)> = Vec::new();
            for (zone_id, index) in selection {
                if let Some(z) = self.ws.zones.iter().find(|z| z.id == zone_id) {
                    if let Some(it) = z.items.get(index) {
                        entries.push((zone_id, it.path.clone()));
                    }
                }
            }
            for (zone_id, path) in entries {
                if Path::new(&path) == target_path {
                    continue;
                }
                match move_path_into_folder(Path::new(&path), &target_path) {
                    Ok(_) => {
                        self.forget_zone_item_path(zone_id, &path);
                        moved += 1;
                    }
                    Err(e) => {
                        errors += 1;
                        last_error = e;
                    }
                }
            }
        }
        if moved > 0 {
            self.status = format!("{moved} Element(e) in Ordner verschoben");
            self.persist();
            self.refresh_desk_icons();
            self.last_portal_refresh = None;
        }
        if errors > 0 {
            self.status = format!(
                "{moved} verschoben, {errors} Fehler{}",
                if last_error.is_empty() {
                    String::new()
                } else {
                    format!(": {last_error}")
                }
            );
        }
    }

    fn apply_desktop_drops(&mut self) {
        let drops = desk::take_drops();
        if drops.is_empty() {
            return;
        }
        self.checkpoint();
        let mut n = 0usize;
        for (id, paths) in drops {
            for path in paths {
                if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                    let mut item = item_from_path(std::path::Path::new(&path));
                    // Verknüpfung vom Desktop in die Box-Ablage verschieben,
                    // damit sie nicht doppelt erscheint.
                    move_item_into_box(&mut item);
                    z.items.push(item);
                    n += 1;
                }
            }
        }
        if n > 0 {
            self.status = format!("{n} Datei(en) in die Box gelegt");
            self.persist();
        }
    }

    fn apply_icon_moves(&mut self) {
        let moves = desk::take_icon_moves();
        if moves.is_empty() {
            return;
        }
        for (zone, from, to) in moves {
            if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == zone) {
                if from < z.items.len() && from != to {
                    let item = z.items.remove(from);
                    let at = to.min(z.items.len());
                    z.items.insert(at, item);
                    z.sort = SortKey::Manual;
                }
            }
        }
        self.persist();
    }

    fn apply_icon_transfers(&mut self) {
        let transfers = desk::take_icon_transfers();
        if transfers.is_empty() {
            return;
        }
        for (from_zone, from_index, to_zone, to_index) in transfers {
            if from_zone == to_zone {
                continue;
            }
            let item = self
                .ws
                .zones
                .iter_mut()
                .find(|z| z.id == from_zone)
                .and_then(|z| {
                    if from_index < z.items.len() {
                        z.sort = SortKey::Manual;
                        Some(z.items.remove(from_index))
                    } else {
                        None
                    }
                });
            if let Some(item) = item {
                if let Some(dst) = self.ws.zones.iter_mut().find(|z| z.id == to_zone) {
                    let at = to_index.min(dst.items.len());
                    dst.items.insert(at, item);
                    dst.sort = SortKey::Manual;
                }
            }
        }
        self.persist();
    }

    fn refresh_desk_icons(&mut self) {
        let mut known: HashSet<String> = HashSet::new();
        for z in &self.ws.zones {
            for it in &z.items {
                known.insert(it.path.to_lowercase());
            }
        }
        let mut items = Vec::new();
        for dir in desktop_dirs() {
            if let Ok(list) = scan_folder(&dir.to_string_lossy()) {
                for it in list {
                    if !known.contains(&it.path.to_lowercase()) {
                        items.push(it);
                    }
                }
            }
        }
        self.desk_icons = items;
    }

    /// Schließt die vorherige Aktion ab. Wird vor der nächsten Aktion oder
    /// beim Undo aufgerufen; so landen auch Datei-Moves im Verlauf.
    fn commit_pending_history(&mut self) {
        let Some(before) = self.pending_history.take() else {
            return;
        };
        let moves = take_file_moves();
        // Reine Status-/Auswahlklicks erzeugen keinen Verlaufseintrag.
        let unchanged = serde_json::to_string(&before).ok()
            == serde_json::to_string(&self.ws).ok();
        if unchanged && moves.is_empty() {
            return;
        }
        let label = if self.status.trim().is_empty() {
            "Aktion".to_string()
        } else {
            self.status.clone()
        };
        self.undo_stack.push(HistoryEntry {
            before,
            after: self.ws.clone(),
            moves,
            label,
        });
        if self.undo_stack.len() > 30 {
            self.undo_stack.remove(0);
        }
    }

    fn checkpoint(&mut self) {
        self.commit_pending_history();
        self.pending_history = Some(self.ws.clone());
        self.redo_stack.clear();
    }

    fn undo_last(&mut self) {
        self.commit_pending_history();
        let entry = match self.undo_stack.pop() {
            Some(e) => e,
            None => {
                self.status = "Keine Aktion zum Rückgängigmachen".to_string();
                return;
            }
        };
        for (from, to) in entry.moves.iter().rev() {
            let _ = std::fs::rename(to, from);
        }
        self.ws = entry.before.clone();
        self.redo_stack.push(entry.clone());
        self.pending_history = None;
        self.persist();
        self.refresh_desk_icons();
        self.status = format!("Rückgängig: {}", entry.label);
    }

    fn redo_last(&mut self) {
        let entry = match self.redo_stack.pop() {
            Some(e) => e,
            None => {
                self.status = "Keine Aktion zum Wiederholen".to_string();
                return;
            }
        };
        for (from, to) in &entry.moves {
            let _ = std::fs::rename(from, to);
        }
        self.ws = entry.after.clone();
        self.undo_stack.push(entry.clone());
        self.pending_history = None;
        self.persist();
        self.refresh_desk_icons();
        self.status = format!("Wiederholt: {}", entry.label);
    }

    fn restore_latest_backup(&mut self) {
        let Some(src) = latest_backup() else {
            self.status = "Keine Sicherung auf dem Desktop gefunden".to_string();
            return;
        };
        let text = match std::fs::read_to_string(src.join("zonen.json")) {
            Ok(t) => t,
            Err(e) => {
                self.status = format!("Sicherung nicht lesbar: {e}");
                return;
            }
        };
        let restored: Workspace = match serde_json::from_str(&text) {
            Ok(w) => w,
            Err(e) => {
                self.status = format!("Sicherung ungültig: {e}");
                return;
            }
        };
        let _ = backup_to_desktop();
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let store = box_store_dir();
        let old_store = model::app_dir().join(format!("Boxen-vor-restore-{secs}"));
        if store.exists() {
            let _ = std::fs::rename(&store, &old_store);
        }
        let _ = std::fs::create_dir_all(&store);
        if src.join("Boxen").exists() {
            let _ = copy_dir_all(&src.join("Boxen"), &store);
        }
        if let Ok(config) = std::fs::read_to_string(src.join("config.ini")) {
            let _ = std::fs::write(model::config_path(), config);
        }
        self.ws = restored;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_history = None;
        desk::selection_clear();
        self.persist();
        self.refresh_desk_icons();
        self.last_portal_refresh = None;
        self.status = format!("Sicherung wiederhergestellt: {}", src.display());
    }

    fn restore_all_to_desktop(&mut self) {
        self.checkpoint();
        let mut n = 0usize;
        for z in &mut self.ws.zones {
            for it in &mut z.items {
                move_item_back(it);
                n += 1;
            }
            z.items.clear();
        }
        self.persist();
        self.refresh_desk_icons();
        self.status = format!("{n} Symbole zurück auf den Desktop gelegt");
    }

    fn remove_selected(&mut self) {
        let sel = desk::take_selection();
        if sel.is_empty() {
            return;
        }
        self.checkpoint();
        let mut by_zone: std::collections::HashMap<u64, Vec<usize>> =
            std::collections::HashMap::new();
        for (z, i) in sel {
            by_zone.entry(z).or_default().push(i);
        }
        let mut n = 0usize;
        for (zid, mut idxs) in by_zone {
            idxs.sort_unstable_by(|a, b| b.cmp(a));
            if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == zid) {
                for i in idxs {
                    if i < z.items.len() {
                        let mut it = z.items.remove(i);
                        move_item_back(&mut it);
                        n += 1;
                    }
                }
            }
        }
        self.persist();
        self.refresh_desk_icons();
        self.status = format!("{n} Symbole zurück auf den Desktop gelegt");
    }

    fn apply_multi_moves(&mut self) {
        let moves = desk::take_multi_moves();
        if moves.is_empty() {
            return;
        }
        for (_from, to, slot) in moves {
            let sel = desk::take_selection();
            if sel.is_empty() {
                continue;
            }
            self.checkpoint();
            let mut by_zone: std::collections::HashMap<u64, Vec<usize>> =
                std::collections::HashMap::new();
            for (z, i) in sel {
                by_zone.entry(z).or_default().push(i);
            }
            let mut taken: Vec<model::Item> = Vec::new();
            for (zid, mut idxs) in by_zone {
                idxs.sort_unstable_by(|a, b| b.cmp(a));
                if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == zid) {
                    for i in idxs {
                        if i < z.items.len() {
                            taken.push(z.items.remove(i));
                        }
                    }
                }
            }
            taken.reverse();
            if let Some(zt) = self.ws.zones.iter_mut().find(|z| z.id == to) {
                let at = slot.min(zt.items.len());
                for (k, it) in taken.into_iter().enumerate() {
                    let p = (at + k).min(zt.items.len());
                    zt.items.insert(p, it);
                }
                zt.sort = model::SortKey::Manual;
            }
            self.persist();
        }
        self.refresh_desk_icons();
        self.status = "Auswahl verschoben".to_string();
    }

    fn apply_eject(&mut self) {
        let list = desk::take_eject();
        if list.is_empty() {
            return;
        }
        self.checkpoint();
        let mut n = 0;
        for (zone, index) in list {
            if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == zone) {
                if index < z.items.len() {
                    let mut it = z.items.remove(index);
                    move_item_back(&mut it);
                    n += 1;
                }
            }
        }
        if n > 0 {
            self.persist();
            self.refresh_desk_icons();
            self.status = format!("{n} Symbol(e) zurück auf den Desktop");
        }
    }

    fn apply_desk_to_box(&mut self) {
        let moves = desk::take_desk_to_box();
        if moves.is_empty() {
            return;
        }
        for (path, zone, slot) in moves {
            if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == zone) {
                let item = item_from_path(std::path::Path::new(&path));
                let at = slot.min(z.items.len());
                z.items.insert(at, item);
                z.sort = SortKey::Manual;
            }
        }
        self.refresh_desk_icons();
        self.persist();
    }

    fn apply_box_actions(&mut self, ctx: &egui::Context) {
        let actions = desk::take_actions();
        if actions.is_empty() {
            return;
        }
        for action in actions {
            match action {
                desk::UiAction::ToggleCollapse(id) => {
                    if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                        z.collapsed = !z.collapsed;
                        self.status = if z.collapsed {
                            "Box eingeklappt".to_string()
                        } else {
                            "Box ausgeklappt".to_string()
                        };
                    }
                    self.persist();
                }
                desk::UiAction::Settings(id) => {
                    self.sel_zone = Some(id);
                    self.page = Page::Boxes;
                    self.tab = Tab::Appearance;
                    self.desktop_mode = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    tray::show_settings();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                desk::UiAction::Rename(id) => {
                    self.rename_for = Some(id);
                    self.rename_focus = true;
                    self.rename_text = self
                        .ws
                        .zones
                        .iter()
                        .find(|z| z.id == id)
                        .map(|z| z.title.clone())
                        .unwrap_or_default();
                    self.desktop_mode = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    tray::show_settings();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                desk::UiAction::Delete(id) => {
                    self.checkpoint();
                    if let Some(pos) = self.ws.zones.iter().position(|z| z.id == id) {
                        let mut z = self.ws.zones.remove(pos);
                        // Inhalt der gelöschten Box zurück auf den Desktop.
                        for it in &mut z.items {
                            move_item_back(it);
                        }
                    }
                    if self.sel_zone == Some(id) {
                        self.sel_zone = None;
                    }
                    self.persist();
                    self.refresh_desk_icons();
                }
                desk::UiAction::NewBox => {
                    self.new_zone();
                }
                desk::UiAction::HideBoxes => {
                    tray::set_boxes_hidden(true);
                    self.status = "Boxen ausgeblendet (ALT+T zeigt sie wieder)".to_string();
                }
                desk::UiAction::Sort(id, key) => {
                    if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                        let actual = match key {
                            1 => 1,
                            5 => 5,
                            2 => 2,
                            3 => 3,
                            4 => 4,
                            _ => 1,
                        };
                        sort_zone_items(z, actual);
                        self.status = format!(
                            "Box '{}' sortiert ({} Elemente)",
                            z.title,
                            z.items.len()
                        );
                    }
                    self.persist();
                }
                desk::UiAction::EmptyBox(id) => {
                    self.checkpoint();
                    if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                        for it in &mut z.items {
                            move_item_back(it);
                        }
                        z.items.clear();
                    }
                    self.persist();
                    self.refresh_desk_icons();
                }
                desk::UiAction::BringToFront(id) => {
                    if let Some(pos) = self.ws.zones.iter().position(|z| z.id == id) {
                        if pos + 1 != self.ws.zones.len() {
                            let z = self.ws.zones.remove(pos);
                            self.ws.zones.push(z);
                            self.persist();
                        }
                    }
                }
                desk::UiAction::NewFolder(id) => {
                    self.new_folder_for = Some(id);
                    self.new_folder_name = "Neuer Ordner".to_string();
                    self.new_folder_focus = true;
                    self.desktop_mode = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    tray::show_settings();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                desk::UiAction::RenameItem(id, index) => {
                    let found = self
                        .ws
                        .zones
                        .iter()
                        .find(|z| z.id == id)
                        .and_then(|z| z.items.get(index))
                        .map(|it| (it.path.clone(), it.name.clone()));
                    if let Some((path, name)) = found {
                        self.rename_item_for = Some((id, path));
                        self.rename_item_text = name;
                        self.rename_item_focus = true;
                        self.rename_item_error.clear();
                        self.desktop_mode = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        tray::show_settings();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                }
                desk::UiAction::SetItemColor(id, index, color) => {
                    self.set_zone_item_color(id, index, color);
                }
                desk::UiAction::RemoveItem(id, index) => {
                    self.remove_zone_item(id, index);
                }
            }
        }
    }

    /// Beim echten Beenden alle Dateien aus der Box-Ablage zurück auf den
    /// Desktop legen. Die Box-Zuordnung bleibt in `zonen.json` erhalten;
    /// der nächste Start schiebt dieselben Einträge wieder in ihre Boxen.
    fn restore_items_on_exit(&mut self) {
        if self.exit_restore_done || self.shot_path.is_some() {
            return;
        }
        self.exit_restore_done = true;
        self.allow_exit = true;
        let mut moved = 0usize;
        for z in &mut self.ws.zones {
            for it in &mut z.items {
                let before = it.path.clone();
                move_item_back(it);
                if it.path != before {
                    moved += 1;
                }
            }
        }
        self.persist();
        self.refresh_desk_icons();
        #[cfg(target_os = "windows")]
        desk::set_desktop_icons_visible(true);
        self.status = if moved > 0 {
            format!("{moved} Symbole zurück auf den Desktop gelegt")
        } else {
            "Symbole liegen bereits auf dem Desktop".to_string()
        };
    }

    fn persist(&mut self) {
        if self.shot_path.is_some() {
            return;
        }
        if !self.current_resolution.is_empty() {
            let key = self.current_resolution.clone();
            self.save_current_layout(&key);
        }
        // Jede gespeicherte Modelländerung sofort auf die Ebene bringen.
        // Der Key in sync_layer_model bleibt die Feinsteuerung; diese
        // Invalidierung ist die Garantie für Einstellungen/Box-Anpassungen.
        desk::invalidate_layer();
        if let Ok(s) = serde_json::to_string_pretty(&self.ws) {
            // Vor dem Schreiben die letzte gute Fassung sichern.
            let bak = data_file().with_extension("bak.json");
            if data_file().exists() {
                let _ = std::fs::copy(data_file(), &bak);
            }
            let result = ensure_dir().and_then(|_| std::fs::write(data_file(), s));
            let config_result = save_config(&self.ws);
            match result {
                Ok(()) => {
                    self.saved = true;
                    if let Err(e) = config_result {
                        self.status = format!("Boxen gespeichert, config.ini nicht: {e}");
                    }
                }
                Err(e) => {
                    self.saved = false;
                    self.status = format!("Speichern fehlgeschlagen: {e}");
                }
            }
        }
    }

    fn zone_mut(&mut self, id: u64) -> Option<&mut Zone> {
        self.ws.zones.iter_mut().find(|z| z.id == id)
    }

    fn same_tab_group(a: &Zone, b: &Zone) -> bool {
        let g = a.tab_group.trim();
        !g.is_empty() && g.eq_ignore_ascii_case(b.tab_group.trim())
    }

    /// Prüft eine Kandidatenposition gegen Arbeitsbereich und alle anderen
    /// Boxen. Wird sowohl beim Ziehen in der Vorschau als auch beim
    /// Übernehmen der Layer-Moves verwendet.
    fn zone_allowed(&self, id: u64, x: f32, y: f32, w: f32, h: f32) -> bool {
        let Some(z) = self.ws.zones.iter().find(|z| z.id == id) else {
            return false;
        };
        let mut candidate = z.clone();
        candidate.x = x;
        candidate.y = y;
        candidate.w = w;
        candidate.h = h;
        let rect = self.layout_of(&candidate, false).rect;
        let (wl, wt, wr, wb) =
            monitor_work_area(rect.center().x, rect.center().y, self.last_ppp.max(1.0));
        if rect.left() < wl - 0.5
            || rect.top() < wt - 0.5
            || rect.right() > wr + 0.5
            || rect.bottom() > wb + 0.5
        {
            return false;
        }
        for other in &self.ws.zones {
            if other.id == id || Self::same_tab_group(z, other) {
                continue;
            }
            let r = self.layout_of(other, false).rect;
            if rects_overlap_f(
                (rect.left(), rect.top(), rect.width(), rect.height()),
                (r.left(), r.top(), r.width(), r.height()),
            ) {
                return false;
            }
        }
        let ppp = self.last_ppp.max(1.0);
        for (_, wx, wy, ww, wh) in desk::widget_rects(ppp) {
            let r = (
                wx as f32 / ppp,
                wy as f32 / ppp,
                ww as f32 / ppp,
                wh as f32 / ppp,
            );
            if rects_overlap_f(
                (rect.left(), rect.top(), rect.width(), rect.height()),
                r,
            ) {
                return false;
            }
        }
        true
    }

    fn layout_of(&self, z: &Zone, locked: bool) -> ZL {
        let s = &self.ws.settings;
        let pad = 10.0;
        let (cell_w, cell_h) = z.cell(s);
        let cols = z.cols(s);
        let visible: Vec<usize> = self
            .ws
            .zones
            .iter()
            .find(|q| q.id == z.id)
            .map(|_| {
                z.items
                    .iter()
                    .enumerate()
                    .filter(|(_, it)| self.matches(&it.name))
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default();
        let rows = if z.collapsed || locked {
            0
        } else {
            ((visible.len() as f32) / (cols as f32)).ceil() as i32
        };
        let title_h: f32 = if s.title_mode == TitleMode::Never
            && z.tab_group.trim().is_empty()
        {
            0.0
        } else {
            30.0
        };
        let auto_h = if z.items.is_empty() {
            // Leere Box: Platz für den Hinweistext, sonst wird er abgeschnitten.
            title_h + 110.0
        } else {
            title_h + 8.0 + rows as f32 * cell_h + 8.0
        };
        let h = if z.collapsed || locked {
            title_h.max(6.0)
        } else if z.h > 0.0 && s.keep_box_size {
            // Manuelle Höhe exakt beibehalten; bei zu kleinem Platz kann
            // der Inhalt per Mausrad gescrollt werden.
            z.h.max(title_h + 40.0)
        } else {
            auto_h
        };
        let rect = Rect::from_min_size(
            egui::pos2(z.x, z.y),
            egui::vec2(z.w, h.max(title_h.max(6.0))),
        );
        let title = Rect::from_min_size(rect.min, egui::vec2(rect.width(), title_h));
        let grip = Rect::from_min_size(
            egui::pos2(rect.right() - 16.0, rect.bottom() - 16.0),
            egui::vec2(16.0, 16.0),
        );
        let mut items = Vec::new();
        for (slot, _real) in visible.iter().enumerate() {
            let col = (slot as i32 % cols.max(1)) as f32;
            let row = (slot as i32 / cols.max(1)) as f32;
            items.push(Rect::from_min_size(
                egui::pos2(
                    rect.left() + pad + col * cell_w,
                    rect.top() + title_h + 8.0 + row * cell_h,
                ),
                egui::vec2(cell_w, cell_h),
            ));
        }
        ZL {
            id: z.id,
            rect,
            title,
            grip,
            items,
            locked,
        }
    }

    fn matches(&self, name: &str) -> bool {
        if self.search.trim().is_empty() {
            return true;
        }
        name.to_lowercase()
            .contains(&self.search.trim().to_lowercase())
    }

    fn visible_indices(&self, z: &Zone) -> Vec<usize> {
        z.items
            .iter()
            .enumerate()
            .filter(|(_, it)| self.matches(&it.name))
            .map(|(i, _)| i)
            .collect()
    }

    fn layouts(&self) -> Vec<ZL> {
        self.ws
            .zones
            .iter()
            .filter_map(|z| {
                let has = self.visible_indices(z);
                if !self.search.trim().is_empty() && has.is_empty() {
                    return None;
                }
                let locked = z.private && !self.unlocked.contains(&z.id);
                Some(self.layout_of(z, locked))
            })
            .collect()
    }

    fn free_spot_scan(&self, w: f32, h: f32) -> Option<(f32, f32)> {
        let s = &self.ws.settings;
        let mut taken: Vec<(f32, f32, f32, f32)> = Vec::new();
        for z in &self.ws.zones {
            let (_, cell_h) = z.cell(s);
            let cols = z.cols(s).max(1);
            let rows = ((z.items.len() as f32) / (cols as f32)).ceil() as i32;
            let auto_h = 30.0 + 8.0 + rows as f32 * cell_h + 8.0;
            let zh = if z.collapsed {
                30.0
            } else if z.h > 0.0 && s.keep_box_size {
                z.h
            } else {
                auto_h
            };
            taken.push((z.x, z.y, z.w, zh));
        }
        let (wl, wt, wr, wb) = monitor_work_area(10.0, 10.0, self.last_ppp.max(1.0));
        let gap = 12.0f32;
        // Tatsächliche Widget-Positionen freihalten, nicht nur eine Ecke.
        let ppp = self.last_ppp.max(1.0);
        for (_, wx, wy, ww, wh) in desk::widget_rects(ppp) {
            taken.push((
                wx as f32 / ppp,
                wy as f32 / ppp,
                ww as f32 / ppp,
                wh as f32 / ppp,
            ));
        }
        // Feines Raster: findet auch Lücken zwischen unregelmäßig
        // platzierten Boxen. Kein Fallback auf (40,40), damit neue Boxen
        // niemals absichtlich überlappen.
        let step = 8.0f32;
        let mut y = wt + gap;
        while y + h <= wb - gap {
            let mut x = wl + gap;
            while x + w <= wr - gap {
                let overlap = taken.iter().any(|(ox, oy, ow, oh)| {
                    x < ox + ow + gap
                        && x + w + gap > *ox
                        && y < oy + oh + gap
                        && y + h + gap > *oy
                });
                if !overlap {
                    return Some((x, y));
                }
                x += step;
            }
            y += step;
        }
        None
    }

    fn free_spot(&mut self, w: f32, h: f32) -> Option<(f32, f32)> {
        if let Some(spot) = self.free_spot_scan(w, h) {
            return Some(spot);
        }
        // Wenn wirklich kein Platz ist, erst die vorhandenen Boxen
        // überlappungsfrei anordnen und dann erneut suchen.
        self.arrange_boxes();
        self.free_spot_scan(w, h)
    }

    fn create_zone_folder(&mut self, zone_id: u64, name: &str) {
        let raw = name.trim();
        if raw.is_empty() {
            self.status = "Ordnername fehlt".to_string();
            return;
        }
        let store = box_store_dir();
        if let Err(e) = std::fs::create_dir_all(&store) {
            self.status = format!("Box-Ablage nicht anlegbar: {e}");
            return;
        }
        let safe = sanitize_component(raw);
        let path = unique_dir(&store, &safe);
        if let Err(e) = std::fs::create_dir_all(&path) {
            self.status = format!("Ordner nicht anlegbar: {e}");
            return;
        }
        let folder_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or(safe);
        self.checkpoint();
        let mut created = false;
        if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == zone_id) {
            z.items.push(Item {
                name: folder_name.clone(),
                path: path.to_string_lossy().to_string(),
                kind: ItemKind::Folder,
                color: 0,
            });
            z.sort = SortKey::Manual;
            self.status = format!("Ordner '{folder_name}' angelegt");
            self.persist();
            created = true;
        }
        if created {
            // Den neuen Ordner sofort dort zeigen, wo er verwaltet wird.
            self.sel_zone = Some(zone_id);
            self.tab = Tab::Folders;
        }
    }

    /// Setzt die Farbe eines Ordners. `0` stellt das System-Symbol wieder her.
    fn set_zone_item_color(&mut self, zone_id: u64, index: usize, color: u32) {
        let mut label = None;
        if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == zone_id) {
            if let Some(it) = z.items.get_mut(index) {
                if std::path::Path::new(&it.path).is_dir() {
                    it.kind = ItemKind::Folder;
                }
                if it.color != color {
                    it.color = color;
                    label = Some(it.name.clone());
                }
            }
        }
        if let Some(name) = label {
            self.status = if color == 0 {
                format!("Farbe für '{name}' zurückgesetzt")
            } else {
                format!("Farbe für '{name}' geändert")
            };
            self.persist();
        }
    }

    /// Nimmt einen Eintrag aus der Box und legt die echte Datei bzw. den
    /// Ordner wieder auf den Desktop. Nichts wird gelöscht.
    fn remove_zone_item(&mut self, zone_id: u64, index: usize) {
        let exists = self
            .ws
            .zones
            .iter()
            .find(|z| z.id == zone_id)
            .map(|z| index < z.items.len())
            .unwrap_or(false);
        if !exists {
            return;
        }
        self.checkpoint();
        let mut label = String::new();
        let mut in_store = false;
        if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == zone_id) {
            let mut it = z.items.remove(index);
            label = it.name.clone();
            in_store = std::path::Path::new(&it.path).starts_with(box_store_dir());
            move_item_back(&mut it);
        }
        self.persist();
        self.refresh_desk_icons();
        self.status = if in_store {
            format!("'{label}' zurück auf den Desktop gelegt")
        } else {
            format!("'{label}' aus der Box entfernt")
        };
    }

    /// Benennt einen Ordner physisch um und zieht alle gespeicherten Pfade
    /// (auch verschachtelte) nach. Vorhandene Namen werden nie überschrieben.
    /// Fehler werden an den Dialog zurückgegeben, damit er offen bleiben kann.
    fn rename_zone_item(
        &mut self,
        zone_id: u64,
        old_path: &str,
        new_name: &str,
    ) -> Result<(), String> {
        let raw = new_name.trim();
        if raw.is_empty() {
            let err = "Ordnername fehlt".to_string();
            self.status = err.clone();
            return Err(err);
        }
        let safe = sanitize_component(raw);
        let old = PathBuf::from(old_path);
        let is_folder = self
            .ws
            .zones
            .iter()
            .find(|z| z.id == zone_id)
            .and_then(|z| z.items.iter().find(|it| it.path == old_path))
            .map(|it| it.is_folder() || std::path::Path::new(&it.path).is_dir())
            .unwrap_or(false);
        if !is_folder {
            let err = "Eintrag ist kein Ordner".to_string();
            self.status = err.clone();
            return Err(err);
        }
        if old
            .file_name()
            .map(|n| n.to_string_lossy() == safe)
            .unwrap_or(false)
        {
            return Ok(());
        }
        let parent = match old.parent() {
            Some(p) => p.to_path_buf(),
            None => {
                let err = "Übergeordneter Ordner fehlt".to_string();
                self.status = err.clone();
                return Err(err);
            }
        };
        let target = parent.join(&safe);
        let case_only = target.to_string_lossy().eq_ignore_ascii_case(&old.to_string_lossy());
        if target.exists() && !case_only {
            let err = format!("Name '{safe}' ist bereits vergeben");
            self.status = err.clone();
            return Err(err);
        }
        self.checkpoint();
        if let Err(e) = std::fs::rename(&old, &target) {
            let err = format!("Umbenennen fehlgeschlagen: {e}");
            self.status = err.clone();
            return Err(err);
        }
        let old_text = old.to_string_lossy().to_string();
        let new_text = target.to_string_lossy().to_string();
        record_move(&old_text, &new_text);
        retarget_item_paths(&mut self.ws, &old_text, &new_text, &safe);
        shell_refresh_dir(&parent);
        self.persist();
        self.status = format!("Ordner umbenannt in '{safe}'");
        Ok(())
    }

    fn new_zone(&mut self) {
        let Some((x, y)) = self.free_spot(300.0, 220.0) else {
            self.status = "Kein freier Platz für eine neue Box".to_string();
            return;
        };
        let id = self.ws.next_id;
        self.ws.next_id += 1;
        let mut z = Zone::new(id, &format!("Zone {}", id), x, y, 300.0, palette_color(id as usize));
        z.items.clear();
        self.ws.zones.push(z);
        self.sel_zone = Some(id);
        self.clamp_zones(self.last_ppp.max(1.0));
        self.status = "Neue Zone angelegt".to_string();
        self.persist();
    }

    fn handle_input(&mut self, resp: &egui::Response, ctx: &egui::Context, ls: &[ZL]) {
        if resp.drag_started() {
            if let Some(p) = resp.interact_pointer_pos() {
                let mut done = false;
                for zl in ls.iter().rev() {
                    if !zl.rect.contains(p) {
                        continue;
                    }
                    if zl.grip.contains(p) {
                        if let Some(z) = self.ws.zones.iter().find(|z| z.id == zl.id) {
                            let w = z.w;
                            self.drag = Some(Drag::Resize {
                                id: zl.id,
                                start_w: w,
                                start_x: p.x,
                            });
                        }
                        done = true;
                        break;
                    }
                    if zl.title.contains(p) {
                        self.drag = Some(Drag::Zone { id: zl.id });
                        self.sel_zone = Some(zl.id);
                        self.sel_item = None;
                        done = true;
                        break;
                    }
                    if let Some(z) = self.ws.zones.iter().find(|z| z.id == zl.id) {
                        let vis = self.visible_indices(z);
                        let mut hit = None;
                        for (slot, rect) in zl.items.iter().enumerate() {
                            if rect.contains(p) {
                                if let Some(real) = vis.get(slot) {
                                    hit = Some(*real);
                                }
                                break;
                            }
                        }
                        if let Some(real) = hit {
                            if !zl.locked {
                                self.drag = Some(Drag::Item {
                                    from: zl.id,
                                    index: real,
                                    pos: p,
                                });
                                self.sel_item = Some((zl.id, real));
                                self.sel_zone = Some(zl.id);
                                done = true;
                            }
                        }
                    }
                    break;
                }
                if !done {
                    self.sel_item = None;
                    self.sel_zone = None;
                }
            }
        }

        if resp.dragged() {
            let d = ctx.input(|i| i.pointer.delta());
            let pointer = ctx.input(|i| i.pointer.interact_pos());
            match &mut self.drag {
                Some(Drag::Zone { id, .. }) => {
                    let id = *id;
                    if let Some(z) = self.ws.zones.iter().find(|z| z.id == id) {
                        let (nx, ny, w, h) = (z.x + d.x, z.y + d.y, z.w, z.h);
                        if self.zone_allowed(id, nx, ny, w, h) {
                            if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                                z.x = nx;
                                z.y = ny;
                            }
                        }
                    }
                }
                Some(Drag::Resize {
                    id,
                    start_w,
                    start_x,
                }) => {
                    let id = *id;
                    let sw = *start_w;
                    let sx = *start_x;
                    if let Some(px) = pointer.map(|p| p.x) {
                        if let Some(z) = self.ws.zones.iter().find(|z| z.id == id) {
                            let nw = (sw + (px - sx)).clamp(180.0, 1400.0);
                            if self.zone_allowed(id, z.x, z.y, nw, z.h) {
                                if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                                    z.w = nw;
                                }
                            }
                        }
                    }
                }
                Some(Drag::Item { pos, .. }) => {
                    if let Some(p) = pointer {
                        *pos = p;
                    }
                }
                None => {}
            }
        }

        if resp.drag_stopped() {
            let snap = self.ws.settings.snap;
            let step = self.ws.settings.snap_step.max(1.0);
            match self.drag.take() {
                Some(Drag::Zone { id, .. }) => {
                    if let Some(z) = self.ws.zones.iter().find(|z| z.id == id) {
                        let (mut nx, mut ny, w, h) = (z.x, z.y, z.w, z.h);
                        if snap {
                            nx = (nx / step).round() * step;
                            ny = (ny / step).round() * step;
                        }
                        if self.zone_allowed(id, nx, ny, w, h) {
                            if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                                z.x = nx;
                                z.y = ny;
                            }
                        }
                    }
                    self.persist();
                }
                Some(Drag::Resize { id, .. }) => {
                    if let Some(z) = self.ws.zones.iter().find(|z| z.id == id) {
                        let mut nw = z.w;
                        if snap {
                            nw = (nw / step).round() * step;
                            nw = nw.max(180.0);
                        }
                        if self.zone_allowed(id, z.x, z.y, nw, z.h) {
                            if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                                z.w = nw;
                            }
                        }
                    }
                    self.persist();
                }
                Some(Drag::Item { from, index, pos }) => {
                    let target = ls
                        .iter()
                        .rev()
                        .find(|zl| zl.rect.contains(pos) && !zl.locked)
                        .map(|zl| zl.id);
                    if let Some(to) = target {
                        if to != from {
                            let item = self
                                .ws
                                .zones
                                .iter_mut()
                                .find(|z| z.id == from)
                                .and_then(|z| {
                                    if index < z.items.len() {
                                        Some(z.items.remove(index))
                                    } else {
                                        None
                                    }
                                });
                            if let Some(it) = item {
                                let mut new_index = 0usize;
                                if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == to) {
                                    z.items.push(it);
                                    new_index = z.items.len().saturating_sub(1);
                                }
                                self.sel_item = Some((to, new_index));
                            }
                            self.persist();
                        }
                    }
                }
                None => {}
            }
        }

        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                self.sel_item = None;
                self.sel_zone = None;
                for zl in ls.iter().rev() {
                    if zl.title.contains(p) {
                        self.sel_zone = Some(zl.id);
                        break;
                    }
                    if zl.rect.contains(p) {
                        self.sel_zone = Some(zl.id);
                        if !zl.locked {
                            if let Some(z) = self.ws.zones.iter().find(|z| z.id == zl.id) {
                                let vis = self.visible_indices(z);
                                for (slot, rect) in zl.items.iter().enumerate() {
                                    if rect.contains(p) {
                                        if let Some(real) = vis.get(slot) {
                                            self.sel_item = Some((zl.id, *real));
                                        }
                                        break;
                                    }
                                }
                            }
                        }
                        break;
                    }
                }
            }
        }

        if resp.double_clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let mut handled = false;
                for zl in ls.iter().rev() {
                    if !zl.rect.contains(p) {
                        continue;
                    }
                    if zl.locked && !zl.title.contains(p) {
                        // Auch bei ausgeblendetem Titel muss eine gesperrte
                        // Box per Doppelklick entsperrbar sein.
                        self.pass_for = Some(zl.id);
                        self.pass_input.clear();
                        self.pass_err.clear();
                        handled = true;
                        break;
                    }
                    if zl.title.contains(p) {
                        if zl.locked {
                            self.pass_for = Some(zl.id);
                            self.pass_input.clear();
                            self.pass_err.clear();
                        } else if let Some(z) = self.ws.zones.iter().find(|z| z.id == zl.id) {
                            if z.private {
                                self.pass_for = Some(zl.id);
                                self.pass_input.clear();
                                self.pass_err.clear();
                            }
                        }
                        handled = true;
                        break;
                    }
                    if !zl.locked {
                        if let Some(z) = self.ws.zones.iter().find(|z| z.id == zl.id) {
                            let vis = self.visible_indices(z);
                            let mut hit = None;
                            for (slot, rect) in zl.items.iter().enumerate() {
                                if rect.contains(p) {
                                    if let Some(real) = vis.get(slot) {
                                        hit = Some(*real);
                                    }
                                    break;
                                }
                            }
                            if let Some(real) = hit {
                                if let Some(it) = z.items.get(real) {
                                    if ctx.input(|i| i.modifiers.ctrl) {
                                        open_path(&it.path);
                                    } else {
                                        open_path(&it.path);
                                    }
                                    self.status = format!("Geöffnet: {}", it.name);
                                }
                            }
                        }
                        handled = true;
                    }
                    break;
                }
                let _ = handled;
            }
        }

        if resp.secondary_clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let mut m = CtxMenu {
                    pos: p,
                    zone: None,
                    item: None,
                };
                for zl in ls.iter().rev() {
                    if zl.rect.contains(p) {
                        m.zone = Some(zl.id);
                        if !zl.locked {
                            if let Some(z) = self.ws.zones.iter().find(|z| z.id == zl.id) {
                                let vis = self.visible_indices(z);
                                for (slot, rect) in zl.items.iter().enumerate() {
                                    if rect.contains(p) {
                                        if let Some(real) = vis.get(slot) {
                                            m.item = Some((zl.id, *real));
                                        }
                                        break;
                                    }
                                }
                            }
                        }
                        break;
                    }
                }
                self.menu = Some(m);
            }
        }
    }

    fn paint(&self, _ui: &mut egui::Ui, painter: &egui::Painter, rect: Rect, ls: &[ZL], ctx: &egui::Context) {
        let hover_files = !ctx.input(|i| i.raw.hovered_files.is_empty());
        let hover_pos = ctx.input(|i| i.pointer.hover_pos());
        let bg_top = Color32::from_rgb(30, 34, 42);
        let bg_bot = Color32::from_rgb(20, 23, 29);
        let half = Rect::from_min_size(
            rect.min,
            egui::vec2(rect.width(), rect.height() * 0.55),
        );
        painter.rect_filled(half, Rounding::same(0.0), bg_top);
        painter.rect_filled(
            Rect::from_min_max(egui::pos2(rect.left(), half.bottom()), rect.max),
            Rounding::same(0.0),
            bg_bot,
        );

        if self.ws.settings.show_grid {
            let step = self.ws.settings.snap_step.max(8.0);
            let mut x = rect.left();
            while x < rect.right() {
                painter.line_segment(
                    [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
                );
                x += step;
            }
            let mut y = rect.top();
            while y < rect.bottom() {
                painter.line_segment(
                    [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
                );
                y += step;
            }
        }

        if self.ws.zones.is_empty() {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Rechtsklick \u{2192} Neue Zone",
                FontId::proportional(16.0),
                Color32::from_rgb(120, 128, 140),
            );
        }

        for zl in ls.iter() {
            let z = match self.ws.zones.iter().find(|z| z.id == zl.id) {
                Some(z) => z,
                None => continue,
            };
            let (fr, fg, fb) = z.frame_rgb();
            let accent = Color32::from_rgb(fr, fg, fb);
            let selected = self.sel_zone == Some(z.id);
            let drop_hover =
                hover_files && !zl.locked && hover_pos.map_or(false, |p| zl.rect.contains(p));
            let (br, bgc, bb) = z.body_rgb();
            let body = Color32::from_rgba_unmultiplied(br, bgc, bb, 226);
            let r = z.corner(zl.rect.height());
            painter.rect_filled(zl.rect, Rounding::same(r), body);
            painter.rect_stroke(
                zl.rect,
                Rounding::same(r),
                Stroke::new(
                    z.border(selected || drop_hover),
                    if selected || drop_hover {
                        accent
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 26)
                    },
                ),
            );
            if zl.title.height() > 0.0 {
                let head = zl.title;
                painter.rect_filled(
                    head,
                    Rounding {
                        nw: r,
                        ne: r,
                        sw: 0.0,
                        se: 0.0,
                    },
                    Color32::from_rgba_unmultiplied(
                        accent.r(),
                        accent.g(),
                        accent.b(),
                        if z.collapsed { 90 } else { 130 },
                    ),
                );
                painter.rect_filled(
                    Rect::from_min_size(zl.rect.min, egui::vec2(4.0, head.height())),
                    Rounding {
                        nw: r,
                        ne: 0.0,
                        sw: 0.0,
                        se: 0.0,
                    },
                    accent,
                );
                let arrow = if z.collapsed { "\u{25B8}" } else { "\u{25BE}" };
                painter.text(
                    egui::pos2(zl.rect.left() + 12.0, zl.rect.top() + head.height() / 2.0),
                    Align2::LEFT_CENTER,
                    arrow,
                    FontId::proportional(13.0),
                    Color32::from_rgb(240, 242, 246),
                );
                let mut title = z.title.clone();
                if z.private {
                    title = format!("\u{1F512} {}", title);
                }
                painter.text(
                    egui::pos2(zl.rect.left() + 26.0, zl.rect.top() + head.height() / 2.0),
                    Align2::LEFT_CENTER,
                    ellipsize(&title, 26),
                    FontId::proportional(14.0),
                    Color32::from_rgb(240, 242, 246),
                );
                let count = format!("{}", z.items.len());
                painter.text(
                    egui::pos2(zl.rect.right() - 12.0, zl.rect.top() + head.height() / 2.0),
                    Align2::RIGHT_CENTER,
                    count,
                    FontId::proportional(12.0),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 170),
                );
            }

            if zl.locked {
                painter.text(
                    egui::pos2(zl.rect.center().x, zl.rect.top() + 20.0 + 0.0),
                    Align2::CENTER_CENTER,
                    "",
                    FontId::proportional(12.0),
                    accent,
                );
                painter.text(
                    zl.rect.center(),
                    Align2::CENTER_CENTER,
                    "gesperrt \u{2013} Doppelklick zum Entsperren",
                    FontId::proportional(12.0),
                    Color32::from_rgb(170, 178, 190),
                );
                continue;
            }

            let vis = self.visible_indices(z);
            for (slot, cell) in zl.items.iter().enumerate() {
                let real = match vis.get(slot) {
                    Some(r) => *r,
                    None => continue,
                };
                let it = match z.items.get(real) {
                    Some(i) => i,
                    None => continue,
                };
                let sel = self.sel_item == Some((z.id, real));
                let icon = z.icon_px(&self.ws.settings, cell.width());
                let icon_rect = Rect::from_min_size(
                    egui::pos2(cell.center().x - icon / 2.0, cell.top()),
                    egui::vec2(icon, icon),
                );
                let shade = if it.color != 0 {
                    let (r, g, b) = color_rgb(it.color);
                    Color32::from_rgb(r, g, b)
                } else {
                    match it.kind {
                        ItemKind::Folder => Color32::from_rgb(214, 178, 92),
                        ItemKind::Shortcut => Color32::from_rgb(140, 170, 220),
                        ItemKind::File => Color32::from_rgb(196, 202, 212),
                    }
                };
                painter.rect_filled(icon_rect, Rounding::same(6.0), shade);
                painter.rect_stroke(
                    icon_rect,
                    Rounding::same(6.0),
                    Stroke::new(
                        if sel { 2.0_f32 } else { 1.0_f32 },
                        if sel {
                            accent
                        } else {
                            Color32::from_rgba_unmultiplied(0, 0, 0, 60)
                        },
                    ),
                );
                let glyph: String = it
                    .name
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_else(|| "?".to_string());
                painter.text(
                    icon_rect.center(),
                    Align2::CENTER_CENTER,
                    glyph,
                    FontId::proportional(icon * 0.42),
                    Color32::from_rgb(38, 42, 50),
                );
                let show_label =
                    self.ws.settings.labels && (!self.ws.settings.auto_hide || sel);
                if show_label {
                    let label_color = if sel {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(216, 221, 230)
                    };
                    if self.ws.settings.view.single_column() {
                        let room = (cell.right() - icon_rect.right() - 6.0).max(20.0);
                        let chars = (room / 6.2).max(4.0) as usize;
                        painter.text(
                            egui::pos2(icon_rect.right() + 6.0, cell.center().y),
                            Align2::LEFT_CENTER,
                            ellipsize(&it.name, chars),
                            FontId::proportional(11.0),
                            label_color,
                        );
                    } else {
                        let chars = ((cell.width() - 4.0) / 6.2).max(4.0) as usize;
                        painter.text(
                            egui::pos2(cell.center().x, icon_rect.bottom() + 3.0),
                            Align2::CENTER_TOP,
                            ellipsize(&it.name, chars),
                            FontId::proportional(11.0),
                            label_color,
                        );
                    }
                }
            }

            if !z.collapsed {
                painter.rect_filled(
                    zl.grip,
                    Rounding::same(2.0),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 30),
                );
            }
        }

        if let Some(Drag::Item { pos, from, index }) = &self.drag {
            if let Some(z) = self.ws.zones.iter().find(|z| z.id == *from) {
                if let Some(it) = z.items.get(*index) {
                    let icon = self.ws.settings.icon;
                    let r = Rect::from_center_size(
                        *pos,
                        egui::vec2(icon, icon),
                    );
                    painter.rect_filled(
                        r,
                        Rounding::same(6.0),
                        Color32::from_rgba_unmultiplied(196, 202, 212, 200),
                    );
                    painter.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        ellipsize(&it.name, 12),
                        FontId::proportional(10.0),
                        Color32::from_rgb(30, 34, 42),
                    );
                }
            }
        }

        let _ = ctx;
    }

    fn context_menu(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut action: Option<String> = None;
        if let Some(m) = &self.menu {
            let pos = m.pos;
            let zone = m.zone;
            let item = m.item;
            egui::Area::new(egui::Id::new("ctxmenu"))
                .fixed_pos(pos)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_min_width(196.0);
                        if let Some((zid, idx)) = item {
                            if ui.button("Öffnen").clicked() {
                                action = Some(format!("open:{zid}:{idx}"));
                                close = true;
                            }
                            if ui.button("Aus Zone entfernen").clicked() {
                                action = Some(format!("remove:{zid}:{idx}"));
                                close = true;
                            }
                            ui.separator();
                        }
                        if let Some(zid) = zone {
                            if ui.button("Umbenennen").clicked() {
                                action = Some(format!("rename:{zid}"));
                                close = true;
                            }
                            let collapsed = self
                                .ws
                                .zones
                                .iter()
                                .find(|z| z.id == zid)
                                .map(|z| z.collapsed)
                                .unwrap_or(false);
                            if ui
                                .button(if collapsed {
                                    "Ausklappen"
                                } else {
                                    "Einklappen"
                                })
                                .clicked()
                            {
                                action = Some(format!("collapse:{zid}"));
                                close = true;
                            }
                            if ui.button("Nach Namen sortieren").clicked() {
                                action = Some(format!("sort:{zid}"));
                                close = true;
                            }
                            if ui.button("Automatisch anordnen (Regeln)").clicked() {
                                action = Some("arrange".to_string());
                                close = true;
                            }
                            if ui.button("Dateien hinzufügen...").clicked() {
                                action = Some(format!("add:{zid}"));
                                close = true;
                            }
                            if ui.button("Farbe wechseln").clicked() {
                                action = Some(format!("color:{zid}"));
                                close = true;
                            }
                            let private = self
                                .ws
                                .zones
                                .iter()
                                .find(|z| z.id == zid)
                                .map(|z| z.private)
                                .unwrap_or(false);
                            if ui
                                .button(if private {
                                    "Privatsphäre aus"
                                } else {
                                    "Privatsphäre an"
                                })
                                .clicked()
                            {
                                action = Some(format!("private:{zid}"));
                                close = true;
                            }
                            if ui.button("Zone entfernen").clicked() {
                                action = Some(format!("zonedelete:{zid}"));
                                close = true;
                            }
                            ui.separator();
                        } else if ui.button("Neue Zone").clicked() {
                            action = Some("newzone".to_string());
                            close = true;
                        }
                        if ui.button("Einstellungen").clicked() {
                            action = Some("settings".to_string());
                            close = true;
                        }
                        if ui.button("Über dieses Programm").clicked() {
                            action = Some("about".to_string());
                            close = true;
                        }
                    });
                });
        } else {
            return;
        }
        if ctx.input(|i| i.pointer.any_click() && i.pointer.button_clicked(egui::PointerButton::Primary)) {
            if let Some(m) = &self.menu {
                let p = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(m.pos);
                let near = Rect::from_min_size(m.pos, egui::vec2(200.0, 340.0)).contains(p);
                if !near {
                    close = true;
                }
            }
        }
        if close {
            self.menu = None;
        }
        if let Some(a) = action {
            self.run_action(&a);
        }
    }

    fn run_action(&mut self, a: &str) {
        let parts: Vec<&str> = a.split(':').collect();
        match parts[0] {
            "open" => {
                if parts.len() == 3 {
                    let zid: u64 = parts[1].parse().unwrap_or(0);
                    let idx: usize = parts[2].parse().unwrap_or(0);
                    if let Some(z) = self.ws.zones.iter().find(|z| z.id == zid) {
                        if let Some(it) = z.items.get(idx) {
                            open_path(&it.path);
                            self.status = format!("Geöffnet: {}", it.name);
                        }
                    }
                }
            }
            "remove" => {
                if parts.len() == 3 {
                    let zid: u64 = parts[1].parse().unwrap_or(0);
                    let idx: usize = parts[2].parse().unwrap_or(0);
                    if let Some(z) = self.zone_mut(zid) {
                        if idx < z.items.len() {
                            let mut it = z.items.remove(idx);
                            // Verknüpfung zurück auf den Desktop legen.
                            move_item_back(&mut it);
                        }
                    }
                    self.persist();
                }
            }
            "rename" => {
                if parts.len() == 2 {
                    let zid: u64 = parts[1].parse().unwrap_or(0);
                    let t = self
                        .ws
                        .zones
                        .iter()
                        .find(|z| z.id == zid)
                        .map(|z| z.title.clone())
                        .unwrap_or_default();
                    if !t.is_empty() {
                        self.rename_for = Some(zid);
                        self.rename_text = t;
                    }
                }
            }
            "collapse" => {
                if parts.len() == 2 {
                    let zid: u64 = parts[1].parse().unwrap_or(0);
                    if let Some(z) = self.zone_mut(zid) {
                        z.collapsed = !z.collapsed;
                    }
                    self.persist();
                }
            }
            "sort" => {
                if parts.len() == 2 {
                    let zid: u64 = parts[1].parse().unwrap_or(0);
                    if let Some(z) = self.zone_mut(zid) {
                        z.items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                        z.sort = SortKey::Name;
                    }
                    self.status = "Nach Namen sortiert".to_string();
                    self.persist();
                }
            }
            "add" => {
                if parts.len() == 2 {
                    let zid: u64 = parts[1].parse().unwrap_or(0);
                    self.add_for = Some(zid);
                    self.add_path.clear();
                }
            }
            "color" => {
                if parts.len() == 2 {
                    let zid: u64 = parts[1].parse().unwrap_or(0);
                    if let Some(z) = self.zone_mut(zid) {
                        let cur = FRAME_PALETTE
                            .iter()
                            .position(|c| parse_color(c, 0) == z.frame)
                            .unwrap_or(0);
                        z.frame = palette_color(cur + 1);
                        if z.frame_width == 0 {
                            z.frame_width = 1;
                        }
                    }
                    self.persist();
                }
            }
            "private" => {
                if parts.len() == 2 {
                    let zid: u64 = parts[1].parse().unwrap_or(0);
                    if let Some(z) = self.zone_mut(zid) {
                        z.private = !z.private;
                    }
                    self.unlocked.clear();
                    self.persist();
                }
            }
            "zonedelete" => {
                if parts.len() == 2 {
                    let zid: u64 = parts[1].parse().unwrap_or(0);
                    if let Some(pos) = self.ws.zones.iter().position(|z| z.id == zid) {
                        let mut z = self.ws.zones.remove(pos);
                        for it in &mut z.items {
                            move_item_back(it);
                        }
                    }
                    self.persist();
                }
            }
            "newzone" => self.new_zone(),
            "settings" => {
                self.desktop_mode = false;
                self.page = Page::Boxes;
                self.tab = Tab::Box;
            }
            "arrange" => {
                let n = apply_rules(&mut self.ws);
                self.status = format!("{n} Einträge nach Regeln verschoben");
                self.persist();
            }
            "about" => self.show_about = true,
            _ => {}
        }
    }

    fn windows(&mut self, ctx: &egui::Context) {
        if self.confirm_restore {
            let backup = latest_backup();
            let mut open = true;
            let mut restore = false;
            egui::Window::new("Sicherung wiederherstellen")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    match &backup {
                        Some(p) => {
                            ui.label(
                                egui::RichText::new(format!("Sicherung: {}", p.display()))
                                    .size(11.0)
                                    .color(TEXT_DIM),
                            );
                            ui.label(
                                "Die aktuelle Konfiguration und die Box-Ablage werden vorher gesichert. Die aktuelle Box-Ablage bleibt als 'Boxen-vor-restore-*' erhalten.",
                            );
                        }
                        None => {
                            ui.label("Keine EasyDesk-Sicherung auf dem Desktop gefunden.");
                        }
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if backup.is_some() && ui.button("Wiederherstellen").clicked() {
                            restore = true;
                        }
                        if ui.button("Abbrechen").clicked() {
                            self.confirm_restore = false;
                        }
                    });
                });
            if restore {
                self.confirm_restore = false;
                self.restore_latest_backup();
            } else if !open {
                self.confirm_restore = false;
            }
        }
        if !self.ws.settings.seen_tab_hint
            && self.ws.zones.len() >= 2
            && self.shot_path.is_none()
        {
            let mut open = true;
            let mut dismiss = false;
            egui::Window::new("Tab-Modus")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.heading("Boxen als Registerkarten");
                    ui.add_space(4.0);
                    ui.label(
                        "Ziehen Sie eine Box auf eine andere, um sie als Registerkarten zu \
                         verbinden. Alternativ im Erscheinungsbild dieselbe Tab-Gruppe eintragen.",
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new("Jetzt ausprobieren")
                                    .fill(PURPLE)
                                    .rounding(Rounding::same(6.0)),
                            )
                            .clicked()
                        {
                            self.tab = Tab::Box;
                            self.page = Page::Boxes;
                            dismiss = true;
                        }
                        if ui.button("Später").clicked() {
                            dismiss = true;
                        }
                    });
                });
            if dismiss || !open {
                self.ws.settings.seen_tab_hint = true;
                self.persist();
            }
        }

        if self.create_dialog {
            let mut open = true;
            let mut create = false;
            let mut cancel = false;
            egui::Window::new("Eine Box erstellen")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    let preview =
                        Zone::new(0, &self.new_box_name, 0.0, 0.0, 300.0, SWATCHES[self.new_box_color]);
                    let mut preview_settings = self.ws.settings.clone();
                    preview_settings.transparency = self.new_box_transparency;
                    draw_box_preview(ui, &preview, &preview_settings, 360.0);
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Name").size(11.5).color(TEXT_DIM));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_box_name)
                            .desired_width(360.0),
                    );
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Farbe").size(11.5).color(TEXT_DIM));
                    ui.horizontal_wrapped(|ui| {
                        for (i, rgb) in SWATCHES.iter().enumerate() {
                            let color = Color32::from_rgb(
                                (rgb >> 16) as u8,
                                (rgb >> 8) as u8,
                                *rgb as u8,
                            );
                            let (r, resp) =
                                ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::click());
                            ui.painter().rect_filled(r, Rounding::same(5.0), color);
                            if i == self.new_box_color {
                                ui.painter().rect_stroke(
                                    r,
                                    Rounding::same(5.0),
                                    Stroke::new(2.0_f32, Color32::WHITE),
                                );
                            }
                            let resp =
                                resp.on_hover_text(SWATCH_NAMES[i % SWATCH_NAMES.len()]);
                            if resp.clicked() {
                                self.new_box_color = i;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.add(
                        egui::Slider::new(&mut self.new_box_transparency, 0..=90)
                            .text("Transparenz")
                            .suffix(" %"),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new("Jetzt erstellen")
                                    .fill(PURPLE)
                                    .rounding(Rounding::same(6.0))
                                    .min_size(egui::vec2(160.0, 34.0)),
                            )
                            .clicked()
                        {
                            create = true;
                        }
                        if ui
                            .add(
                                egui::Button::new("Abbrechen")
                                    .fill(Color32::from_rgb(50, 50, 70))
                                    .rounding(Rounding::same(6.0))
                                    .min_size(egui::vec2(120.0, 34.0)),
                            )
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                });
            if create {
                let name = if self.new_box_name.trim().is_empty() {
                    format!("Box {}", self.ws.zones.len() + 1)
                } else {
                    self.new_box_name.trim().to_string()
                };
                let id = self.ws.next_id;
                self.ws.next_id += 1;
                let k = self.ws.zones.len();
                let x = 40.0 + 340.0 * ((k % 2) as f32);
                let y = 40.0 + 280.0 * ((k / 2) as f32);
                let mut zone = Zone::new(id, &name, x, y, 300.0, SWATCHES[self.new_box_color]);
                zone.items.clear();
                self.ws.zones.push(zone);
                self.ws.settings.transparency = self.new_box_transparency;
                self.sel_zone = Some(id);
                self.persist();
                self.create_dialog = false;
            } else if cancel || !open {
                self.create_dialog = false;
            }
        }

        if self.show_settings {
            let mut open = self.show_settings;
            egui::Window::new("Einstellungen")
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.checkbox(&mut self.ws.settings.snap, "Am Raster einrasten");
                    ui.add(
                        egui::Slider::new(&mut self.ws.settings.snap_step, 4.0..=64.0)
                            .text("Rasterweite"),
                    );
                    ui.checkbox(&mut self.ws.settings.show_grid, "Raster anzeigen");
                    ui.add(
                        egui::Slider::new(&mut self.ws.settings.icon, 24.0..=96.0)
                            .text("Symbolgröße"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.ws.settings.label_size, 7.0..=22.0)
                            .text("Beschriftungsgröße"),
                    );
                    ui.checkbox(&mut self.ws.settings.labels, "Beschriftungen anzeigen");
                    ui.checkbox(&mut self.ws.settings.auto_hide, "Beschriftung nur bei Auswahl");
                    egui::ComboBox::from_label("Ansicht")
                        .selected_text(self.ws.settings.view.label())
                        .show_ui(ui, |ui| {
                            for v in ViewStyle::ALL {
                                ui.selectable_value(&mut self.ws.settings.view, v, v.label());
                            }
                        });
                    egui::ComboBox::from_label("Anordnung")
                        .selected_text(self.ws.settings.arrangement.label())
                        .show_ui(ui, |ui| {
                            for a in Arrangement::ALL {
                                ui.selectable_value(
                                    &mut self.ws.settings.arrangement,
                                    a,
                                    a.label(),
                                );
                            }
                        });
                    ui.separator();
                    ui.label("Regeln – ordnen Einträge nach Mustern in Zonen ein:");
                    egui::ScrollArea::vertical()
                        .id_source("regeln")
                        .max_height(150.0)
                        .show(ui, |ui| {
                    let mut remove_at: Option<usize> = None;
                    let n_rules = self.ws.rules.len();
                    for i in 0..n_rules {
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_source(("regelart", i))
                                .width(110.0)
                                .selected_text(self.ws.rules[i].kind.label())
                                .show_ui(ui, |ui| {
                                    for k in RuleKind::ALL {
                                        ui.selectable_value(&mut self.ws.rules[i].kind, k, k.label());
                                    }
                                });
                            ui.add(
                                egui::TextEdit::singleline(&mut self.ws.rules[i].pattern)
                                    .hint_text("Muster")
                                    .desired_width(104.0),
                            );
                            ui.label("in");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.ws.rules[i].target)
                                    .hint_text("Zone")
                                    .desired_width(104.0),
                            );
                            if ui.small_button("x").clicked() {
                                remove_at = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove_at {
                        if i < self.ws.rules.len() {
                            self.ws.rules.remove(i);
                            self.persist();
                        }
                    }
                        });
                    ui.horizontal(|ui| {
                        if ui.button("Regel hinzufügen").clicked() {
                            self.ws.rules.push(Rule::new(RuleKind::Extension));
                            self.persist();
                        }
                        if ui.button("Regeln jetzt anwenden").clicked() {
                            let n = apply_rules(&mut self.ws);
                            self.status = format!("{n} Einträge nach Regeln verschoben");
                            self.persist();
                        }
                    });
                    ui.label(format!(
                        "{} Regel(n). Ein leeres Muster trifft nichts.",
                        self.ws.rules.len()
                    ));
                    ui.separator();
                    if ui.button("Alles speichern").clicked() {
                        self.persist();
                        self.status =
                            format!("Gespeichert: {} und {}", config_path().display(), data_file().display());
                    }
                    if ui.button("Beispielanordnung wiederherstellen").clicked() {
                        self.ws = Workspace::demo();
                        self.persist();
                    }
                });
            // Beim Schließen die zuletzt geänderten Regler sichern; das
            // Original speichert ebenfalls automatisch.
            if !open {
                self.persist();
            }
            self.show_settings = open;
        }

        if self.show_about {
            let mut open = self.show_about;
            egui::Window::new("Über dieses Programm")
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.heading("EasyDesk");
                    ui.label(format!(
                        "Version {} \u{2013} eigener Neubau",
                        env!("CARGO_PKG_VERSION")
                    ));
                    ui.label("Sammlungen von Symbolen auf dem Hintergrund,");
                    ui.label("ohne Werbung, ohne Konto, ohne Netzverbindung.");
                    ui.separator();
                    ui.label("Daten liegen unter %APPDATA%\\EasyDesk:");
                    ui.label("config.ini für das Aussehen je Box, zonen.json für die Einträge.");
                });
            self.show_about = open;
        }

        if let Some(zid) = self.pass_for {
            let mut open = true;
            let mut submit = false;
            egui::Window::new("Gesperrte Zone")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label("Passwort eingeben:");
                    let r = ui.text_edit_singleline(&mut self.pass_input);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    if !self.pass_err.is_empty() {
                        ui.colored_label(Color32::from_rgb(220, 120, 120), &self.pass_err);
                    }
                    if ui.button("Entsperren").clicked() {
                        submit = true;
                    }
                });
            if submit {
                let ok = self
                    .ws
                    .zones
                    .iter()
                    .find(|z| z.id == zid)
                    .map(|z| z.check_password(&self.pass_input))
                    .unwrap_or(false);
                let set_now = self
                    .ws
                    .zones
                    .iter()
                    .find(|z| z.id == zid)
                    .map(|z| z.password.is_empty() && !self.pass_input.trim().is_empty())
                    .unwrap_or(false);
                if set_now {
                    let pw = self.pass_input.clone();
                    if let Some(z) = self.zone_mut(zid) {
                        z.set_password(&pw);
                    }
                    self.unlocked.insert(zid);
                    self.pass_for = None;
                    self.pass_input.clear();
                    self.pass_err.clear();
                    self.status = "Passwort gesetzt".to_string();
                    self.persist();
                } else if ok {
                    self.unlocked.insert(zid);
                    self.pass_for = None;
                    self.pass_input.clear();
                    self.pass_err.clear();
                    self.status = "Zone entsperrt".to_string();
                } else {
                    self.pass_err = "Passwort stimmt nicht".to_string();
                    self.pass_input.clear();
                }
            }
            if !open {
                self.pass_for = None;
                self.pass_input.clear();
                self.pass_err.clear();
            }
        }

        if let Some(zid) = self.add_for {
            let mut open = true;
            let mut submit = false;
            egui::Window::new("Dateien hinzufügen")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label("Pfad (Datei oder Ordner), eine Zeile je Eintrag:");
                    ui.add(
                        egui::TextEdit::multiline(&mut self.add_path)
                            .desired_rows(3)
                            .desired_width(420.0),
                    );
                    if ui.button("Hinzufügen").clicked() {
                        submit = true;
                    }
                });
            if submit {
                let mut n = 0;
                let lines: Vec<String> = self
                    .add_path
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
                for l in lines {
                    let p = std::path::Path::new(&l);
                    let it = item_from_path(p);
                    if let Some(z) = self.zone_mut(zid) {
                        z.items.push(it);
                        n += 1;
                    }
                }
                if n > 0 {
                    self.status = format!("{} Einträge hinzugefügt", n);
                    self.persist();
                }
                self.add_for = None;
                self.add_path.clear();
            }
            if !open {
                self.add_for = None;
                self.add_path.clear();
            }
        }
        if let Some(zid) = self.rename_for {
            let mut open = true;
            let mut submit = false;
            egui::Window::new("Zone umbenennen")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    let r = ui.text_edit_singleline(&mut self.rename_text);
                    if self.rename_focus {
                        r.request_focus();
                        self.rename_focus = false;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    if ui.button("Übernehmen").clicked() {
                        submit = true;
                    }
                });
            if submit {
                let t = self.rename_text.trim().to_string();
                if !t.is_empty() {
                    if let Some(z) = self.zone_mut(zid) {
                        z.title = t;
                    }
                    self.persist();
                }
                self.rename_for = None;
                self.rename_focus = false;
                self.rename_text.clear();
            }
            if !open {
                self.rename_for = None;
                self.rename_focus = false;
                self.rename_text.clear();
            }
        }
        if let Some(zid) = self.new_folder_for {
            let mut open = true;
            let mut submit = false;
            egui::Window::new("Neuer Ordner")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label("Name des neuen Ordners in dieser Box:");
                    let r = ui.text_edit_singleline(&mut self.new_folder_name);
                    if self.new_folder_focus {
                        r.request_focus();
                        self.new_folder_focus = false;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    if ui.button("Anlegen").clicked() {
                        submit = true;
                    }
                });
            if submit {
                let name = self.new_folder_name.clone();
                self.create_zone_folder(zid, &name);
                self.new_folder_for = None;
                self.new_folder_focus = false;
                self.new_folder_name.clear();
            }
            if !open {
                self.new_folder_for = None;
                self.new_folder_focus = false;
                self.new_folder_name.clear();
            }
        }
        if let Some((zid, old_path)) = self.rename_item_for.clone() {
            let mut open = true;
            let mut submit = false;
            egui::Window::new("Ordner umbenennen")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label("Neuer Name des Ordners:");
                    let r = ui.text_edit_singleline(&mut self.rename_item_text);
                    if self.rename_item_focus {
                        r.request_focus();
                        self.rename_item_focus = false;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    if !self.rename_item_error.is_empty() {
                        ui.label(
                            egui::RichText::new(&self.rename_item_error)
                                .size(10.5)
                                .color(Color32::from_rgb(240, 130, 130)),
                        );
                    }
                    if ui.button("Übernehmen").clicked() {
                        submit = true;
                    }
                });
            if submit {
                let name = self.rename_item_text.clone();
                match self.rename_zone_item(zid, &old_path, &name) {
                    Ok(()) => {
                        self.rename_item_for = None;
                        self.rename_item_focus = false;
                        self.rename_item_error.clear();
                        self.rename_item_text.clear();
                    }
                    Err(err) => {
                        self.rename_item_error = err;
                        self.rename_item_focus = true;
                    }
                }
            }
            if !open {
                self.rename_item_for = None;
                self.rename_item_focus = false;
                self.rename_item_error.clear();
                self.rename_item_text.clear();
            }
        }
    }

    // -----------------------------------------------------------------------
    // Neue Einstellungsoberfläche (an die Original-Screenshots angelehnt)
    // -----------------------------------------------------------------------

    fn apply_style(&self, ctx: &egui::Context) {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = PANEL_BG;
        visuals.window_fill = CARD_BG;
        visuals.extreme_bg_color = Color32::from_rgb(14, 14, 23);
        visuals.faint_bg_color = Color32::from_rgb(28, 28, 44);
        visuals.widgets.noninteractive.bg_fill = CARD_BG;
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(38, 38, 58);
        visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(38, 38, 58);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(52, 52, 78);
        visuals.widgets.active.bg_fill = PURPLE;
        visuals.selection.bg_fill = PURPLE;
        visuals.override_text_color = Some(TEXT);
        ctx.set_visuals(visuals);
        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(10.0, 9.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        ctx.set_style(style);
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        // Responsiv: Bei schmalen Fenstern bleibt eine kompakte Icon-Leiste,
        // damit dem Inhalt genug Platz bleibt. Bei niedrigen Fenstern scrollt
        // die Navigation über einem festen Fußbereich, statt Einträge
        // abzuschneiden.
        let screen = ctx.screen_rect();
        let compact = screen.width() < 780.0;
        let short = screen.height() < 560.0;
        let width = if compact { 68.0 } else { 104.0 };
        let footer_h = if compact {
            60.0
        } else if short {
            92.0
        } else {
            112.0
        };
        // Seitenwechsel von außen (Befehlspalette) einmalig sichtbar scrollen.
        let page_changed = self.nav_page != Some(self.page);
        self.nav_page = Some(self.page);
        egui::SidePanel::left("navigation")
            .exact_width(width)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(20, 20, 33))
                    .inner_margin(egui::Margin::symmetric(0.0, 10.0)),
            )
            .show(ctx, |ui| {
                // Fußbereich am unteren Rand reservieren und die Navigation
                // in den verbleibenden Bereich legen. Bewusst mit expliziten
                // Recten: eine verschachtelte Bottom-Panel würde bei der
                // Top-Down-Anordnung die Höhe nicht verkleinern, sodass die
                // Scrollarea den Fußbereich überdecken könnte.
                let full = ui.available_rect_before_wrap();
                let footer_top = (full.bottom() - footer_h).max(full.top());
                let footer_rect = Rect::from_min_max(
                    egui::pos2(full.left(), footer_top),
                    full.max,
                );
                let nav_rect = Rect::from_min_max(
                    full.min,
                    egui::pos2(full.right(), footer_rect.top()),
                );
                ui.allocate_ui_at_rect(nav_rect, |ui| {
                    // Schmale, dauerhaft sichtbare Leiste: egui blendet
                    // Scrollbars sonst erst beim Überfahren ein, sodass bei
                    // kurzen Fenstern nicht erkennbar wäre, dass weitere
                    // Seiten darunter liegen.
                    {
                        let scroll = &mut ui.style_mut().spacing.scroll;
                        scroll.floating = false;
                        scroll.bar_inner_margin = 2.0;
                        scroll.bar_width = 4.0;
                        scroll.foreground_color = false;
                    }
                    ui.visuals_mut().widgets.inactive.bg_fill = Color32::from_rgb(92, 92, 124);
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for page in Page::ALL {
                                self.nav_item(
                                    ui,
                                    page,
                                    compact,
                                    page_changed && page == self.page,
                                );
                            }
                        });
                });
                ui.allocate_ui_at_rect(footer_rect, |ui| {
                    egui::Frame::none()
                        .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                        .show(ui, |ui| {
                            ui.with_layout(
                                egui::Layout::top_down(egui::Align::Center),
                                |ui| {
                                    if !compact {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(ellipsize(&self.status, 18))
                                                    .size(8.5)
                                                    .color(TEXT_DIM),
                                            )
                                            .truncate(true),
                                        );
                                    }
                                    ui.label(
                                        egui::RichText::new(if compact {
                                            env!("CARGO_PKG_VERSION")
                                        } else {
                                            concat!("EasyDesk ", env!("CARGO_PKG_VERSION"))
                                        })
                                        .size(9.5)
                                        .color(TEXT_DIM),
                                    );
                                    if !compact && !short {
                                        ui.label(
                                            egui::RichText::new("lokal \u{00B7} werbefrei")
                                                .size(9.5)
                                                .color(TEXT_DIM),
                                        );
                                    }
                                    ui.add_space(4.0);
                                    let exit_label = if compact { "Aus" } else { "Beenden" };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(exit_label).size(11.0),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text(
                                            "Beendet EasyDesk und legt alle Box-Symbole zurück auf den Desktop.",
                                        )
                                        .clicked()
                                    {
                                        if self.drive_move_busy {
                                            self.status =
                                                "Duplikat-Aktion läuft noch. Bitte abwarten oder abbrechen."
                                                    .to_string();
                                        } else {
                                            tray::remove();
                                            self.restore_items_on_exit();
                                            self.allow_exit = true;
                                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                        }
                                    }
                                },
                            );
                        });
                });
            });
    }

    fn nav_item(&mut self, ui: &mut egui::Ui, page: Page, compact: bool, scroll_to: bool) {
        let height = if compact { 56.0 } else { 70.0 };
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::click());
        if scroll_to {
            // Nur nach einem Wechsel von außen: beim Klicken ist der
            // Eintrag bereits sichtbar, und manuelles Scrollen bleibt frei.
            ui.scroll_to_rect(rect, None);
        }
        let active = self.page == page;
        let painter = ui.painter();
        let inset = if compact { 4.0 } else { 6.0 };
        if resp.hovered() && !active {
            painter.rect_filled(
                rect.shrink2(egui::vec2(inset, 3.0)),
                Rounding::same(9.0),
                Color32::from_rgb(30, 30, 48),
            );
        }
        if active {
            painter.rect_filled(
                rect.shrink2(egui::vec2(inset, 3.0)),
                Rounding::same(9.0),
                PURPLE,
            );
        }
        let color = if active { Color32::WHITE } else { TEXT_DIM };
        let icon_y = if compact {
            rect.center().y
        } else {
            rect.top() + 24.0
        };
        nav_icon(painter, egui::pos2(rect.center().x, icon_y), page, color);
        if !compact {
            painter.text(
                egui::pos2(rect.center().x, rect.bottom() - 15.0),
                Align2::CENTER_CENTER,
                page.label(),
                FontId::proportional(10.0),
                color,
            );
        }
        // Tooltip hält den Seitennamen auch dann erreichbar, wenn die
        // Leiste kompakt nur Icons zeigt.
        let resp = if compact {
            resp.on_hover_text(page.label())
        } else {
            resp
        };
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                active,
                page.label(),
            )
        });
        if resp.clicked() {
            self.page = page;
            self.tab = Tab::Box;
        }
    }

    fn tab_bar(&mut self, ctx: &egui::Context) {
        if self.page != Page::Boxes {
            return;
        }
        egui::TopBottomPanel::top("tabs")
            .min_height(46.0)
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(26, 26, 42))
                    .inner_margin(egui::Margin::symmetric(16.0, 4.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for tab in Tab::ALL {
                        let selected = self.tab == tab;
                        let text = egui::RichText::new(tab.label())
                            .size(13.5)
                            .color(if selected { TEXT } else { TEXT_DIM });
                        let resp = ui.add(
                            egui::Button::new(text)
                                .frame(false)
                                .min_size(egui::vec2(0.0, 38.0)),
                        );
                        if resp.clicked() {
                            self.tab = tab;
                        }
                        if selected {
                            let r = resp.rect;
                            ui.painter().rect_filled(
                                Rect::from_min_max(
                                    egui::pos2(r.left() + 2.0, r.bottom() - 2.0),
                                    egui::pos2(r.right() - 2.0, r.bottom()),
                                ),
                                Rounding::same(0.0),
                                PURPLE_LIGHT,
                            );
                        }
                    }
                    let edit_resp = ui.add(
                        egui::Button::new(
                            egui::RichText::new("Desktop bearbeiten").size(12.0),
                        )
                        .fill(PURPLE)
                        .rounding(Rounding::same(6.0)),
                    );
                    if edit_resp.clicked() {
                        self.desktop_mode = true;
                    }
                    let cmd_resp = ui.add(
                        egui::Button::new(
                            egui::RichText::new("Befehl (Strg+K)").size(12.0),
                        )
                        .fill(Color32::from_rgb(45, 45, 65))
                        .rounding(Rounding::same(6.0)),
                    );
                    if cmd_resp.clicked() {
                        self.command_open = true;
                        self.command_focus = true;
                        self.command_text.clear();
                        self.command_status.clear();
                        self.command_preview = None;
                    }
                    // Restbreite der aktuellen Zeile aus der letzten Knopfkante
                    // bestimmen. `available_width` liefert im Umbruch-Layout
                    // immer die volle Zeilenbreite und würde das Suchfeld am
                    // rechten Rand abschneiden.
                    let clear_reserve = if self.search.is_empty() { 0.0 } else { 26.0 };
                    let remaining = (ui.max_rect().right()
                        - cmd_resp.rect.right()
                        - ui.spacing().item_spacing.x)
                        .max(0.0);
                    let search_w = if remaining >= 190.0 + clear_reserve {
                        (remaining - clear_reserve).min(230.0)
                    } else {
                        ui.end_row();
                        (ui.available_width() - clear_reserve).max(120.0)
                    };
                    let search_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Symbole durchsuchen (ALT+F)")
                            .desired_width(search_w),
                    );
                    if self.search_focus {
                        search_resp.request_focus();
                        self.search_focus = false;
                    }
                    if !self.search.is_empty() && ui.small_button("x").clicked() {
                        self.search.clear();
                    }
                });
            });
    }

    fn content(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()

            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                paint_gradient(ui.painter(), ui.max_rect());
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(18.0);
                        // Responsiv: die Inhaltsbreite folgt dem Fenster. Bei
                        // schmalen Fenstern wird nicht mehr abgeschnitten.
                        let avail = ui.available_width();
                        let width = (avail - 32.0).clamp(280.0, 840.0);
                        let left = ((avail - width) / 2.0).max(0.0);
                        ui.horizontal(|ui| {
                            ui.add_space(left);
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                ui.set_max_width(width);
                                self.page_content(ui);
                            });
                        });
                        ui.add_space(36.0);
                    });
            });
    }

    fn page_content(&mut self, ui: &mut egui::Ui) {
        if self.page != Page::Updates {
            if let Some(info) = &self.update_info {
                let version = info.version.clone();
                let mut open = false;
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "Update v{version} verfügbar."
                            ))
                            .size(11.5)
                            .strong()
                            .color(PURPLE_LIGHT),
                        );
                        ui.label(
                            egui::RichText::new(
                                "SHA256-geprüfte Installation über die Update-Seite.",
                            )
                            .size(9.5)
                            .color(TEXT_DIM),
                        );
                        if ui.small_button("Details").clicked() {
                            open = true;
                        }
                    });
                });
                ui.add_space(8.0);
                if open {
                    self.page = Page::Updates;
                    self.tab = Tab::Box;
                }
            }
        }
        if self.page == Page::Documents {
            self.documents_page(ui);
            return;
        }
        if !self.search.trim().is_empty() {
            self.search_page(ui);
            return;
        }
        if self.page == Page::Cleanup {
            self.cleanup_page(ui);
            return;
        }
        if self.page == Page::Ai {
            self.ai_page(ui);
            return;
        }
        if self.page == Page::Wallpapers {
            self.wallpaper_page(ui);
            return;
        }
        if self.page == Page::Personalization {
            self.personalization_page(ui);
            return;
        }
        if self.page == Page::Widgets {
            self.widgets_page(ui);
            return;
        }
        if self.page == Page::Updates {
            self.updates_page(ui);
            return;
        }
        if self.page != Page::Boxes {
            return;
        }
        match self.tab {
            Tab::Box => self.box_tab(ui),
            Tab::Folders => self.folders_tab(ui),
            Tab::Appearance => self.appearance_tab(ui),
            Tab::Organization => self.organization_tab(ui),
            Tab::QuickActions => self.quick_actions_tab(ui),
            Tab::Layout => self.layout_tab(ui),
        }
    }

    fn search_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (value, label) in [(0u8, "Alle"), (1, "Boxen"), (2, "Desktop")] {
                if ui
                    .selectable_label(self.search_scope == value, label)
                    .clicked()
                {
                    self.search_scope = value;
                }
            }
            egui::ComboBox::from_id_source("search-category")
                .width(150.0)
                .selected_text(if self.search_filter.is_empty() {
                    "Alle Kategorien".to_string()
                } else {
                    self.search_filter.clone()
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.search_filter,
                        String::new(),
                        "Alle Kategorien",
                    );
                    for c in [
                        "Anwendungen",
                        "Programme",
                        "Dokumente",
                        "Bilder",
                        "Videos",
                        "Musik",
                        "Archive",
                        "Weblinks",
                        "Ordner",
                        "Sonstiges",
                    ] {
                        ui.selectable_value(
                            &mut self.search_filter,
                            c.to_string(),
                            c,
                        );
                    }
                });
            ui.checkbox(&mut self.search_content, "Auch Dateiinhalte");
        });
        ui.add_space(6.0);

        let query = self.search.trim().to_string();
        let needle = query.to_lowercase();
        let mut results: Vec<(u64, String, String, String)> = Vec::new();
        if self.search_scope != 2 {
            for z in &self.ws.zones {
                for it in &z.items {
                    if !self.search_filter.is_empty()
                        && category_for(it) != self.search_filter
                    {
                        continue;
                    }
                    let name_match = it.name.to_lowercase().contains(&needle)
                        || it.path.to_lowercase().contains(&needle);
                    if name_match
                        || (self.search_content
                            && file_contains_text(&it.path, &needle))
                    {
                        results.push((
                            z.id,
                            it.name.clone(),
                            z.title.clone(),
                            it.path.clone(),
                        ));
                    }
                }
            }
        }
        // Nicht zugeordnete Desktop-Symbole mit durchsuchen. 0 = Desktop.
        if self.search_scope != 1 {
            for it in &self.desk_icons {
                if !self.search_filter.is_empty()
                    && category_for(it) != self.search_filter
                {
                    continue;
                }
                let name_match = it.name.to_lowercase().contains(&needle)
                    || it.path.to_lowercase().contains(&needle);
                if name_match
                    || (self.search_content
                        && file_contains_text(&it.path, &needle))
                {
                    results.push((
                        0,
                        it.name.clone(),
                        "Desktop".to_string(),
                        it.path.clone(),
                    ));
                }
            }
        }
        section_title(ui, &format!("Suchergebnisse für \u{201E}{query}\u{201C}"));
        ui.label(
            egui::RichText::new(format!("{} Treffer", results.len()))
                .size(12.0)
                .color(TEXT_DIM),
        );
        ui.add_space(8.0);

        let mut open_path_now: Option<String> = None;
        let mut show_box: Option<u64> = None;
        card(ui, |ui| {
            if results.is_empty() {
                ui.label(
                    egui::RichText::new("Kein Symbol gefunden.")
                        .size(12.0)
                        .color(TEXT_DIM),
                );
                return;
            }
            for (zid, name, zone_title, path) in results.iter().take(100) {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(name).size(13.0).color(TEXT));
                        ui.label(
                            egui::RichText::new(ellipsize(path, 72))
                                .size(9.5)
                                .color(TEXT_DIM),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Öffnen").clicked() {
                            open_path_now = Some(path.clone());
                        }
                        if *zid != 0 && ui.small_button("Box zeigen").clicked() {
                            show_box = Some(*zid);
                        }
                        ui.label(
                            egui::RichText::new(zone_title)
                                .size(10.0)
                                .color(TEXT_DIM),
                        );
                    });
                });
                ui.separator();
            }
            if results.len() > 100 {
                ui.label(
                    egui::RichText::new("Nur die ersten 100 Treffer werden angezeigt.")
                        .size(10.0)
                        .color(TEXT_DIM),
                );
            }
        });

        if let Some(p) = open_path_now {
            if open_path(&p) {
                self.status = format!("Geöffnet: {p}");
            }
        }
        if let Some(zid) = show_box {
            self.sel_zone = Some(zid);
            self.page = Page::Boxes;
            self.tab = Tab::Box;
            self.search.clear();
        }
    }

    fn documents_page(&mut self, ui: &mut egui::Ui) {
        self.poll_documents();
        section_title(ui, "Dokumente finden");
        ui.label(
            egui::RichText::new(
                "Durchsucht Dokumente, Desktop und Downloads lokal. \
                 Eigene Ordner (z. B. OneDrive) lassen sich unten eintragen. \
                 Die KI bekommt nur deine Suchanfrage, niemals Dateinamen oder Dateiinhalte.",
            )
            .size(12.5)
            .color(TEXT_DIM),
        );
        ui.add_space(8.0);

        let mut changed = false;
        let mut do_search = false;
        let mut do_ai = false;
        let mut cancel = false;
        let mut do_ocr_download = false;
        let ai_ready = self.ws.settings.ai_enabled
            && !self.ws.settings.ai_model.to_lowercase().contains("cloud");
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let width = ui.available_width().min(430.0).max(180.0);
                let response = ui.add_sized(
                    [width, 26.0],
                    egui::TextEdit::singleline(&mut self.doc_query)
                        .hint_text("z. B. Steuer 2025, Rechnung Strom, Vertrag ..."),
                );
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    do_search = true;
                }
                if ui
                    .add_enabled(!self.doc_busy, egui::Button::new("Suchen").fill(PURPLE))
                    .clicked()
                {
                    do_search = true;
                }
                if self.doc_busy && ui.button("Stopp").clicked() {
                    cancel = true;
                }
                if ui
                    .add_enabled(
                        ai_ready && !self.doc_ai_busy && !self.doc_busy,
                        egui::Button::new("KI-Suche"),
                    )
                    .on_hover_text(
                        "Lokale KI leitet aus der Anfrage Suchbegriffe und Dateitypen ab. \
                         Sie liest keine Dateien und bekommt keine Dateinamen.",
                    )
                    .clicked()
                {
                    do_ai = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("Beispiele:")
                        .size(10.0)
                        .color(TEXT_DIM),
                );
                for example in [
                    "Unterlagen zur Steuer 2025",
                    "Rechnung Strom",
                    "Vertrag Muster",
                ] {
                    if ui.small_button(example).clicked() {
                        self.doc_query = example.to_string();
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                changed |= ui
                    .checkbox(&mut self.ws.settings.doc_content, "Dateiinhalte durchsuchen")
                    .changed();
                changed |= ui
                    .checkbox(&mut self.ws.settings.doc_all_files, "Alle Dateitypen")
                    .changed();
                ui.label("Dateitypen:");
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.ws.settings.doc_extensions)
                            .hint_text("leer = PDF, Word, Excel, ...")
                            .desired_width(220.0),
                    )
                    .changed();
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Suchordner:");
                let width = ui.available_width().min(520.0).max(180.0);
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.ws.settings.doc_folders)
                            .hint_text(
                                "leer = Dokumente, Desktop, Downloads; eigene Ordner (z. B. OneDrive) mit ; trennen",
                            )
                            .desired_width(width),
                    )
                    .changed();
                if ui.small_button("Standard").clicked() {
                    self.ws.settings.doc_folders.clear();
                    changed = true;
                }
            });
            let folders = document_folders(&self.ws.settings);
            let folder_text = if folders.is_empty() {
                "Keine Suchordner gefunden. Bitte vorhandene Ordner eintragen.".to_string()
            } else {
                format!(
                    "Durchsucht: {}",
                    folders
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(" \u{00B7} ")
                )
            };
            ui.label(
                egui::RichText::new(ellipsize(&folder_text, 150))
                    .size(10.0)
                    .color(TEXT_DIM),
            );
            if !ai_ready {
                ui.label(
                    egui::RichText::new(
                        "KI-Suche: lokale KI unter KI aktivieren und ein lokales Modell wählen; \
                         Cloud-Tags werden abgelehnt.",
                    )
                    .size(10.0)
                    .color(TEXT_DIM),
                );
            }
            if !self.doc_ai_status.is_empty() {
                ui.label(
                    egui::RichText::new(&self.doc_ai_status)
                        .size(10.5)
                        .color(TEXT_DIM),
                );
            }
            if !self.doc_status.is_empty() {
                ui.label(
                    egui::RichText::new(&self.doc_status)
                        .size(11.0)
                        .color(TEXT),
                );
            }
        });

        ui.add_space(8.0);
        let ocr_ready = ocr_models_ready();
        card(ui, |ui| {
            ui.label(
                egui::RichText::new("OCR für Bild-Scans (optional)")
                    .size(13.0)
                    .strong()
                    .color(TEXT),
            );
            ui.horizontal_wrapped(|ui| {
                changed |= ui
                    .checkbox(
                        &mut self.ws.settings.ocr_enabled,
                        "OCRia-nano-1 verwenden",
                    )
                    .changed();
                if !ocr_ready
                    && ui
                        .add_enabled(
                            !self.ocr_busy,
                            egui::Button::new("OCR-Modelle laden"),
                        )
                        .clicked()
                {
                    do_ocr_download = true;
                }
                let status = if self.ocr_busy {
                    "Modelle werden geladen ...".to_string()
                } else if ocr_ready {
                    "OCR bereit (lokal).".to_string()
                } else {
                    "Modelle fehlen (ca. 60-75 MB).".to_string()
                };
                ui.label(
                    egui::RichText::new(status)
                        .size(10.5)
                        .color(TEXT_DIM),
                );
            });
            ui.label(
                egui::RichText::new(
                    "Nur mit aktivierter OCR werden Bild-Scans und PDFs ohne Textlayer \
                     inhaltlich gelesen. Der einmalige Download kommt von HuggingFace/Microsoft; \
                     danach läuft die OCR lokal. Modell-Lizenz: OCRia-nano-1 (LlamaIndex).",
                )
                .size(10.0)
                .color(TEXT_DIM),
            );
            if !self.ocr_status.is_empty() {
                ui.label(
                    egui::RichText::new(&self.ocr_status)
                        .size(10.5)
                        .color(TEXT_DIM),
                );
            }
        });

        if changed {
            self.persist();
        }
        if cancel {
            cancel_document_search();
            self.doc_status = "Suche wird abgebrochen ...".to_string();
        }
        if do_search {
            self.start_documents_search_ui();
        }
        if do_ai {
            self.start_documents_ai();
        }
        if do_ocr_download {
            match start_ocr_model_download() {
                Ok(()) => {
                    self.ocr_status = "OCR-Modelle werden geladen ...".to_string();
                }
                Err(e) => self.ocr_status = e,
            }
        }

        ui.add_space(10.0);
        let mut open_now: Option<String> = None;
        let mut reveal_now: Option<String> = None;
        if self.doc_results.is_empty() {
            ui.label(
                egui::RichText::new(
                    "Noch keine Treffer. Suchbegriff eingeben und Suchen drücken.",
                )
                .size(12.0)
                .color(TEXT_DIM),
            );
        } else {
            section_title(ui, &format!("Treffer ({})", self.doc_results.len()));
            card(ui, |ui| {
                for hit in &self.doc_results {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new(&hit.name)
                                        .size(13.0)
                                        .strong()
                                        .color(TEXT),
                                );
                                ui.label(
                                    egui::RichText::new(hit.kind.label())
                                        .size(9.5)
                                        .color(PURPLE),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} \u{00B7} {}",
                                        human_size(hit.size),
                                        age_label(hit.modified)
                                    ))
                                    .size(9.5)
                                    .color(TEXT_DIM),
                                );
                            });
                            ui.label(
                                egui::RichText::new(ellipsize(&hit.path, 110))
                                    .size(9.5)
                                    .color(TEXT_DIM),
                            );
                            if !hit.snippet.is_empty() {
                                ui.label(
                                    egui::RichText::new(&hit.snippet)
                                        .size(10.0)
                                        .italics()
                                        .color(TEXT_DIM),
                                );
                            }
                        });
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui.small_button("Öffnen").clicked() {
                                    open_now = Some(hit.path.clone());
                                }
                                if ui.small_button("Im Explorer").clicked() {
                                    reveal_now = Some(hit.path.clone());
                                }
                            },
                        );
                    });
                    ui.separator();
                }
            });
        }
        if let Some(path) = open_now {
            if open_path(&path) {
                self.status = format!("Geöffnet: {path}");
            }
        }
        if let Some(path) = reveal_now {
            reveal_in_explorer(&path);
            self.status = format!("Im Explorer: {path}");
        }
    }

    fn start_documents_search_ui(&mut self) {
        let query = self.doc_query.trim().to_string();
        if query.is_empty() {
            self.doc_status = "Bitte einen Suchbegriff eingeben.".to_string();
            return;
        }
        match start_document_search(&query, &self.ws.settings) {
            Ok(()) => {
                self.doc_results.clear();
                self.doc_status = format!("Suche nach \u{201E}{query}\u{201C} läuft ...");
                self.doc_busy = true;
            }
            Err(e) => self.doc_status = e,
        }
    }

    fn start_documents_ai(&mut self) {
        let query = self.doc_query.trim().to_string();
        if query.is_empty() {
            self.doc_ai_status = "Bitte zuerst eine Suchanfrage eingeben.".to_string();
            return;
        }
        if !self.ws.settings.ai_enabled {
            self.doc_ai_status =
                "Die lokale KI ist aus. Unter KI aktivieren oder normal suchen.".to_string();
            return;
        }
        if self.ws.settings.ai_model.to_lowercase().contains("cloud") {
            self.doc_ai_status =
                "Cloud-Modelle sind nicht erlaubt. Unter KI ein lokales Modell wählen."
                    .to_string();
            return;
        }
        start_doc_ai_request(&query, &self.ws);
        self.doc_ai_busy = true;
        self.doc_ai_status =
            "Lokale KI liest nur die Suchanfrage und leitet Suchbegriffe ab ...".to_string();
    }

    fn poll_documents(&mut self) {
        self.doc_busy = DOC_SEARCH_BUSY.load(Ordering::Relaxed);
        self.doc_ai_busy = DOC_AI_BUSY.load(Ordering::Relaxed);
        self.ocr_busy = DOC_OCR_BUSY.load(Ordering::Relaxed);
        if let Some(result) = take_ocr_download_result() {
            self.ocr_busy = false;
            match result {
                Ok(()) => {
                    self.ocr_status =
                        "OCR-Modelle installiert. OCRia-nano-1 ist lokal bereit.".to_string();
                }
                Err(e) => {
                    self.ocr_status = format!("OCR-Modelle konnten nicht geladen werden: {e}");
                }
            }
        }
        if let Some(result) = take_document_search_result() {
            self.doc_busy = false;
            self.doc_results = result.hits;
            let mut status = format!(
                "{} Treffer aus {} Dateien in {:.1} s.",
                self.doc_results.len(),
                result.scanned,
                result.elapsed_ms as f64 / 1000.0
            );
            if let Some(note) = result.note {
                status.push(' ');
                status.push_str(&note);
            }
            self.doc_status = status;
        }
        if let Some(result) = take_doc_ai_result() {
            self.doc_ai_busy = false;
            match result {
                Ok(q) => {
                    self.doc_query = q.query.clone();
                    self.ws.settings.doc_extensions = q.extensions.join(", ");
                    self.ws.settings.doc_content = q.content;
                    self.persist();
                    self.doc_ai_status = format!(
                        "KI-Suche: \u{201E}{}\u{201C}, Inhalte {}.",
                        q.query,
                        if q.content { "an" } else { "aus" }
                    );
                    self.start_documents_search_ui();
                }
                Err(e) => {
                    self.doc_ai_status = format!("KI-Suche nicht möglich: {e}");
                }
            }
        }
    }

    fn poll_drive_jobs(&mut self) {
        if DRIVE_SCAN_BUSY.load(Ordering::Relaxed) {
            self.drive_busy = true;
            if let Ok(g) = DRIVE_SCAN_PROGRESS.lock() {
                self.drive_progress = g.clone();
            }
        } else {
            if self.drive_busy {
                self.drive_busy = false;
                self.drive_progress = None;
            }
            if let Ok(mut g) = DRIVE_SCAN_RESULT.lock() {
                if let Some(result) = g.take() {
                    match result {
                        Ok(report) => {
                            self.drive_error.clear();
                            self.drive_progress = None;
                            self.drive_move_result = None;
                            self.drive_restore_result = None;
                            self.drive_visible_groups = 10;
                            self.drive_confirm = None;
                            let duplicates: usize = report
                                .groups
                                .iter()
                                .map(|g| g.files.len().saturating_sub(1))
                                .sum();
                            let reclaim: u64 = report
                                .groups
                                .iter()
                                .map(|g| {
                                    g.size.saturating_mul(
                                        g.files.len().saturating_sub(1) as u64,
                                    )
                                })
                                .sum();
                            self.status = if report.groups.is_empty() {
                                format!(
                                    "Laufwerkssuche: {} Dateien geprüft, keine Duplikate.",
                                    report.scanned
                                )
                            } else {
                                format!(
                                    "Laufwerkssuche: {} Gruppen, {} doppelte Dateien, {} möglich.",
                                    report.groups.len(),
                                    duplicates,
                                    human_size(reclaim)
                                )
                            };
                            self.drive_report = Some(report);
                        }
                        Err(e) => {
                            self.drive_error = e.clone();
                            self.status = format!("Laufwerkssuche fehlgeschlagen: {e}");
                        }
                    }
                }
            }
        }

        if DRIVE_MOVE_BUSY.load(Ordering::Relaxed) {
            self.drive_move_busy = true;
            if let Ok(g) = DRIVE_MOVE_PROGRESS.lock() {
                self.drive_move_progress = g.clone();
            }
        } else {
            if self.drive_move_busy {
                self.drive_move_busy = false;
                self.drive_move_progress = None;
            }
            if let Ok(mut g) = DRIVE_MOVE_RESULT.lock() {
                if let Some(result) = g.take() {
                    match result {
                        Ok(report) => {
                            let done: HashSet<String> =
                                report.done_paths.iter().cloned().collect();
                            if let Some(rd) = self.drive_report.as_mut() {
                                for group in &mut rd.groups {
                                    let kept_path =
                                        group.files.get(group.keep).map(|f| f.path.clone());
                                    group.files.retain(|f| !done.contains(&f.path));
                                    group.keep = kept_path
                                        .and_then(|p| {
                                            group.files.iter().position(|f| f.path == p)
                                        })
                                        .unwrap_or(0);
                                    if group.keep >= group.files.len() {
                                        group.keep = 0;
                                    }
                                }
                                rd.groups.retain(|g| g.files.len() > 1);
                            }
                            let cancelled = if report.cancelled {
                                " (abgebrochen)"
                            } else {
                                ""
                            };
                            self.status = match report.mode {
                                DriveDupAction::Collect => format!(
                                    "{} Duplikate nach {} verschoben, {} übersprungen, {} Fehler{}.",
                                    report.moved, report.target, report.skipped, report.errors,
                                    cancelled
                                ),
                                DriveDupAction::Recycle => format!(
                                    "{} Duplikate in den Papierkorb, {} übersprungen, {} Fehler{}.",
                                    report.moved, report.skipped, report.errors, cancelled
                                ),
                            };
                            if !report.backup_dir.is_empty() {
                                self.ws.settings.drive_dup_last_backup =
                                    report.backup_dir.clone();
                                self.persist();
                            }
                            self.drive_restore_result = None;
                            if !report.done_paths.is_empty() {
                                // Desktop-Modell und Explorer sofort aktualisieren,
                                // falls Duplikate auf dem Desktop lagen.
                                self.refresh_desk_icons();
                                let mut dirs: HashSet<PathBuf> = HashSet::new();
                                for p in &report.done_paths {
                                    if let Some(parent) = Path::new(p).parent() {
                                        dirs.insert(parent.to_path_buf());
                                    }
                                }
                                for dir in dirs.iter().take(50) {
                                    shell_refresh_dir(dir);
                                }
                            }
                            self.drive_move_result = Some(report);
                            self.drive_move_progress = None;
                            self.drive_error.clear();
                        }
                        Err(e) => {
                            self.drive_error = e.clone();
                            self.drive_move_progress = None;
                            self.status = format!("Duplikat-Aktion fehlgeschlagen: {e}");
                        }
                    }
                }
            }
        }

        if DRIVE_RESTORE_BUSY.load(Ordering::Relaxed) {
            self.drive_restore_busy = true;
            if let Ok(g) = DRIVE_RESTORE_PROGRESS.lock() {
                self.drive_restore_progress = g.clone();
            }
        } else {
            if self.drive_restore_busy {
                self.drive_restore_busy = false;
                self.drive_restore_progress = None;
            }
            if let Ok(mut g) = DRIVE_RESTORE_RESULT.lock() {
                if let Some(result) = g.take() {
                    self.drive_restore_progress = None;
                    match result {
                        Ok(report) => {
                            self.status = format!(
                                "Sicherung: {} Dateien wiederhergestellt, {} übersprungen, {} Fehler{}.",
                                report.restored,
                                report.skipped,
                                report.errors,
                                if report.cancelled { " (abgebrochen)" } else { "" }
                            );
                            self.drive_restore_result = Some(report);
                            self.drive_error.clear();
                        }
                        Err(e) => {
                            self.drive_error = e.clone();
                            self.status = format!("Wiederherstellung fehlgeschlagen: {e}");
                        }
                    }
                }
            }
        }
    }

    fn poll_update_jobs(&mut self) {
        if UPDATE_CHECK_BUSY.load(Ordering::Relaxed) {
            self.update_busy = true;
        } else {
            self.update_busy = false;
            if let Ok(mut g) = UPDATE_CHECK_RESULT.lock() {
                if let Some(result) = g.take() {
                    self.ws.settings.update_last_check = now_secs();
                    self.persist();
                    match result {
                        Ok(Some(info)) => {
                            self.update_status = format!(
                                "Version {} ist verfügbar (installiert: {}).",
                                info.version,
                                env!("CARGO_PKG_VERSION")
                            );
                            self.status = format!("Update {} verfügbar", info.version);
                            self.update_info = Some(info);
                            self.update_ready = None;
                            self.update_error.clear();
                        }
                        Ok(None) => {
                            self.update_info = None;
                            self.update_ready = None;
                            self.update_status = format!(
                                "EasyDesk {} ist aktuell.",
                                env!("CARGO_PKG_VERSION")
                            );
                            self.update_error.clear();
                        }
                        Err(e) => {
                            self.update_error = e.clone();
                            self.update_status = format!("Update-Prüfung: {e}");
                        }
                    }
                }
            }
        }

        if UPDATE_DOWNLOAD_BUSY.load(Ordering::Relaxed) {
            self.update_download_busy = true;
            if let Ok(g) = UPDATE_DOWNLOAD_PROGRESS.lock() {
                self.update_download_progress = *g;
            }
        } else {
            self.update_download_busy = false;
            if let Ok(mut g) = UPDATE_DOWNLOAD_RESULT.lock() {
                if let Some(result) = g.take() {
                    match result {
                        Ok(ready) => {
                            self.update_status = format!(
                                "Update {} heruntergeladen und per SHA256 geprüft.",
                                ready.version
                            );
                            self.update_ready = Some(ready);
                            self.update_error.clear();
                        }
                        Err(e) => {
                            self.update_error = e.clone();
                            self.update_status = format!("Update-Download: {e}");
                        }
                    }
                }
            }
        }

        // Auch bei lange laufender App einmal täglich prüfen.
        if self.shot_path.is_none()
            && self.ws.settings.update_check
            && !self.update_busy
            && !self.update_download_busy
            && now_secs().saturating_sub(self.ws.settings.update_last_check)
                >= UPDATE_CHECK_INTERVAL
        {
            self.update_busy = true;
            self.update_status = "Suche bei GitHub ...".to_string();
            start_update_check();
        }
    }

    fn updates_page(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Updates");
        ui.label(
            egui::RichText::new(
                "EasyDesk prüft die neueste Veröffentlichung im öffentlichen \
                 GitHub-Repository. Übertragen wird nur die Abfrage an \
                 api.github.com; es gibt keine Telemetrie. Vor der Installation \
                 wird die EXE per SHA256 geprüft.",
            )
            .size(12.0)
            .color(TEXT_DIM),
        );
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "Installiert: EasyDesk {}",
                    env!("CARGO_PKG_VERSION")
                ))
                .size(13.0)
                .strong()
                .color(TEXT),
            );
            ui.label(
                egui::RichText::new("github.com/mlnc21/EasyDesk")
                    .size(10.5)
                    .color(TEXT_DIM),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Repository öffnen").clicked() {
                    let _ = open_path("https://github.com/mlnc21/EasyDesk");
                }
                if ui.small_button("Release-Seite öffnen").clicked() {
                    let _ = open_path(&format!(
                        "https://github.com/{UPDATE_REPO}/releases"
                    ));
                }
            });
            ui.add_space(4.0);
            let mut auto = self.ws.settings.update_check;
            if ui
                .checkbox(
                    &mut auto,
                    "Beim Start höchstens einmal täglich nach Updates suchen",
                )
                .changed()
            {
                self.ws.settings.update_check = auto;
                self.persist();
            }
            ui.horizontal_wrapped(|ui| {
                let can_check = !self.update_busy && !self.update_download_busy;
                if ui
                    .add_enabled(
                        can_check,
                        egui::Button::new("Jetzt nach Updates suchen"),
                    )
                    .clicked()
                {
                    self.update_busy = true;
                    self.update_error.clear();
                    self.update_status = "Suche bei GitHub ...".to_string();
                    start_update_check();
                }
                if self.update_busy {
                    ui.add(egui::Spinner::new());
                }
            });
            if !self.update_status.is_empty() {
                ui.label(
                    egui::RichText::new(&self.update_status)
                        .size(10.5)
                        .color(TEXT_DIM),
                );
            }
            if !self.update_error.is_empty() {
                ui.label(
                    egui::RichText::new(&self.update_error)
                        .size(10.0)
                        .color(Color32::from_rgb(235, 120, 120)),
                );
            }
        });

        if let Some(info) = self.update_info.clone() {
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Version {} ist verfügbar",
                        info.version
                    ))
                    .size(13.0)
                    .strong()
                    .color(PURPLE_LIGHT),
                );
                if !info.published_at.is_empty() {
                    ui.label(
                        egui::RichText::new(format!(
                            "Veröffentlicht: {}",
                            info.published_at
                        ))
                        .size(9.5)
                        .color(TEXT_DIM),
                    );
                }
                if !info.notes.trim().is_empty() {
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(180.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(&info.notes)
                                    .size(10.5)
                                    .color(TEXT),
                            );
                        });
                }
                ui.add_space(4.0);
                let info_clone = info.clone();
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Release-Seite").clicked() {
                        let _ = open_path(&info.html_url);
                    }
                    if self.update_ready.is_none() {
                        if ui
                            .add_enabled(
                                !self.update_download_busy && !self.update_busy,
                                egui::Button::new("Update herunterladen"),
                            )
                            .clicked()
                        {
                            self.update_download_busy = true;
                            self.update_download_progress =
                                (0, info.asset_size.max(1));
                            self.update_ready = None;
                            self.update_error.clear();
                            start_update_download(info_clone);
                        }
                    }
                });
                if self.update_download_busy {
                    ui.add_space(4.0);
                    let (done, total) = self.update_download_progress;
                    let fraction = if total > 0 {
                        (done as f32 / total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    ui.add(
                        egui::ProgressBar::new(fraction).text(format!(
                            "Download · {} / {}",
                            human_size(done),
                            human_size(total)
                        )),
                    );
                    if ui.button("Download abbrechen").clicked() {
                        UPDATE_DOWNLOAD_CANCEL.store(true, Ordering::SeqCst);
                        self.update_status = "Download: Abbruch angefordert ...".to_string();
                    }
                }
                if let Some(ready) = self.update_ready.clone() {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "Bereit: {} · SHA256 {}",
                            ready.path.display(),
                            &ready.sha256[..16.min(ready.sha256.len())]
                        ))
                        .size(9.5)
                        .color(TEXT_DIM),
                    );
                    if ui
                        .add_enabled(
                            !self.update_install_confirm,
                            egui::Button::new("Jetzt installieren und neu starten")
                                .fill(PURPLE),
                        )
                        .clicked()
                    {
                        self.update_install_confirm = true;
                    }
                }
            });
        }

        if self.update_install_confirm {
            if let Some(ready) = self.update_ready.clone() {
                ui.add_space(8.0);
                let mut yes = false;
                let mut no = false;
                card(ui, |ui| {
                    ui.label(
                        egui::RichText::new("EasyDesk jetzt aktualisieren?")
                            .size(13.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "EasyDesk wird beendet. Die neue EXE {} ({}) ersetzt \
                             die aktuelle Datei und startet anschließend \
                             automatisch. Bei einem Fehler bleibt die bisherige \
                             Version erhalten.",
                            ready.version, ready.tag
                        ))
                        .size(10.5)
                        .color(TEXT_DIM),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Jetzt aktualisieren").clicked() {
                            yes = true;
                        }
                        if ui.button("Abbrechen").clicked() {
                            no = true;
                        }
                    });
                });
                if yes {
                    self.update_install_confirm = false;
                    match self.install_update(ui.ctx()) {
                        Ok(()) => {}
                        Err(e) => {
                            self.update_error = e.clone();
                            self.update_status = format!("Installation: {e}");
                        }
                    }
                } else if no {
                    self.update_install_confirm = false;
                }
            } else {
                self.update_install_confirm = false;
            }
        }

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(
                egui::RichText::new("Sicherheit")
                    .size(12.0)
                    .strong()
                    .color(TEXT),
            );
            ui.label(
                egui::RichText::new(
                    "Nur HTTPS zu GitHub (mlnc21/EasyDesk). Downloads werden auf \
                     die erwartete Release-URL begrenzt und müssen die \
                     veröffentlichte SHA256 erfüllen. Es werden keine Daten \
                     hochgeladen. Die Release-EXE ist nicht code-signiert; die \
                     Prüfsumme bindet sie an das GitHub-Release.",
                )
                .size(10.0)
                .color(TEXT_DIM),
            );
        });
    }

    fn install_update(&mut self, ctx: &egui::Context) -> Result<(), String> {
        let ready = self
            .update_ready
            .clone()
            .ok_or_else(|| "Kein heruntergeladenes Update.".to_string())?;
        let current = std::env::current_exe()
            .map_err(|e| format!("Aktuelle EXE nicht ermittelbar: {e}"))?;
        std::fs::create_dir_all(update_dir())
            .map_err(|e| format!("Update-Ordner: {e}"))?;
        let updater = update_dir().join(format!("updater-{}.exe", std::process::id()));
        std::fs::copy(&current, &updater)
            .map_err(|e| format!("Updater konnte nicht angelegt werden: {e}"))?;
        std::process::Command::new(&updater)
            .arg("--apply-update")
            .arg(&current)
            .arg(&ready.path)
            .arg(std::process::id().to_string())
            .arg(&ready.sha256)
            .spawn()
            .map_err(|e| format!("Updater konnte nicht gestartet werden: {e}"))?;
        tray::remove();
        self.exit_restore_done = true;
        self.allow_exit = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        Ok(())
    }

    fn ensure_wallpaper_preview(&mut self, ctx: &egui::Context) {
        let path = self.wallpaper_path.trim().to_string();
        if path == self.wallpaper_preview_path {
            return;
        }
        self.wallpaper_preview_path = path.clone();
        self.wallpaper_preview = None;
        self.wallpaper_preview_error.clear();
        if path.is_empty() {
            return;
        }
        match load_wallpaper_preview(&path) {
            Ok(image) => {
                let texture = ctx.load_texture(
                    format!("wallpaper-preview-{path}"),
                    image,
                    egui::TextureOptions::LINEAR,
                );
                self.wallpaper_preview = Some(texture);
            }
            Err(e) => self.wallpaper_preview_error = e,
        }
    }

    fn wallpaper_page(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Hintergrundbilder");
        self.ensure_wallpaper_preview(ui.ctx());
        ui.label(
            egui::RichText::new(
                "Eine lokale Bilddatei als Windows-Hintergrund setzen. \
                 Keine Cloud, keine fremden Wallpaper.",
            )
            .size(12.5)
            .color(TEXT_DIM),
        );
        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(egui::RichText::new("Aktuelles Bild").size(11.0).color(TEXT_DIM));
            if let Some(texture) = &self.wallpaper_preview {
                let max_w = ui.available_width().min(480.0);
                let size = texture.size_vec2();
                let scale = (max_w / size.x.max(1.0)).min(1.0);
                ui.add(egui::Image::new((texture.id(), size * scale)));
            } else if !self.wallpaper_preview_error.is_empty() {
                ui.label(
                    egui::RichText::new(&self.wallpaper_preview_error)
                        .size(10.5)
                        .color(Color32::from_rgb(235, 150, 120)),
                );
            } else if self.wallpaper_path.trim().is_empty() {
                ui.label("Windows-Standard oder noch nicht gesetzt");
            } else {
                ui.label("Keine Vorschau verfügbar.");
            }
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Bildpfad").size(11.0).color(TEXT_DIM));
            ui.add(
                egui::TextEdit::singleline(&mut self.wallpaper_path)
                    .hint_text(r"C:\Users\...\Bild.jpg")
                    .desired_width(480.0),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(
                        egui::Button::new("Als Hintergrund setzen")
                            .fill(PURPLE)
                            .rounding(Rounding::same(6.0)),
                    )
                    .clicked()
                {
                    let p = self.wallpaper_path.trim().to_string();
                    if p.is_empty() {
                        self.status = "Bitte einen Bildpfad angeben".to_string();
                    } else if set_wallpaper(&p) {
                        self.status = format!("Hintergrund gesetzt: {p}");
                    } else {
                        self.status = "Hintergrund konnte nicht gesetzt werden".to_string();
                    }
                }
                if ui
                    .button("Aktuellen Pfad übernehmen")
                    .on_hover_text(
                        "Setzt den Pfad auf das aktuell in Windows gesetzte Hintergrundbild.",
                    )
                    .clicked()
                {
                    self.wallpaper_path = current_wallpaper();
                }
                if ui
                    .button("Im Explorer anzeigen")
                    .on_hover_text("Öffnet den Ordner mit dem ausgewählten Bild")
                    .clicked()
                {
                    let p = self.wallpaper_path.trim();
                    if !p.is_empty() {
                        reveal_in_explorer(p);
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "Unterstützte Formate richten sich nach Windows (JPG, PNG, BMP).",
                )
                .size(10.5)
                .color(TEXT_DIM),
            );
        });
    }

    fn widgets_page(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Widgets");
        ui.label(
            egui::RichText::new(
                "Lokale Desktop-Widgets ohne Konto und ohne Netzwerk. \
                 Wetter, ChatAI und Quick Tools sind nicht enthalten.",
            )
            .size(12.5)
            .color(TEXT_DIM),
        );
        ui.add_space(10.0);
        let mut settings = self.ws.settings.clone();
        let mut changed = false;
        card(ui, |ui| {
            changed |= ui.checkbox(&mut settings.widget_clock, "Uhr").changed();
            if settings.widget_clock {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Datumsformat:")
                            .size(11.0)
                            .color(TEXT_DIM),
                    );
                    for format in ClockDateFormat::ALL {
                        if ui
                            .selectable_value(
                                &mut settings.clock_date_format,
                                format,
                                format.label(),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
            }
            changed |= ui
                .checkbox(&mut settings.widget_notes, "iNotes")
                .changed();
            changed |= ui
                .checkbox(&mut settings.widget_pomodoro, "iPomodoro (Fokus-Timer)")
                .changed();
            changed |= ui
                .checkbox(&mut settings.widget_calendar, "Termin (ICS-Datei)")
                .changed();
            if settings.widget_calendar {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Pfad zur .ics-Datei (z. B. Export aus Outlook/Thunderbird)")
                        .size(11.0)
                        .color(TEXT_DIM),
                );
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut settings.calendar_ics)
                            .desired_width(480.0)
                            .hint_text("C:\\Users\\...\\kalender.ics"),
                    )
                    .changed();
            }
            if settings.widget_notes {
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Notiztext").size(11.0).color(TEXT_DIM));
                changed |= ui
                    .add(
                        egui::TextEdit::multiline(&mut settings.notes_text)
                            .desired_rows(5)
                            .desired_width(480.0)
                            .hint_text("Notiz für das iNotes-Widget"),
                    )
                    .changed();
            }
        });
        if changed {
            self.ws.settings = settings;
            self.persist();
        }
        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(
                egui::RichText::new(
                    "Uhr und iNotes werden rechts oben auf dem Desktop angezeigt. \
                     Der Fokus-Timer startet/pausiert per Klick, Reset per Rechtsklick.",
                )
                .size(11.0)
                .color(TEXT_DIM),
            );
        });
    }

    fn personalization_page(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Personalisierung");
        ui.label(
            egui::RichText::new(
                "Global für alle Boxen: Farben, Symbole und Hintergrund. \
                 Änderungen wirken sofort auf dem Desktop.",
            )
            .size(12.5)
            .color(TEXT_DIM),
        );
        ui.add_space(10.0);

        let mut settings = self.ws.settings.clone();
        let mut changed = false;
        let mut body: Option<u32> = None;
        let mut frame: Option<u32> = None;

        card(ui, |ui| {
            ui.label(egui::RichText::new("Farbe aller Boxen").size(12.0).color(TEXT));
            ui.horizontal_wrapped(|ui| {
                for (name, rgb) in [
                    ("Anthrazit", 0x3A3A3Au32),
                    ("Graphit", 0x2B2B2B),
                    ("Schiefer", 0x33414F),
                    ("Sepia", 0x4A3F35),
                    ("Blau", 0x2E4A6B),
                ] {
                    if ui.button(name).clicked() {
                        body = Some(rgb);
                    }
                }
            });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Rahmenfarbe")
                    .size(12.0)
                    .color(TEXT),
            );
            ui.horizontal_wrapped(|ui| {
                for (i, rgb) in SWATCHES.iter().enumerate() {
                    let color = Color32::from_rgb(
                        (rgb >> 16) as u8,
                        (rgb >> 8) as u8,
                        *rgb as u8,
                    );
                    let (r, resp) =
                        ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::click());
                    ui.painter().rect_filled(r, Rounding::same(5.0), color);
                    let resp = resp.on_hover_text(SWATCH_NAMES[i % SWATCH_NAMES.len()]);
                    if resp.clicked() {
                        frame = Some(*rgb);
                    }
                }
            });
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("Durchsichtigkeit des Box-Körpers")
                    .size(12.0)
                    .color(TEXT),
            );
            if ui
                .add(
                    egui::Slider::new(&mut settings.transparency, 0..=90)
                        .suffix(" %")
                        .text("transparent"),
                )
                .changed()
            {
                changed = true;
            }
            ui.label(
                egui::RichText::new(
                    "Das Hintergrundbild scheint durch den Körper; Symbole und \
                     Beschriftungen bleiben deckend.",
                )
                .size(10.5)
                .color(TEXT_DIM),
            );
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(egui::RichText::new("Symbole und Beschriftung").size(12.0).color(TEXT));
            if ui
                .add(
                    egui::Slider::new(&mut settings.icon, 24.0..=96.0)
                        .suffix(" px")
                        .text("Symbolgröße"),
                )
                .changed()
            {
                changed = true;
            }
            changed |= ui
                .checkbox(&mut settings.labels, "Beschriftungen anzeigen")
                .changed();
            changed |= ui
                .checkbox(&mut settings.show_counts, "Anzahl in der Titelzeile")
                .changed();
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Titel anzeigen").size(11.0).color(TEXT_DIM));
            ui.horizontal_wrapped(|ui| {
                for mode in TitleMode::ALL {
                    if ui
                        .selectable_value(&mut settings.title_mode, mode, mode.label())
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
        });

        if let Some(rgb) = body {
            for z in &mut self.ws.zones {
                z.bg = rgb;
            }
            changed = true;
        }
        if let Some(rgb) = frame {
            for z in &mut self.ws.zones {
                z.frame = rgb;
                if z.frame_width == 0 {
                    z.frame_width = 1;
                }
            }
            changed = true;
        }
        if changed {
            self.ws.settings = settings;
            self.persist();
            desk::set_transparency(self.ws.settings.transparency);
        }

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(
                egui::RichText::new(
                    "Hinweis: Taskleiste, Startmenü und Mauszeiger sind Windows-Systemteile. \
                     EasyDesk verändert sie nicht, sondern nur die eigenen Boxen und Widgets.",
                )
                .size(10.5)
                .color(TEXT_DIM),
            );
        });
    }

    fn box_tab(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Boxen");
        ui.label(
            egui::RichText::new("Desktop-Symbole in frei platzierbaren Boxen organisieren.")
                .size(12.5)
                .color(TEXT_DIM),
        );
        ui.add_space(10.0);

        if desk::itop_running() {
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(
                        "iTop Easy Desktop läuft noch. Bitte die Original-App beenden, \
                         damit EasyDesk seine eigenen Boxen und Symbole anzeigen kann.",
                    )
                    .size(12.0)
                    .color(Color32::from_rgb(240, 190, 120)),
                );
            });
            ui.add_space(8.0);
        }

        if self.ws.zones.is_empty() {
            card(ui, |ui| {
                ui.label(egui::RichText::new("Noch keine Boxen").size(15.0).color(TEXT));
                ui.label(
                    egui::RichText::new(
                        "Es wird nichts automatisch einsortiert. Lies den Desktop ein \
                         oder lege eine leere Box an.",
                    )
                    .size(11.5)
                    .color(TEXT_DIM),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new("Desktop einlesen")
                                .fill(PURPLE)
                                .rounding(Rounding::same(6.0)),
                        )
                        .clicked()
                    {
                        let n = self.import_desktop();
                        self.status = format!("{n} Desktop-Symbole übernommen");
                    }
                    if ui.button("Leere Box anlegen").clicked() {
                        self.create_dialog = true;
                        self.new_box_name = "Neue Box".to_string();
                        self.new_box_color = 0;
                        self.new_box_transparency = self.ws.settings.transparency;
                    }
                });
            });
            ui.add_space(10.0);
        }

        let mut enabled = self.ws.settings.boxes_enabled;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Boxen aktivieren").size(14.0).color(TEXT));
                    ui.label(
                        egui::RichText::new("Symbole auf dem Desktop in Boxen anzeigen.")
                            .size(11.5)
                            .color(TEXT_DIM),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    toggle(ui, &mut enabled);
                });
            });
        });
        if enabled != self.ws.settings.boxes_enabled {
            self.ws.settings.boxes_enabled = enabled;
            self.persist();
        }

        ui.add_space(12.0);
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let ids: Vec<(u64, String, usize)> = self
                    .ws
                    .zones
                    .iter()
                    .map(|z| (z.id, z.title.clone(), z.items.len()))
                    .collect();
                for (id, title, count) in ids {
                    let selected = self.selected_zone() == Some(id);
                    let text = format!(
                        "{}   {}",
                        ellipsize(&title, 18),
                        if self.ws.settings.show_counts { count } else { 0 }
                    );
                    let text = if self.ws.settings.show_counts {
                        text
                    } else {
                        ellipsize(&title, 22)
                    };
                    let resp = ui.add(
                        egui::Button::new(
                            egui::RichText::new(text)
                                .size(12.5)
                                .color(if selected { Color32::WHITE } else { TEXT }),
                        )
                        .fill(if selected { PURPLE } else { Color32::from_rgb(36, 36, 55) })
                        .rounding(Rounding::same(7.0))
                        .min_size(egui::vec2(0.0, 36.0)),
                    );
                    if resp.clicked() {
                        self.sel_zone = Some(id);
                        self.sel_item = None;
                    }
                }
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("+  Eine Box hinzufügen").size(12.5),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(90, 90, 120)))
                        .rounding(Rounding::same(7.0))
                        .min_size(egui::vec2(0.0, 36.0)),
                    )
                    .clicked()
                {
                    self.create_dialog = true;
                    self.new_box_name = format!("Box {}", self.ws.zones.len() + 1);
                    self.new_box_color = self.ws.zones.len() % SWATCHES.len();
                    self.new_box_transparency = self.ws.settings.transparency;
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Desktop jetzt einlesen").clicked() {
                    self.checkpoint();
                    let n = self.import_desktop();
                    self.status = if n > 0 {
                        format!("{n} Desktop-Symbole in die Box 'Desktop' übernommen")
                    } else {
                        "Keine neuen Desktop-Symbole gefunden".to_string()
                    };
                }
                if ui
                    .button("Alle Symbole zurück auf den Desktop")
                    .on_hover_text("Leert alle Boxen und legt die Elemente auf den Desktop zurück")
                    .clicked()
                {
                    self.restore_all_to_desktop();
                }
                let can_undo =
                    !self.undo_stack.is_empty() || self.pending_history.is_some();
                if ui
                    .add_enabled(can_undo, egui::Button::new("Rückgängig"))
                    .on_hover_text("Letzte Aktion rückgängig machen (Strg+Z)")
                    .clicked()
                {
                    self.undo_last();
                }
                if ui
                    .add_enabled(
                        !self.redo_stack.is_empty(),
                        egui::Button::new("Wiederholen"),
                    )
                    .on_hover_text("Rückgängig gemachte Aktion wiederholen (Strg+Y)")
                    .clicked()
                {
                    self.redo_last();
                }
                if ui
                    .button("Backup")
                    .on_hover_text("Konfiguration und Box-Ablage auf dem Desktop sichern")
                    .clicked()
                {
                    match backup_to_desktop() {
                        Ok(p) => self.status = format!("Backup: {}", p.display()),
                        Err(e) => self.status = format!("Backup fehlgeschlagen: {e}"),
                    }
                }
                if ui
                    .button("Sicherung zurückspielen")
                    .on_hover_text("Letzte EasyDesk-Sicherung vom Desktop wiederherstellen")
                    .clicked()
                {
                    self.confirm_restore = true;
                }
            });
            if !self.undo_stack.is_empty() || !self.redo_stack.is_empty() {
                ui.collapsing("Verlauf", |ui| {
                    for entry in self.undo_stack.iter().rev().take(8) {
                        ui.label(
                            egui::RichText::new(format!("\u{2022} {}", entry.label))
                                .size(10.5)
                                .color(TEXT_DIM),
                        );
                    }
                    if !self.redo_stack.is_empty() {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} Aktion(en) wiederholbar",
                                self.redo_stack.len()
                            ))
                            .size(10.0)
                            .color(TEXT_DIM),
                        );
                    }
                });
            }
            ui.label(
                egui::RichText::new("Liest Dateien, Ordner und Verknüpfungen von Desktop und Public\\Desktop.")
                    .size(10.5)
                    .color(TEXT_DIM),
            );
            ui.add_space(4.0);
            let mut auto_first = self.ws.settings.auto_import_first;
            let mut auto_new = self.ws.settings.auto_import_new;
            let mut changed = false;
            changed |= ui
                .checkbox(
                    &mut auto_first,
                    "Beim ersten Start automatisch einlesen und zuordnen",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut auto_new,
                    "Neue Desktop-Symbole automatisch in 'Neue Symbole' aufnehmen",
                )
                .changed();
            if changed {
                self.ws.settings.auto_import_first = auto_first;
                self.ws.settings.auto_import_new = auto_new;
                self.persist();
            }
        });

        ui.add_space(14.0);
        self.appearance_panel(ui);
    }

    fn folders_tab(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Ordner verwalten");
        ui.label(
            egui::RichText::new(
                "Echte Ordner in der ausgewählten Box anlegen, umbenennen, \
                 einfärben und auf den Desktop zurücklegen.",
            )
            .size(12.5)
            .color(TEXT_DIM),
        );
        ui.add_space(10.0);
        let Some(id) = self.selected_zone() else {
            card(ui, |ui| {
                ui.label("Noch keine Box ausgewählt.");
                if ui.button("Zu den Boxen").clicked() {
                    self.tab = Tab::Box;
                }
            });
            return;
        };
        self.folder_manager(ui, id);
    }

    fn appearance_tab(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Erscheinungsbild");
        ui.label(
            egui::RichText::new(
                "Nur diese Box: Farbe, Transparenz, Titel und erweiterte Optionen.",
            )
                .size(12.5)
                .color(TEXT_DIM),
        );
        ui.add_space(10.0);
        self.appearance_panel(ui);
    }

    /// Verwaltung der echten Ordner in einer Box: anlegen, öffnen,
    /// umbenennen, einfärben und zurück auf den Desktop legen.
    fn folder_manager(&mut self, ui: &mut egui::Ui, zone_id: u64) {
        let folders: Vec<(usize, String, String, u32)> = match self
            .ws
            .zones
            .iter()
            .find(|z| z.id == zone_id)
        {
            Some(z) => z
                .items
                .iter()
                .enumerate()
                .filter(|(_, it)| it.is_folder())
                .map(|(i, it)| (i, it.name.clone(), it.path.clone(), it.color))
                .collect(),
            None => return,
        };
        let mut action: Option<FolderUiAction> = None;
        let card_width = ui.available_width();
        card(ui, |ui| {
            ui.set_min_width((card_width - 44.0).max(320.0));
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("Ordner in dieser Box")
                        .size(13.0)
                        .strong()
                        .color(TEXT),
                );
                if ui.button("Neuer Ordner").clicked() {
                    action = Some(FolderUiAction::New);
                }
            });
            ui.label(
                egui::RichText::new(
                    "Dateien aus einer Box oder vom Desktop auf den Ordner ziehen. \
                     Der Farbpunkt wechselt die Farbe; das Menü \"Farbe\" bietet alle Farben.",
                )
                .size(10.0)
                .color(TEXT_DIM),
            );
            if folders.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Noch kein Ordner in dieser Box.")
                        .size(11.0)
                        .color(TEXT_DIM),
                );
                return;
            }
            let wide = card_width >= 600.0;
            if wide {
                egui::Grid::new("folder-manager-grid")
                    .num_columns(6)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        for (idx, name, path, color) in &folders {
                            folder_manager_row(
                                ui, *idx, name, path, *color, true, &mut action,
                            );
                            ui.end_row();
                        }
                    });
            } else {
                for (idx, name, path, color) in &folders {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        folder_manager_row(
                            ui, *idx, name, path, *color, false, &mut action,
                        );
                    });
                }
            }
        });
        match action {
            Some(FolderUiAction::New) => {
                self.new_folder_for = Some(zone_id);
                self.new_folder_name = "Neuer Ordner".to_string();
                self.new_folder_focus = true;
            }
            Some(FolderUiAction::Open(path)) => {
                reveal_in_explorer(&path);
            }
            Some(FolderUiAction::Rename(idx)) => {
                if let Some(it) = self
                    .ws
                    .zones
                    .iter()
                    .find(|z| z.id == zone_id)
                    .and_then(|z| z.items.get(idx))
                {
                    self.rename_item_for = Some((zone_id, it.path.clone()));
                    self.rename_item_text = it.name.clone();
                    self.rename_item_focus = true;
                    self.rename_item_error.clear();
                }
            }
            Some(FolderUiAction::Remove(idx)) => {
                self.remove_zone_item(zone_id, idx);
            }
            Some(FolderUiAction::Color(idx, color)) => {
                self.set_zone_item_color(zone_id, idx, color);
            }
            None => {}
        }
    }

    fn appearance_panel(&mut self, ui: &mut egui::Ui) {
        let idx = match self.selected_zone().and_then(|id| {
            self.ws.zones.iter().position(|z| z.id == id)
        }) {
            Some(i) => i,
            None => {
                card(ui, |ui| {
                    ui.label("Noch keine Box vorhanden. Lege zuerst eine Box an.");
                    if ui.button("Eine Box hinzufügen").clicked() {
                        self.create_dialog = true;
                    }
                });
                return;
            }
        };
        let mut zone = self.ws.zones[idx].clone();
        let mut settings = self.ws.settings.clone();
        let mut changed = false;
        let mut open_rename = false;
        let mut open_add = false;
        let mut open_new_folder = false;
        let mut delete_zone = false;
        let mut toggle_private = false;
        let mut portal_apply = false;

        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Ausgewählte Box").size(11.0).color(TEXT_DIM));
                    let field_w = ui.available_width().min(260.0).max(140.0);
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut zone.title)
                                .desired_width(field_w)
                                .font(egui::TextStyle::Heading),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                });
                if ui.button("Einträge...").clicked() {
                    open_add = true;
                }
                if ui
                    .button("Neuer Ordner")
                    .on_hover_text("Legt einen echten Ordner in dieser Box an")
                    .clicked()
                {
                    open_new_folder = true;
                }
                if ui.button("Umbenennen").clicked() {
                    open_rename = true;
                }
                if ui.button("Entfernen").clicked() {
                    delete_zone = true;
                }
            });
            ui.label(
                egui::RichText::new(
                    "Tipp: Eine Datei aus einer Box auf einen Ordner ziehen, \
                     um sie in diesen Ordner zu verschieben.",
                )
                .size(9.5)
                .color(TEXT_DIM),
            );

            ui.add_space(10.0);
            if ui.available_width() < 720.0 {
                // Schmal: Vorschau oben, Einstellungen darunter.
                draw_box_preview(
                    ui,
                    &zone,
                    &settings,
                    ui.available_width().min(340.0),
                );
                ui.add_space(12.0);
                draw_box_style_controls(
                    ui,
                    &mut zone,
                    &mut settings,
                    &mut changed,
                    &mut toggle_private,
                    &mut portal_apply,
                );
            } else {
                ui.horizontal_top(|ui| {
                    draw_box_preview(ui, &zone, &settings, 280.0);
                    ui.add_space(18.0);
                    ui.vertical(|ui| {
                        draw_box_style_controls(
                            ui,
                            &mut zone,
                            &mut settings,
                            &mut changed,
                            &mut toggle_private,
                            &mut portal_apply,
                        );
                    });
                });
            }
        });

        if changed {
            self.ws.zones[idx] = zone;
            self.ws.settings = settings;
            self.persist();
        }
        if portal_apply {
            self.fill_portal(idx);
        }
        if toggle_private {
            let is_private = self.ws.zones.get(idx).map(|z| z.private).unwrap_or(false);
            if let Some(z) = self.ws.zones.get_mut(idx) {
                if !is_private {
                    z.password.clear();
                }
            }
            self.unlocked.clear();
            if is_private {
                self.pass_for = Some(self.ws.zones[idx].id);
                self.pass_input.clear();
                self.pass_err.clear();
            }
            self.persist();
        }
        if open_rename {
            self.rename_for = Some(self.ws.zones[idx].id);
            self.rename_text = self.ws.zones[idx].title.clone();
        }
        if open_add {
            self.add_for = Some(self.ws.zones[idx].id);
            self.add_path.clear();
        }
        if open_new_folder {
            self.new_folder_for = Some(self.ws.zones[idx].id);
            self.new_folder_name = "Neuer Ordner".to_string();
            self.new_folder_focus = true;
        }
        if delete_zone {
            let id = self.ws.zones[idx].id;
            self.checkpoint();
            if let Some(pos) = self.ws.zones.iter().position(|z| z.id == id) {
                let mut z = self.ws.zones.remove(pos);
                // Inhalt der gelöschten Box zurück auf den Desktop.
                for it in &mut z.items {
                    move_item_back(it);
                }
            }
            self.sel_zone = None;
            self.persist();
            self.refresh_desk_icons();
        }
    }

    fn build_cleanup_report(&mut self) -> CleanupReport {
        // Die Desktop-Symbole müssen frisch sein, sonst fehlen gerade
        // abgelegte Dateien oder gelöschte erscheinen weiter.
        self.refresh_desk_icons();
        let mut files: Vec<CleanupFile> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut box_count = 0usize;
        for z in &self.ws.zones {
            for it in &z.items {
                let key = it.path.to_lowercase();
                if !seen.insert(key) {
                    continue;
                }
                files.push(cleanup_file_of(it, Some(z.id), &z.title));
                box_count += 1;
            }
        }
        let desktop_count = self.desk_icons.len();
        for it in &self.desk_icons {
            let key = it.path.to_lowercase();
            if !seen.insert(key) {
                continue;
            }
            files.push(cleanup_file_of(it, None, "Desktop"));
        }

        let age_cut = now_secs().saturating_sub(self.ws.settings.cleanup_age_days as u64 * 86_400);
        let large_cut = self.ws.settings.cleanup_large_mb as u64 * 1024 * 1024;
        let mut old_files: Vec<CleanupFile> = Vec::new();
        let mut large_files: Vec<CleanupFile> = Vec::new();
        let mut missing: Vec<CleanupFile> = Vec::new();
        let mut size_groups: HashMap<u64, Vec<CleanupFile>> = HashMap::new();
        for f in &files {
            if f.missing {
                missing.push(f.clone());
                continue;
            }
            if f.is_dir {
                continue;
            }
            if f.modified.is_some_and(|t| t < age_cut) {
                old_files.push(f.clone());
            }
            if f.size >= large_cut && large_cut > 0 {
                large_files.push(f.clone());
            }
            if f.size > 0 && f.size <= 512 * 1024 * 1024 {
                size_groups.entry(f.size).or_default().push(f.clone());
            }
        }
        old_files.sort_by_key(|f| f.modified.unwrap_or(u64::MAX));
        large_files.sort_by_key(|f| std::cmp::Reverse(f.size));
        missing.sort_by_key(|f| f.name.to_lowercase());

        // Duplikate: erst nach Größe gruppieren, dann nur die Kandidaten
        // hashen. Das hält den Scan auch bei großen Desktop-Ordnern schnell.
        let mut hash_groups: HashMap<(u64, u64, bool), Vec<CleanupFile>> = HashMap::new();
        for (size, group) in size_groups {
            if group.len() < 2 {
                continue;
            }
            for f in group {
                if let Some((hash, exact)) = file_fingerprint(std::path::Path::new(&f.path), size)
                {
                    hash_groups
                        .entry((size, hash, exact))
                        .or_default()
                        .push(f);
                }
            }
        }
        let mut duplicates: Vec<CleanupDup> = hash_groups
            .into_iter()
            .filter(|(_, group)| group.len() > 1)
            .map(|((size, _, exact), files)| CleanupDup {
                size,
                exact,
                files,
            })
            .collect();
        duplicates.sort_by(|a, b| {
            let wa = a.size.saturating_mul(a.files.len().saturating_sub(1) as u64);
            let wb = b.size.saturating_mul(b.files.len().saturating_sub(1) as u64);
            wb.cmp(&wa)
        });

        // Verwaiste Dateien in der Box-Ablage: sie gehören zu keiner Zone
        // mehr (typisch nach dem Löschen einer Box in alten Versionen).
        let known: HashSet<String> = files.iter().map(|f| f.path.to_lowercase()).collect();
        let mut orphans: Vec<CleanupFile> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(box_store_dir()) {
            for entry in rd.flatten() {
                let p = entry.path();
                let name = p
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                if name.eq_ignore_ascii_case("verschoben.log") {
                    continue;
                }
                if !known.contains(&p.to_string_lossy().to_lowercase()) {
                    orphans.push(cleanup_file_of_path(&p));
                }
            }
        }
        orphans.sort_by_key(|f| f.name.to_lowercase());

        let empty_boxes: Vec<(u64, String)> = self
            .ws
            .zones
            .iter()
            .filter(|z| z.items.is_empty() && z.portal.trim().is_empty())
            .map(|z| (z.id, z.title.clone()))
            .collect();

        let mut suggestions: Vec<CleanupSuggestion> = Vec::new();
        for it in &self.desk_icons {
            if let Some((zone, zone_title, reason)) = suggest_zone_for(it, &self.ws) {
                suggestions.push(CleanupSuggestion {
                    item: it.clone(),
                    zone,
                    zone_title,
                    reason,
                });
            }
        }
        let unassigned = self.desk_icons.clone();

        CleanupReport {
            desktop_count,
            box_count,
            duplicates,
            old_files,
            large_files,
            missing,
            orphans,
            empty_boxes,
            suggestions,
            unassigned,
        }
    }

    fn run_diagnostics(&mut self) {
        self.refresh_desk_icons();
        self.diagnostics.clear();
        let zones = self.ws.zones.len();
        let items: usize = self.ws.zones.iter().map(|z| z.items.len()).sum();
        let missing: usize = self
            .ws
            .zones
            .iter()
            .flat_map(|z| z.items.iter())
            .filter(|it| !std::path::Path::new(&it.path).exists())
            .count();
        let known: HashSet<String> = self
            .ws
            .zones
            .iter()
            .flat_map(|z| z.items.iter())
            .map(|it| it.path.to_lowercase())
            .collect();
        let orphans = std::fs::read_dir(box_store_dir())
            .map(|rd| {
                rd.flatten()
                    .filter(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        name != "verschoben.log"
                            && !known.contains(&e.path().to_string_lossy().to_lowercase())
                    })
                    .count()
            })
            .unwrap_or(0);
        let mut overlaps = 0usize;
        let rects: Vec<(String, Rect)> = self
            .ws
            .zones
            .iter()
            .map(|z| (z.tab_group.trim().to_string(), self.layout_of(z, false).rect))
            .collect();
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                if !rects[i].0.is_empty()
                    && rects[i].0.eq_ignore_ascii_case(&rects[j].0)
                {
                    continue;
                }
                if rects_overlap_f(
                    (
                        rects[i].1.left(),
                        rects[i].1.top(),
                        rects[i].1.width(),
                        rects[i].1.height(),
                    ),
                    (
                        rects[j].1.left(),
                        rects[j].1.top(),
                        rects[j].1.width(),
                        rects[j].1.height(),
                    ),
                ) {
                    overlaps += 1;
                }
            }
        }
        let ppp = self.last_ppp.max(1.0);
        let widgets: Vec<(f32, f32, f32, f32)> = desk::widget_rects(ppp)
            .into_iter()
            .map(|(_, x, y, w, h)| {
                (
                    x as f32 / ppp,
                    y as f32 / ppp,
                    w as f32 / ppp,
                    h as f32 / ppp,
                )
            })
            .collect();
        let widget_overlaps = self
            .ws
            .zones
            .iter()
            .filter(|z| {
                let r = self.layout_of(z, false).rect;
                widgets.iter().any(|w| {
                    rects_overlap_f(
                        (r.left(), r.top(), r.width(), r.height()),
                        *w,
                    )
                })
            })
            .count();
        let cfg = model::data_file();
        let backup = cfg.with_extension("bak.json");
        let writable = std::fs::OpenOptions::new()
            .append(true)
            .open(&cfg)
            .is_ok();
        self.diagnostics.push(format!(
            "{} Box(en), {} Eintrag/Einträge, {} freie(s) Desktop-Symbol(e)",
            zones,
            items,
            self.desk_icons.len()
        ));
        self.diagnostics.push(if cfg.exists() {
            format!("Konfiguration: {}", cfg.display())
        } else {
            "Konfiguration: noch nicht angelegt (wird beim Speichern erzeugt)".to_string()
        });
        self.diagnostics.push(if writable {
            "Konfiguration ist beschreibbar.".to_string()
        } else {
            "Warnung: Konfiguration ist nicht beschreibbar.".to_string()
        });
        self.diagnostics.push(if backup.exists() {
            "Sicherung (zonen.bak.json) vorhanden.".to_string()
        } else {
            "Hinweis: noch keine Sicherung vorhanden.".to_string()
        });
        self.diagnostics.push(if missing == 0 {
            "Keine fehlenden Box-Einträge.".to_string()
        } else {
            format!("{missing} fehlende(r) Box-Eintrag/Einträge.")
        });
        self.diagnostics.push(if orphans == 0 {
            "Keine verwaisten Dateien in der Box-Ablage.".to_string()
        } else {
            format!("{orphans} verwaiste Datei(en) in der Box-Ablage.")
        });
        self.diagnostics.push(if overlaps == 0 {
            "Keine Überlappung zwischen Boxen.".to_string()
        } else {
            format!("{overlaps} Überlappung(en) zwischen Boxen.")
        });
        self.diagnostics.push(if widget_overlaps == 0 {
            "Keine Überlappung zwischen Boxen und Widgets.".to_string()
        } else {
            format!("{widget_overlaps} Überlappung(en) zwischen Boxen und Widgets.")
        });
        if missing + orphans + overlaps + widget_overlaps > 0 {
            self.status = "Selbsttest: Hinweise gefunden".to_string();
        }
    }

    fn repair_workspace(&mut self) {
        self.checkpoint();
        let backup = backup_to_desktop();
        let mut missing = 0usize;
        for z in &mut self.ws.zones {
            let before = z.items.len();
            z.items
                .retain(|it| std::path::Path::new(&it.path).exists());
            missing += before.saturating_sub(z.items.len());
        }
        let report = self.build_cleanup_report();
        let orphans: Vec<String> = report.orphans.iter().map(|f| f.path.clone()).collect();
        let mut recovered = 0usize;
        for path in &orphans {
            if move_shortcut_back(path) != *path {
                recovered += 1;
            }
        }
        self.clamp_zones(self.last_ppp.max(1.0));
        self.arrange_boxes();
        self.persist();
        self.refresh_desk_icons();
        self.run_diagnostics();
        let backup_text = backup
            .map(|p| format!("Sicherung: {}", p.display()))
            .unwrap_or_else(|e| format!("Sicherung fehlgeschlagen: {e}"));
        self.status = format!(
            "Reparatur: {missing} fehlende Einträge entfernt, {recovered} verwaiste Dateien zurückgeholt. {backup_text}"
        );
    }

    fn refresh_drive_choices(&mut self) {
        let wanted: HashSet<String> = self
            .ws
            .settings
            .drive_dup_roots
            .split(';')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let mut choices = list_drive_choices();
        let mut any = false;
        for d in &mut choices {
            d.selected = if wanted.is_empty() {
                d.is_fixed
            } else {
                wanted.contains(&d.root)
            };
            any |= d.selected;
        }
        if !any {
            for d in &mut choices {
                if d.is_fixed {
                    d.selected = true;
                }
            }
        }
        if choices.is_empty() {
            self.drive_error = "Keine lokalen Laufwerke gefunden.".to_string();
        }
        self.drive_choices = choices;
        self.drive_choices_loaded = true;
    }

    fn drive_selected_roots(&self) -> Vec<String> {
        self.drive_choices
            .iter()
            .filter(|d| d.selected)
            .map(|d| d.root.clone())
            .collect()
    }

    fn drive_duplicates_section(&mut self, ui: &mut egui::Ui) {
        if !self.drive_choices_loaded {
            self.refresh_drive_choices();
        }
        let mut settings = self.ws.settings.clone();
        let mut settings_changed = false;
        let mut selection_changed = false;
        let mut refresh = false;
        let mut start = false;
        let mut cancel_scan = false;
        let mut cancel_move = false;
        let mut cancel_restore = false;
        let mut clear_report = false;

        ui.add_space(4.0);
        card(ui, |ui| {
            ui.label(
                egui::RichText::new("Festplatten-Duplikate")
                    .size(13.0)
                    .strong()
                    .color(TEXT),
            );
            ui.label(
                egui::RichText::new(
                    "Durchsucht ausgewählte Laufwerke nach gleichen Dateien. \
                     Die Suche läuft im Hintergrund und kann je nach Datenmenge \
                     einige Minuten dauern; vor jedem Verschieben oder Löschen \
                     wird byteweise mit der behaltenen Datei verglichen. \
                     System-, Programm- und AppData-Ordner sowie Systemdateien \
                     werden immer ausgeblendet und nie verändert.",
                )
                .size(10.5)
                .color(TEXT_DIM),
            );
            ui.add_space(4.0);
            for d in &mut self.drive_choices {
                ui.horizontal_wrapped(|ui| {
                    let mut selected = d.selected;
                    if ui
                        .checkbox(&mut selected, d.root.trim_end_matches('\\'))
                        .changed()
                    {
                        d.selected = selected;
                        selection_changed = true;
                        settings_changed = true;
                    }
                    ui.label(
                        egui::RichText::new(&d.label)
                            .size(9.5)
                            .color(TEXT_DIM),
                    );
                });
            }
            if ui.small_button("Laufwerke neu laden").clicked() {
                refresh = true;
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Mindestgröße:");
                settings_changed |= ui
                    .add(
                        egui::DragValue::new(&mut settings.drive_dup_min_mb)
                            .clamp_range(0..=102_400)
                            .suffix(" MB"),
                    )
                    .changed();
                ui.label(
                    egui::RichText::new("0 = alle Dateien ohne 0-Byte")
                        .size(9.5)
                        .color(TEXT_DIM),
                );
            });
            settings_changed |= ui
                .checkbox(
                    &mut settings.drive_dup_skip_system,
                    "Cache- und Build-Ordner zusätzlich überspringen",
                )
                .changed();
            ui.label(
                egui::RichText::new(
                    "System-, Programm- und AppData-Ordner sowie Systemdateien \
                     sind immer ausgeschlossen.",
                )
                .size(9.5)
                .color(TEXT_DIM),
            );
            ui.label("Sammelordner:");
            ui.horizontal_wrapped(|ui| {
                let default_target = default_drive_dup_target();
                // Im Umbruch-Layout liefert available_width die volle
                // Zeilenbreite; für die beiden Knöpfe Platz abziehen.
                let width = (ui.available_width() - 150.0).clamp(120.0, 420.0);
                settings_changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut settings.drive_dup_target)
                            .hint_text(default_target.to_string_lossy().to_string())
                            .desired_width(width),
                    )
                    .changed();
                if ui.small_button("Standard").clicked() {
                    settings.drive_dup_target.clear();
                    settings_changed = true;
                }
                if ui.small_button("Öffnen").clicked() {
                    let target = drive_dup_target_path(&settings);
                    let _ = std::fs::create_dir_all(&target);
                    let _ = std::process::Command::new("explorer").arg(&target).spawn();
                }
            });
            ui.add_space(4.0);
            let can_start = !self.drive_busy
                && !self.drive_move_busy
                && self.drive_choices.iter().any(|d| d.selected);
            ui.horizontal_wrapped(|ui| {
                if self.drive_busy {
                    if ui.button("Scan abbrechen").clicked() {
                        cancel_scan = true;
                    }
                } else if ui
                    .add_enabled(
                        can_start,
                        egui::Button::new(
                            egui::RichText::new("Laufwerke scannen").size(12.0),
                        )
                        .fill(PURPLE)
                        .rounding(Rounding::same(6.0)),
                    )
                    .clicked()
                {
                    start = true;
                }
                if !self.drive_busy
                    && !self.drive_move_busy
                    && self.drive_report.is_some()
                {
                    if ui.button("Ergebnisse verwerfen").clicked() {
                        clear_report = true;
                    }
                }
                if self.drive_move_busy {
                    if ui.button("Aktion abbrechen").clicked() {
                        cancel_move = true;
                    }
                }
                if self.drive_restore_busy {
                    if ui.button("Wiederherstellung abbrechen").clicked() {
                        cancel_restore = true;
                    }
                }
            });

            if self.drive_busy {
                ui.add_space(4.0);
                if let Some(p) = &self.drive_progress {
                    let fraction = if p.candidates > 0 {
                        (p.hashed as f32 / p.candidates as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    ui.add(
                        egui::ProgressBar::new(fraction).text(format!(
                            "{} · {} Dateien · {} Kandidaten · {} verglichen · {} s · {} gelesen",
                            p.phase,
                            p.scanned,
                            p.candidates,
                            p.hashed,
                            p.started.elapsed().as_secs(),
                            human_size(p.bytes)
                        )),
                    );
                    if !p.current.is_empty() {
                        ui.label(
                            egui::RichText::new(ellipsize(&p.current, 96))
                                .size(9.0)
                                .color(TEXT_DIM),
                        );
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label("Scan wird vorbereitet ...");
                    });
                }
            }
            if self.drive_move_busy {
                ui.add_space(4.0);
                if let Some(p) = &self.drive_move_progress {
                    let fraction = if p.total > 0 {
                        (p.done as f32 / p.total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    ui.add(
                        egui::ProgressBar::new(fraction).text(format!(
                            "{} · {} / {} · {} verschoben · {} gesichert · {} übersprungen · {} Fehler · {}",
                            p.phase,
                            p.done,
                            p.total,
                            p.moved,
                            p.backed_up,
                            p.skipped,
                            p.errors,
                            human_size(p.bytes)
                        )),
                    );
                    if !p.current.is_empty() {
                        ui.label(
                            egui::RichText::new(ellipsize(&p.current, 96))
                                .size(9.0)
                                .color(TEXT_DIM),
                        );
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label("Aktion wird vorbereitet ...");
                    });
                }
            }
            if self.drive_restore_busy {
                ui.add_space(4.0);
                if let Some(p) = &self.drive_restore_progress {
                    let fraction = if p.total > 0 {
                        (p.done as f32 / p.total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    ui.add(
                        egui::ProgressBar::new(fraction).text(format!(
                            "Ursprung wiederherstellen · {} / {} · {} wiederhergestellt · {} übersprungen · {} Fehler",
                            p.done,
                            p.total,
                            p.restored,
                            p.skipped,
                            p.errors
                        )),
                    );
                    if !p.current.is_empty() {
                        ui.label(
                            egui::RichText::new(ellipsize(&p.current, 96))
                                .size(9.0)
                                .color(TEXT_DIM),
                        );
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label("Sicherung wird geprüft ...");
                    });
                }
            }
            if !self.drive_error.is_empty() {
                ui.label(
                    egui::RichText::new(&self.drive_error)
                        .size(10.0)
                        .color(Color32::from_rgb(235, 120, 120)),
                );
            }
        });

        // Auswahl als Einstellung merken (leer = beim nächsten Start alle
        // festen Laufwerke).
        if selection_changed {
            let roots_text = self.drive_selected_roots().join(";");
            if settings.drive_dup_roots != roots_text {
                settings.drive_dup_roots = roots_text;
                settings_changed = true;
            }
        }
        if settings_changed {
            self.ws.settings = settings;
            self.persist();
        }
        if refresh {
            self.refresh_drive_choices();
        }
        if cancel_scan {
            DRIVE_SCAN_CANCEL.store(true, Ordering::SeqCst);
            self.status = "Laufwerkssuche: Abbruch angefordert ...".to_string();
        }
        if cancel_move {
            DRIVE_MOVE_CANCEL.store(true, Ordering::SeqCst);
            self.status = "Duplikat-Aktion: Abbruch angefordert ...".to_string();
        }
        if cancel_restore {
            DRIVE_RESTORE_CANCEL.store(true, Ordering::SeqCst);
            self.status = "Sicherung: Abbruch angefordert ...".to_string();
        }
        if clear_report {
            self.drive_report = None;
            self.drive_move_result = None;
            self.drive_error.clear();
        }
        if start {
            let roots = self.drive_selected_roots();
            if roots.is_empty() {
                self.drive_error =
                    "Bitte mindestens ein Laufwerk auswählen.".to_string();
            } else {
                let target = drive_dup_target_path(&self.ws.settings);
                let mut excludes = vec![box_store_dir()];
                // Ein Laufwerkswurzel-Ziel darf nicht das ganze Laufwerk
                // ausschließen; der Sammelordner liegt ohnehin im Unterordner.
                if target.parent().is_some() {
                    excludes.push(target);
                }
                if let Some(appdata) = std::env::var_os("APPDATA") {
                    excludes.push(PathBuf::from(appdata).join("EasyDesk"));
                }
                let min_size = self.ws.settings.drive_dup_min_mb as u64 * 1024 * 1024;
                start_drive_scan(
                    roots,
                    min_size,
                    self.ws.settings.drive_dup_skip_system,
                    excludes,
                );
                self.drive_busy = true;
                self.drive_progress = None;
                self.drive_error.clear();
                self.drive_confirm = None;
                self.drive_move_result = None;
                self.status = "Laufwerkssuche gestartet ...".to_string();
            }
        }

        // Ergebnisse des letzten Scans.
        if let Some(mut report) = self.drive_report.take() {
            let duplicates: usize = report
                .groups
                .iter()
                .map(|g| g.files.len().saturating_sub(1))
                .sum();
            let reclaim: u64 = report
                .groups
                .iter()
                .map(|g| g.size.saturating_mul(g.files.len().saturating_sub(1) as u64))
                .sum();
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} Gruppen · {} doppelte Dateien · {} möglich",
                        report.groups.len(),
                        duplicates,
                        human_size(reclaim)
                    ))
                    .size(13.0)
                    .strong()
                    .color(TEXT),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "{} Dateien geprüft, {} Kandidaten, {} verglichen · {} s · ab {} · {}",
                        report.scanned,
                        report.candidates,
                        report.compared,
                        report.elapsed_secs,
                        human_size(report.min_size.max(1)),
                        report.roots.join(", ")
                    ))
                    .size(9.5)
                    .color(TEXT_DIM),
                );
                if report.cancelled {
                    ui.label(
                        egui::RichText::new(
                            "Scan abgebrochen - die gefundenen Gruppen sind vollständig, \
                             weitere wurden nicht geprüft.",
                        )
                        .size(9.5)
                        .color(Color32::from_rgb(235, 190, 120)),
                    );
                }
                if report.limited {
                    ui.label(
                        egui::RichText::new(
                            "Scan-Limit erreicht (Dateien, Gruppen oder 15 Minuten). \
                             Für einen vollständigen Lauf die Mindestgröße erhöhen \
                             oder einzelne Laufwerke wählen.",
                        )
                        .size(9.5)
                        .color(Color32::from_rgb(235, 190, 120)),
                    );
                }
                if report.errors > 0 {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} Dateien/Ordner waren nicht lesbar (Rechte, Sperren).",
                            report.errors
                        ))
                        .size(9.5)
                        .color(TEXT_DIM),
                    );
                }
                if !report.groups.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "Pro Gruppe die Datei markieren, die erhalten bleiben soll. \
                             Standard ist die älteste.",
                        )
                        .size(10.0)
                        .color(TEXT_DIM),
                    );
                }
            });

            if !report.groups.is_empty() {
                let visible = self.drive_visible_groups.min(report.groups.len());
                for group in report.groups.iter_mut().take(visible) {
                    ui.add_space(6.0);
                    card(ui, |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{}x {} · {}",
                                group.files.len(),
                                human_size(group.size),
                                if group.exact {
                                    "vollständig gehasht"
                                } else {
                                    "nur Kopf/Ende - vor Aktion exakt"
                                }
                            ))
                            .size(12.5)
                            .strong()
                            .color(TEXT),
                        );
                        let mut keep_change = None;
                        for (fi, f) in group.files.iter().enumerate().take(8) {
                            ui.horizontal(|ui| {
                                let keep = group.keep == fi;
                                if ui
                                    .radio(keep, "")
                                    .on_hover_text("Diese Datei behalten")
                                    .clicked()
                                {
                                    keep_change = Some(fi);
                                }
                                if group.keep == fi {
                                    ui.label(
                                        egui::RichText::new("behalten")
                                            .size(9.0)
                                            .color(PURPLE_LIGHT),
                                    );
                                }
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(ellipsize(&f.name, 58))
                                            .size(11.0)
                                            .color(TEXT),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} · {} · {}",
                                            ellipsize(&f.path, 88),
                                            human_size(f.size),
                                            age_label(f.modified)
                                        ))
                                        .size(9.0)
                                        .color(TEXT_DIM),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Zeigen").clicked() {
                                            reveal_in_explorer(&f.path);
                                        }
                                    },
                                );
                            });
                        }
                        if group.files.len() > 8 {
                            ui.label(
                                egui::RichText::new(format!(
                                    "… und {} weitere werden mit bearbeitet",
                                    group.files.len() - 8
                                ))
                                .size(9.5)
                                .color(TEXT_DIM),
                            );
                        }
                        if let Some(fi) = keep_change {
                            group.keep = fi;
                        }
                    });
                }
                if report.groups.len() > visible {
                    ui.add_space(4.0);
                    if ui
                        .button(format!(
                            "Weitere Gruppen anzeigen ({})",
                            report.groups.len() - visible
                        ))
                        .clicked()
                    {
                        self.drive_visible_groups += 10;
                    }
                }
                ui.add_space(8.0);
                let action_plans = drive_action_plans(&report);
                let action_count = drive_move_total(&action_plans);
                let action_bytes: u64 = action_plans
                    .iter()
                    .map(|p| p.size.saturating_mul(p.files.len() as u64))
                    .sum();
                let action_target = drive_dup_target_path(&self.ws.settings);
                let target_ok = drive_dup_target_allowed(&action_target);
                card(ui, |ui| {
                    ui.label(
                        egui::RichText::new("Duplikate ablegen")
                            .size(13.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "Die markierte Datei jeder Gruppe bleibt am Platz. \
                             Die übrigen {} Dateien ({}) können in einen \
                             strukturierten Sammelordner oder in den Papierkorb.",
                            action_count,
                            human_size(action_bytes)
                        ))
                        .size(10.5)
                        .color(TEXT_DIM),
                    );
                    let can_act = !self.drive_busy
                        && !self.drive_move_busy
                        && !self.drive_restore_busy
                        && target_ok
                        && action_count > 0;
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                can_act,
                                egui::Button::new("In Sammelordner verschieben"),
                            )
                            .clicked()
                        {
                            self.drive_confirm = Some(DriveDupAction::Collect);
                        }
                        if ui
                            .add_enabled(
                                can_act,
                                egui::Button::new("In den Papierkorb"),
                            )
                            .clicked()
                        {
                            self.drive_confirm = Some(DriveDupAction::Recycle);
                        }
                    });
                    if !target_ok {
                        ui.label(
                            egui::RichText::new(
                                "Der Sammelordner liegt in einem System-, Programm- \
                                 oder AppData-Pfad. Bitte unter Einstellungen einen \
                                 normalen Benutzerordner wählen.",
                            )
                            .size(9.5)
                            .color(Color32::from_rgb(235, 120, 120)),
                        );
                    }
                    if action_count == 0 {
                        ui.label(
                            egui::RichText::new(
                                "Keine veränderbaren Duplikate: Die Funde liegen \
                                 ausschließlich in geschützten System-/Programm- \
                                 oder AppData-Pfaden.",
                            )
                            .size(9.5)
                            .color(TEXT_DIM),
                        );
                    }
                });
            }
            self.drive_report = Some(report);
        }

        // Bestätigung für die nächste Aktion.
        if let Some(mode) = self.drive_confirm {
            let plans = self
                .drive_report
                .as_ref()
                .map(drive_action_plans)
                .unwrap_or_default();
            if plans.is_empty() {
                self.drive_confirm = None;
            } else {
                let count = drive_move_total(&plans);
                let bytes: u64 = plans.iter().map(|p| p.size * p.files.len() as u64).sum();
                let target = drive_dup_target_path(&self.ws.settings);
                let backup_parent = target.join("Sicherung");
                let target_ok = drive_dup_target_allowed(&target);
                let free = drive_free_space(&target);
                let space_ok = free
                    .map(|f| f >= bytes.saturating_add(64 * 1024 * 1024))
                    .unwrap_or(true);
                let enough_space = target_ok && space_ok;
                let mut yes = false;
                let mut no = false;
                ui.add_space(8.0);
                card(ui, |ui| {
                    ui.label(
                        egui::RichText::new(match mode {
                            DriveDupAction::Collect => "Duplikate sichern und sammeln?",
                            DriveDupAction::Recycle => "Duplikate sichern und in den Papierkorb?",
                        })
                        .size(13.0)
                        .strong()
                        .color(TEXT),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{} Dateien ({}) aus {} Gruppen. Die markierten \
                             Originale bleiben unverändert.",
                            count,
                            human_size(bytes),
                            plans.len()
                        ))
                        .size(10.5)
                        .color(TEXT_DIM),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "Sicherung: {} · benötigt {} zusätzlich{}",
                            backup_parent.display(),
                            human_size(bytes),
                            free
                                .map(|f| format!(" · frei: {}", human_size(f)))
                                .unwrap_or_default()
                        ))
                        .size(10.0)
                        .color(TEXT_DIM),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Vor dem ersten Verschieben/Löschen wird jede Datei \
                             in die Sicherung kopiert und byteweise geprüft. \
                             Erst danach wird das Original angefasst.",
                        )
                        .size(10.0)
                        .color(TEXT),
                    );
                    if !target_ok {
                        ui.label(
                            egui::RichText::new(
                                "Der Zielordner liegt in einem System-, Programm- \
                                 oder AppData-Pfad und ist nicht erlaubt.",
                            )
                            .size(10.0)
                            .color(Color32::from_rgb(235, 120, 120)),
                        );
                    }
                    if target_ok && !space_ok {
                        ui.label(
                            egui::RichText::new(
                                "Zu wenig freier Speicher für die Sicherung. \
                                 Bitte Zielordner oder Auswahl ändern.",
                            )
                            .size(10.0)
                            .color(Color32::from_rgb(235, 120, 120)),
                        );
                    }
                    match mode {
                        DriveDupAction::Collect => {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Ziel: {} · Unterordner nach Datum, Kategorie \
                                     und Gruppe; in jedem Gruppenordner liegt \
                                     eine quellen.txt.",
                                    target.display()
                                ))
                                .size(10.0)
                                .color(TEXT_DIM),
                            );
                        }
                        DriveDupAction::Recycle => {
                            ui.label(
                                egui::RichText::new(
                                    "Die Dateien landen zusätzlich im \
                                     Windows-Papierkorb.",
                                )
                                .size(10.0)
                                .color(TEXT_DIM),
                            );
                        }
                    }
                    ui.label(
                        egui::RichText::new(
                            "Jede Datei wird vorher byteweise mit der behaltenen \
                             verglichen; abweichende werden übersprungen. \
                             Geschützte System-, Programm- und AppData-Pfade \
                             werden ausgelassen.",
                        )
                        .size(10.0)
                        .color(TEXT_DIM),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                !self.drive_move_busy && enough_space,
                                egui::Button::new(match mode {
                                    DriveDupAction::Collect => "Ja, sichern und sammeln",
                                    DriveDupAction::Recycle => {
                                        "Ja, sichern und in den Papierkorb"
                                    }
                                }),
                            )
                            .clicked()
                        {
                            yes = true;
                        }
                        if ui.button("Abbrechen").clicked() {
                            no = true;
                        }
                    });
                });
                if yes {
                    self.drive_confirm = None;
                    if mode == DriveDupAction::Recycle {
                        self.checkpoint();
                    }
                    start_drive_move(mode, plans, target.to_string_lossy().to_string());
                    self.drive_move_busy = true;
                    self.drive_move_progress = None;
                    self.drive_move_result = None;
                    self.drive_error.clear();
                    self.status = match mode {
                        DriveDupAction::Collect => {
                            "Sicherung wird angelegt; danach werden die Duplikate gesammelt ..."
                                .to_string()
                        }
                        DriveDupAction::Recycle => {
                            "Sicherung wird angelegt; danach geht es in den Papierkorb ..."
                                .to_string()
                        }
                    };
                } else if no {
                    self.drive_confirm = None;
                }
            }
        }

        // Ergebnis der letzten Aktion.
        if let Some(res) = &self.drive_move_result {
            let mut ask_restore = false;
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(match res.mode {
                        DriveDupAction::Collect => "Sammelaktion abgeschlossen",
                        DriveDupAction::Recycle => "Papierkorb-Aktion abgeschlossen",
                    })
                    .size(12.5)
                    .strong()
                    .color(TEXT),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "{} verschoben/gelöscht · {} gesichert · {} übersprungen · {} Fehler{}",
                        res.moved,
                        res.backed_up,
                        res.skipped,
                        res.errors,
                        if res.cancelled { " · abgebrochen" } else { "" }
                    ))
                    .size(10.5)
                    .color(TEXT_DIM),
                );
                if !res.target.is_empty() {
                    ui.label(
                        egui::RichText::new(format!("Ziel: {}", res.target))
                            .size(9.5)
                            .color(TEXT_DIM),
                    );
                    if ui.small_button("Sammelordner öffnen").clicked() {
                        let _ = std::process::Command::new("explorer")
                            .arg(&res.target)
                            .spawn();
                    }
                }
                if !res.backup_dir.is_empty() {
                    ui.label(
                        egui::RichText::new(format!(
                            "Sicherung: {} · {} · {}",
                            res.backup_dir,
                            human_size(res.backup_bytes),
                            "vor der Aktion byteweise geprüft"
                        ))
                        .size(9.5)
                        .color(TEXT_DIM),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Sicherung öffnen").clicked() {
                            let _ = std::process::Command::new("explorer")
                                .arg(&res.backup_dir)
                                .spawn();
                        }
                        if ui
                            .add_enabled(
                                !self.drive_restore_busy
                                    && !self.drive_move_busy
                                    && !self.drive_busy,
                                egui::Button::new("Ursprung wiederherstellen"),
                            )
                            .clicked()
                        {
                            ask_restore = true;
                        }
                    });
                }
                for f in res.failures.iter().take(6) {
                    ui.label(
                        egui::RichText::new(format!("\u{2022} {f}"))
                            .size(9.5)
                            .color(Color32::from_rgb(235, 150, 120)),
                    );
                }
                if res.failures.len() > 6 {
                    ui.label(
                        egui::RichText::new(format!(
                            "… und {} weitere Meldungen",
                            res.failures.len() - 6
                        ))
                        .size(9.5)
                        .color(TEXT_DIM),
                    );
                }
            });
            if ask_restore {
                self.drive_restore_confirm = true;
            }
        }

        // Letzte Sicherung (auch nach einem Neustart).
        let last_backup = self.ws.settings.drive_dup_last_backup.trim().to_string();
        if !last_backup.is_empty()
            && Path::new(&last_backup).exists()
            && self.drive_restore_result.is_none()
        {
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new("Letzte Sicherung")
                        .size(12.5)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    egui::RichText::new(format!("{} · Sicherung vorhanden", last_backup))
                        .size(9.5)
                        .color(TEXT_DIM),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Öffnen").clicked() {
                        let _ = std::process::Command::new("explorer")
                            .arg(&last_backup)
                            .spawn();
                    }
                    if ui
                        .add_enabled(
                            !self.drive_restore_busy
                                && !self.drive_move_busy
                                && !self.drive_busy,
                            egui::Button::new("Ursprung wiederherstellen"),
                        )
                        .clicked()
                    {
                        self.drive_restore_confirm = true;
                    }
                });
            });
        }

        // Bestätigung für das Wiederherstellen.
        if self.drive_restore_confirm {
            let backup_dir = self
                .drive_move_result
                .as_ref()
                .map(|r| r.backup_dir.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    self.ws.settings.drive_dup_last_backup.trim().to_string()
                });
            let count = if backup_dir.is_empty() {
                None
            } else {
                drive_backup_count(Path::new(&backup_dir))
            };
            if backup_dir.is_empty() || count.is_none() {
                self.drive_restore_confirm = false;
            } else {
                let mut yes = false;
                let mut no = false;
                ui.add_space(8.0);
                card(ui, |ui| {
                    ui.label(
                        egui::RichText::new("Ursprung wiederherstellen?")
                            .size(13.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{} Dateien aus der Sicherung {} werden an ihre \
                             Originalpfade zurückkopiert. Bereits vorhandene \
                             Dateien werden nicht überschrieben.",
                            count.unwrap_or(0),
                            backup_dir
                        ))
                        .size(10.0)
                        .color(TEXT_DIM),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                !self.drive_restore_busy
                                    && !self.drive_move_busy
                                    && !self.drive_busy,
                                egui::Button::new("Ja, wiederherstellen"),
                            )
                            .clicked()
                        {
                            yes = true;
                        }
                        if ui.button("Abbrechen").clicked() {
                            no = true;
                        }
                    });
                });
                if yes {
                    self.drive_restore_confirm = false;
                    self.drive_restore_result = None;
                    self.drive_restore_progress = None;
                    self.drive_restore_busy = true;
                    start_drive_restore(backup_dir);
                    self.drive_error.clear();
                    self.status = "Sicherung wird geprüft und zurückgespielt ...".to_string();
                } else if no {
                    self.drive_restore_confirm = false;
                }
            }
        }

        // Ergebnis der Wiederherstellung.
        if let Some(res) = &self.drive_restore_result {
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new("Sicherung zurückgespielt")
                        .size(12.5)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "{} wiederhergestellt · {} bereits vorhanden · {} Fehler{}",
                        res.restored,
                        res.skipped,
                        res.errors,
                        if res.cancelled { " · abgebrochen" } else { "" }
                    ))
                    .size(10.5)
                    .color(TEXT_DIM),
                );
                ui.label(
                    egui::RichText::new(format!("Sicherung: {}", res.manifest))
                        .size(9.5)
                        .color(TEXT_DIM),
                );
                for f in res.failures.iter().take(6) {
                    ui.label(
                        egui::RichText::new(format!("\u{2022} {f}"))
                            .size(9.5)
                            .color(Color32::from_rgb(235, 150, 120)),
                    );
                }
            });
        }
    }

    fn cleanup_page(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Aufräumen");
        ui.label(
            egui::RichText::new(
                "Doppelte, alte und große Dateien finden, verwaiste Box-Inhalte \
                 zurückholen und neue Desktop-Symbole passenden Boxen zuordnen. \
                 Alles läuft lokal; es wird nichts automatisch gelöscht.",
            )
            .size(12.5)
            .color(TEXT_DIM),
        );
        ui.add_space(8.0);
        let mut diagnose = false;
        let mut repair = false;
        card(ui, |ui| {
            ui.label(
                egui::RichText::new("Selbsttest")
                    .size(13.0)
                    .strong()
                    .color(TEXT),
            );
            ui.label(
                egui::RichText::new(
                    "Prüft Konfiguration, fehlende Einträge, verwaiste Dateien und Überlappungen.",
                )
                .size(10.5)
                .color(TEXT_DIM),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button("Jetzt prüfen").clicked() {
                    diagnose = true;
                }
                if ui.button("Reparieren").clicked() {
                    repair = true;
                }
            });
            for line in &self.diagnostics {
                ui.label(
                    egui::RichText::new(format!("\u{2022} {line}"))
                        .size(10.5)
                        .color(TEXT_DIM),
                );
            }
        });
        if diagnose {
            self.run_diagnostics();
        }
        if repair {
            self.repair_workspace();
        }
        ui.add_space(8.0);
        let mut scan = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Desktop & Boxen prüfen").clicked() {
                scan = true;
            }
            if ui.button("Box-Ablage öffnen").clicked() {
                let dir = box_store_dir();
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
            }
            if ui.button("Befehlspalette (Strg+K)").clicked() {
                self.command_open = true;
                self.command_focus = true;
                self.command_text.clear();
                self.command_status.clear();
                self.command_preview = None;
            }
        });
        if scan {
            self.cleanup_report = Some(self.build_cleanup_report());
            self.status = "Aufräum-Prüfung abgeschlossen".to_string();
        }

        ui.add_space(8.0);
        self.drive_duplicates_section(ui);

        let Some(report) = self.cleanup_report.take() else {
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(
                        "Noch keine Schnellprüfung. Klicke auf \u{201E}Desktop & Boxen prüfen\u{201C}.",
                    )
                    .size(12.0)
                    .color(TEXT_DIM),
                );
            });
            ui.add_space(12.0);
            self.cleanup_threshold_card(ui);
            ui.add_space(8.0);
            self.cleanup_ai_hint(ui);
            return;
        };

        let mut action: Option<CleanupAction> = None;

        // Offene Papierkorb-Bestätigung.
        if let Some(paths) = self.cleanup_confirm_recycle.clone() {
            let mut yes = false;
            let mut no = false;
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} Datei(en) in den Windows-Papierkorb verschieben?",
                        paths.len()
                    ))
                    .size(13.0)
                    .strong()
                    .color(TEXT),
                );
                ui.label(
                    egui::RichText::new(
                        "Die Dateien bleiben im Papierkorb und können dort \
                         wiederhergestellt werden. Vorher wird ein Undo-Punkt gesetzt.",
                    )
                    .size(11.0)
                    .color(TEXT_DIM),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("In den Papierkorb").clicked() {
                        yes = true;
                    }
                    if ui.button("Abbrechen").clicked() {
                        no = true;
                    }
                });
            });
            if yes {
                self.cleanup_confirm_recycle = None;
                action = Some(CleanupAction::Recycle(paths));
            } else if no {
                self.cleanup_confirm_recycle = None;
            }
            ui.add_space(10.0);
        }

        let problems = report.duplicates.len()
            + report.old_files.len()
            + report.large_files.len()
            + report.missing.len()
            + report.orphans.len()
            + report.empty_boxes.len();
        card(ui, |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{} Symbole auf dem Desktop, {} in Boxen",
                    report.desktop_count, report.box_count
                ))
                .size(13.0)
                .strong()
                .color(TEXT),
            );
            ui.label(
                egui::RichText::new(if problems == 0 {
                    "Keine Auffälligkeiten gefunden.".to_string()
                } else {
                    format!("{problems} Hinweis(e) gefunden - nichts wurde automatisch geändert.")
                })
                .size(11.5)
                .color(TEXT_DIM),
            );
        });

        if !report.orphans.is_empty() {
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Verwaiste Dateien in der Box-Ablage ({})",
                        report.orphans.len()
                    ))
                    .size(13.0)
                    .strong()
                    .color(TEXT),
                );
                ui.label(
                    egui::RichText::new(
                        "Diese Dateien gehören zu keiner Box mehr. Sie können \
                         gesammelt auf den Desktop zurückgeholt werden.",
                    )
                    .size(11.0)
                    .color(TEXT_DIM),
                );
                for f in report.orphans.iter().take(12) {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(ellipsize(&f.name, 56)).size(11.5).color(TEXT));
                        ui.label(
                            egui::RichText::new(human_size(f.size))
                                .size(10.0)
                                .color(TEXT_DIM),
                        );
                        if ui.small_button("Zeigen").clicked() {
                            action = Some(CleanupAction::Show(f.path.clone()));
                        }
                    });
                }
                if report.orphans.len() > 12 {
                    ui.label(
                        egui::RichText::new(format!(
                            "… und {} weitere",
                            report.orphans.len() - 12
                        ))
                        .size(10.0)
                        .color(TEXT_DIM),
                    );
                }
                ui.add_space(4.0);
                if ui.button("Alle zurück auf den Desktop").clicked() {
                    action = Some(CleanupAction::RecoverOrphans(
                        report.orphans.iter().map(|f| f.path.clone()).collect(),
                    ));
                }
            });
        }

        if !report.duplicates.is_empty() {
            ui.add_space(10.0);
            for dup in report.duplicates.iter().take(20) {
                card(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}x {} ({})",
                            dup.files.len(),
                            human_size(dup.size),
                            if dup.exact {
                                "inhaltlich identisch"
                            } else {
                                "sehr ähnlich (großer Inhalt)"
                            }
                        ))
                        .size(13.0)
                        .strong()
                        .color(TEXT),
                    );
                    for f in dup.files.iter().take(8) {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new(ellipsize(&f.name, 58))
                                        .size(11.5)
                                        .color(TEXT),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {}",
                                        f.zone_title,
                                        age_label(f.modified)
                                    ))
                                    .size(9.5)
                                    .color(TEXT_DIM),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Zeigen").clicked() {
                                        action = Some(CleanupAction::Show(f.path.clone()));
                                    }
                                },
                            );
                        });
                    }
                    let oldest = dup
                        .files
                        .iter()
                        .min_by_key(|f| f.modified.unwrap_or(u64::MAX))
                        .map(|f| f.path.clone());
                    if let Some(keep) = oldest {
                        let to_recycle: Vec<String> = dup
                            .files
                            .iter()
                            .filter(|f| f.path != keep)
                            .map(|f| f.path.clone())
                            .collect();
                        if !to_recycle.is_empty()
                            && ui
                                .button("Älteste behalten, Rest in den Papierkorb")
                                .clicked()
                        {
                            self.cleanup_confirm_recycle = Some(to_recycle);
                        }
                    }
                });
                ui.add_space(6.0);
            }
        }

        if !report.missing.is_empty() {
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Fehlende Dateien in Boxen ({})",
                        report.missing.len()
                    ))
                    .size(13.0)
                    .strong()
                    .color(TEXT),
                );
                for f in report.missing.iter().take(30) {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {}",
                                ellipsize(&f.name, 46),
                                f.zone_title
                            ))
                            .size(11.0)
                            .color(TEXT),
                        );
                        if ui.small_button("Aus Box entfernen").clicked() {
                            if let Some(z) = f.zone {
                                action = Some(CleanupAction::RemoveMissing {
                                    zone: z,
                                    path: f.path.clone(),
                                });
                            }
                        }
                    });
                }
            });
        }

        if !report.old_files.is_empty() {
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Seit über {} Tagen nicht geändert ({})",
                        self.ws.settings.cleanup_age_days,
                        report.old_files.len()
                    ))
                    .size(13.0)
                    .strong()
                    .color(TEXT),
                );
                for f in report.old_files.iter().take(50) {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(ellipsize(&f.name, 52)).size(11.0).color(TEXT));
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {}",
                                f.zone_title,
                                age_label(f.modified)
                            ))
                            .size(9.5)
                            .color(TEXT_DIM),
                        );
                        if ui.small_button("Zeigen").clicked() {
                            action = Some(CleanupAction::Show(f.path.clone()));
                        }
                    });
                }
                if report.old_files.len() > 50 {
                    ui.label(
                        egui::RichText::new(format!(
                            "… und {} weitere",
                            report.old_files.len() - 50
                        ))
                        .size(10.0)
                        .color(TEXT_DIM),
                    );
                }
            });
        }

        if !report.large_files.is_empty() {
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Große Dateien ab {} MB ({})",
                        self.ws.settings.cleanup_large_mb,
                        report.large_files.len()
                    ))
                    .size(13.0)
                    .strong()
                    .color(TEXT),
                );
                for f in report.large_files.iter().take(30) {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(ellipsize(&f.name, 52)).size(11.0).color(TEXT));
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {}",
                                human_size(f.size),
                                f.zone_title
                            ))
                            .size(9.5)
                            .color(TEXT_DIM),
                        );
                        if ui.small_button("Zeigen").clicked() {
                            action = Some(CleanupAction::Show(f.path.clone()));
                        }
                    });
                }
            });
        }

        if !report.suggestions.is_empty() {
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Zuordnungsvorschläge für neue Desktop-Symbole ({})",
                        report.suggestions.len()
                    ))
                    .size(13.0)
                    .strong()
                    .color(TEXT),
                );
                ui.label(
                    egui::RichText::new(
                        "Vorschläge aus Regeln, Kategorien und Box-Titeln. \
                         Erst ein Klick verschiebt die Datei.",
                    )
                    .size(11.0)
                    .color(TEXT_DIM),
                );
                for s in report.suggestions.iter().take(30) {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(ellipsize(&s.item.name, 50))
                                    .size(11.5)
                                    .color(TEXT),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "→ {} · {}",
                                    s.zone_title, s.reason
                                ))
                                .size(9.5)
                                .color(TEXT_DIM),
                            );
                        });
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui.small_button("Verschieben").clicked() {
                                    action = Some(CleanupAction::MoveToZone {
                                        path: s.item.path.clone(),
                                        zone: s.zone,
                                    });
                                }
                                if ui.small_button("Öffnen").clicked() {
                                    action = Some(CleanupAction::Show(s.item.path.clone()));
                                }
                            },
                        );
                    });
                }
                if report.suggestions.len() > 1
                    && ui.button("Alle Vorschläge übernehmen").clicked()
                {
                    action = Some(CleanupAction::ApplySuggestions(
                        report
                            .suggestions
                            .iter()
                            .map(|s| (s.item.path.clone(), s.zone))
                            .collect(),
                    ));
                }
            });
        }

        if !report.empty_boxes.is_empty() {
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("Leere Boxen ({})", report.empty_boxes.len()))
                        .size(13.0)
                        .strong()
                        .color(TEXT),
                );
                for (id, title) in &report.empty_boxes {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(title).size(11.5).color(TEXT));
                        if ui.small_button("Entfernen").clicked() {
                            action = Some(CleanupAction::RemoveEmptyZone(*id));
                        }
                    });
                }
            });
        }

        if report.unassigned.len() > report.suggestions.len()
            && !report.unassigned.is_empty()
        {
            ui.add_space(10.0);
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Desktop-Symbole ohne Vorschlag ({})",
                        report.unassigned.len() - report.suggestions.len()
                    ))
                    .size(13.0)
                    .strong()
                    .color(TEXT),
                );
                ui.label(
                    egui::RichText::new(
                        "Für diese Symbole passt keine Regel und kein Box-Titel. \
                         Lege eine passende Box an oder ergänze eine Regel.",
                    )
                    .size(11.0)
                    .color(TEXT_DIM),
                );
                for it in report.unassigned.iter().take(20) {
                    if report.suggestions.iter().any(|s| s.item.path == it.path) {
                        continue;
                    }
                    ui.label(
                        egui::RichText::new(format!("· {}", ellipsize(&it.name, 64)))
                            .size(10.5)
                            .color(TEXT_DIM),
                    );
                }
            });
        }

        ui.add_space(12.0);
        self.cleanup_threshold_card(ui);
        ui.add_space(8.0);
        self.cleanup_ai_hint(ui);
        self.cleanup_report = Some(report);
        if let Some(a) = action {
            self.apply_cleanup_action(a);
        }
    }

    fn cleanup_threshold_card(&mut self, ui: &mut egui::Ui) {
        let mut settings = self.ws.settings.clone();
        let mut changed = false;
        card(ui, |ui| {
            ui.label(
                egui::RichText::new("Aufräum-Schwellen")
                    .size(13.0)
                    .strong()
                    .color(TEXT),
            );
            ui.label(
                egui::RichText::new(
                    "Diese Werte gelten beim nächsten Klick auf \u{201E}Desktop & Boxen prüfen\u{201C}.",
                )
                .size(11.0)
                .color(TEXT_DIM),
            );
            ui.horizontal_wrapped(|ui| {
                ui.label("Älter als (Tage):");
                changed |= ui
                    .add(egui::DragValue::new(&mut settings.cleanup_age_days).clamp_range(1..=3650))
                    .changed();
                ui.label("Groß ab (MB):");
                changed |= ui
                    .add(egui::DragValue::new(&mut settings.cleanup_large_mb).clamp_range(1..=10240))
                    .changed();
            });
        });
        if changed {
            self.ws.settings = settings;
            self.persist();
        }
    }

    fn cleanup_ai_hint(&mut self, ui: &mut egui::Ui) {
        let enabled = self.ws.settings.ai_enabled;
        let model = self.ws.settings.ai_model.clone();
        let mut open_settings = false;
        let mut open_palette = false;
        card(ui, |ui| {
            ui.label(
                egui::RichText::new("KI-Assistent")
                    .size(13.0)
                    .strong()
                    .color(TEXT),
            );
            ui.label(
                egui::RichText::new(if enabled {
                    format!("Aktiv mit {model} - nur lokal, jede Aktion mit Vorschau.")
                } else {
                    "Aus (Standard). Die festen Befehle der Palette funktionieren trotzdem."
                        .to_string()
                })
                .size(11.0)
                .color(TEXT_DIM),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("KI-Einstellungen").clicked() {
                    open_settings = true;
                }
                if ui.button("Befehlspalette (Strg+K)").clicked() {
                    open_palette = true;
                }
            });
        });
        if open_settings {
            self.page = Page::Ai;
        }
        if open_palette {
            self.command_open = true;
            self.command_focus = true;
            self.command_text.clear();
            self.command_status.clear();
            self.command_preview = None;
        }
    }

    fn ai_page(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "KI-Assistent");
        ui.label(
            egui::RichText::new(
                "Optionaler lokaler Assistent für freie Formulierungen. Standardmäßig \
                 ausgeschaltet; ohne Modell bleibt die Befehlspalette bei den festen Befehlen. \
                 Es werden nur 127.0.0.1 oder localhost kontaktiert - keine Cloud, keine \
                 Telemetrie.",
            )
            .size(12.5)
            .color(TEXT_DIM),
        );
        ui.add_space(10.0);

        let mut settings = self.ws.settings.clone();
        let mut changed = false;
        card(ui, |ui| {
            ui.label(
                egui::RichText::new("Modell und Aktivierung")
                    .size(13.0)
                    .strong()
                    .color(TEXT),
            );
            changed |= ui
                .checkbox(
                    &mut settings.ai_enabled,
                    "Lokalen Assistenten aktivieren (Standard: aus)",
                )
                .changed();
            ui.add_space(6.0);
            ui.add_enabled_ui(settings.ai_enabled, |ui| {
                const PRESETS: [(&str, &str, &str); 3] = [
                    ("Sparmodus", "qwen3.5:0.8b", "ca. 1,2 GB, auch auf 4-GB-Rechnern"),
                    ("Balance", "qwen3.5:4b", "ca. 3,3-4,0 GB, besser im Deutschen"),
                    ("Qualität", "qwen3.5:9b", "ca. 6,6-7,6 GB, 16 GB RAM"),
                ];
                let current = PRESETS
                    .iter()
                    .find(|(_, model, _)| *model == settings.ai_model.as_str())
                    .map(|(name, _, desc)| format!("{name} - {desc}"))
                    .unwrap_or_else(|| "Eigenes Modell".to_string());
                ui.horizontal_wrapped(|ui| {
                    ui.label("Profil:");
                    egui::ComboBox::from_id_source("ai-model-preset")
                        .width(280.0)
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for (name, model, desc) in PRESETS {
                                if ui
                                    .selectable_value(
                                        &mut settings.ai_model,
                                        model.to_string(),
                                        format!("{name} - {desc}"),
                                    )
                                    .clicked()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Modell-Tag:");
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut settings.ai_model)
                                .hint_text("z. B. qwen3.5:0.8b")
                                .desired_width(220.0),
                        )
                        .changed();
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Ollama-Endpunkt:");
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut settings.ai_endpoint)
                                .hint_text("http://127.0.0.1:11434/api/chat")
                                .desired_width(320.0),
                        )
                        .changed();
                });
                ui.label(
                    egui::RichText::new(
                        "Der Modell-Tag ist frei wählbar; eigene lokale Ollama-Modelle funktionieren, \
                         solange sie JSON liefern. Cloud-Tags (*:cloud) werden abgelehnt. \
                         Empfehlung für langsame PCs: qwen3.5:0.8b.",
                    )
                    .size(10.5)
                    .color(TEXT_DIM),
                );
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Befehlspalette öffnen (Strg+K)").clicked() {
                    self.command_open = true;
                    self.command_focus = true;
                    self.command_text.clear();
                    self.command_status.clear();
                    self.command_preview = None;
                }
                if ui.button("Beispiel: Desktop sinnvoll sortieren").clicked() {
                    self.command_open = true;
                    self.command_focus = true;
                    self.command_text =
                        "erstelle sinnvolle boxen und sortiere meinen desktop".to_string();
                    self.command_status.clear();
                    self.command_preview = None;
                }
            });
        });
        if changed {
            self.ws.settings = settings;
            self.persist();
        }

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(
                egui::RichText::new("Schnellstart")
                    .size(13.0)
                    .strong()
                    .color(TEXT),
            );
            ui.label(
                egui::RichText::new(
                    "1. Ollama installieren und starten: ollama serve\n\
                     2. Sparmodell laden: ollama pull qwen3.5:0.8b\n\
                     3. Oben aktivieren und in der Befehlspalette testen.\n\
                     Für bessere deutsche Formulierungen: qwen3.5:4b.",
                )
                .size(11.0)
                .color(TEXT_DIM),
            );
        });
    }

    fn create_zone_named(&mut self, title: &str) -> Option<u64> {
        let (x, y) = self.free_spot(320.0, 300.0)?;
        let id = self.ws.next_id;
        self.ws.next_id += 1;
        let k = self.ws.zones.len();
        let mut z = Zone::new(id, title, x, y, 320.0, palette_color(k));
        z.items.clear();
        self.ws.zones.push(z);
        Some(id)
    }

    fn smart_desktop_groups(&self) -> Vec<(String, Vec<String>)> {
        smart_desktop_groups_for(&self.desk_icons, &self.ws)
    }

    fn auto_organize_desktop(&mut self, groups: Vec<(String, Vec<String>)>) -> (usize, usize) {
        self.refresh_desk_icons();
        let groups = if groups.is_empty() {
            self.smart_desktop_groups()
        } else {
            groups
        };
        let mut created = 0usize;
        let mut moved = 0usize;
        for (title, paths) in groups {
            let title = title.trim();
            if title.is_empty() || paths.is_empty() {
                continue;
            }
            let zone = match self
                .ws
                .zones
                .iter()
                .find(|z| z.portal.trim().is_empty() && z.title.eq_ignore_ascii_case(title))
            {
                Some(z) => z.id,
                None => {
                    let Some(id) = self.create_zone_named(title) else {
                        continue;
                    };
                    created += 1;
                    id
                }
            };
            for path in paths {
                if self.cleanup_move_to_zone(&path, zone) {
                    moved += 1;
                }
            }
        }
        self.persist();
        self.refresh_desk_icons();
        (created, moved)
    }

    fn cleanup_move_to_zone(&mut self, path: &str, zone: u64) -> bool {
        let mut item: Option<Item> = None;
        for z in &mut self.ws.zones {
            if let Some(pos) = z
                .items
                .iter()
                .position(|it| it.path.eq_ignore_ascii_case(path))
            {
                if z.id == zone {
                    return false;
                }
                item = Some(z.items.remove(pos));
                break;
            }
        }
        if item.is_none() {
            item = self
                .desk_icons
                .iter()
                .find(|it| it.path.eq_ignore_ascii_case(path))
                .cloned();
        }
        let Some(mut it) = item else {
            return false;
        };
        move_item_into_box(&mut it);
        if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == zone) {
            z.sort = SortKey::Manual;
            z.items.push(it);
            true
        } else {
            false
        }
    }

    fn apply_cleanup_action(&mut self, action: CleanupAction) {
        match action {
            CleanupAction::Show(path) => {
                reveal_in_explorer(&path);
            }
            CleanupAction::Recycle(paths) => {
                if paths.is_empty() {
                    return;
                }
                self.checkpoint();
                if recycle_paths(&paths) {
                    let set: HashSet<String> =
                        paths.iter().map(|p| p.to_lowercase()).collect();
                    for z in &mut self.ws.zones {
                        z.items.retain(|it| !set.contains(&it.path.to_lowercase()));
                    }
                    for dir in desktop_dirs() {
                        shell_refresh_dir(&dir);
                    }
                    self.persist();
                    self.refresh_desk_icons();
                    self.status = format!("{} Datei(en) in den Papierkorb verschoben", paths.len());
                } else {
                    self.status = "Papierkorb-Aktion abgebrochen oder fehlgeschlagen".to_string();
                }
                self.cleanup_report = Some(self.build_cleanup_report());
            }
            CleanupAction::RemoveMissing { zone, path } => {
                self.checkpoint();
                if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == zone) {
                    z.items.retain(|it| it.path != path);
                }
                self.persist();
                self.refresh_desk_icons();
                self.cleanup_report = Some(self.build_cleanup_report());
                self.status = "Fehlenden Eintrag aus der Box entfernt".to_string();
            }
            CleanupAction::RemoveEmptyZone(zone) => {
                self.checkpoint();
                self.ws.zones.retain(|z| z.id != zone);
                if self.sel_zone == Some(zone) {
                    self.sel_zone = None;
                }
                self.persist();
                self.cleanup_report = Some(self.build_cleanup_report());
                self.status = "Leere Box entfernt".to_string();
            }
            CleanupAction::RecoverOrphans(paths) => {
                self.checkpoint();
                let mut n = 0usize;
                for p in &paths {
                    let new_path = move_shortcut_back(p);
                    if new_path != *p {
                        n += 1;
                    }
                }
                self.refresh_desk_icons();
                self.cleanup_report = Some(self.build_cleanup_report());
                self.status = format!("{n} verwaiste Datei(en) auf den Desktop geholt");
            }
            CleanupAction::MoveToZone { path, zone } => {
                self.checkpoint();
                if self.cleanup_move_to_zone(&path, zone) {
                    self.persist();
                    self.refresh_desk_icons();
                    self.status = "Symbol in die Box verschoben".to_string();
                } else {
                    self.status = "Verschieben nicht möglich".to_string();
                }
                self.cleanup_report = Some(self.build_cleanup_report());
            }
            CleanupAction::ApplySuggestions(list) => {
                if list.is_empty() {
                    return;
                }
                self.checkpoint();
                let mut n = 0usize;
                for (path, zone) in list {
                    if self.cleanup_move_to_zone(&path, zone) {
                        n += 1;
                    }
                }
                self.persist();
                self.refresh_desk_icons();
                self.cleanup_report = Some(self.build_cleanup_report());
                self.status = format!("{n} Symbol(e) nach Vorschlag verschoben");
            }
        }
    }

    fn execute_command_plan(&mut self, plan: &CommandPlan) {
        let mut changed = false;
        let mut show_help = false;
        for action in &plan.actions {
            match action {
                PaletteAction::Search(q) => {
                    self.page = Page::Boxes;
                    self.tab = Tab::Box;
                    self.search = q.clone();
                }
                PaletteAction::DocumentSearch(q) => {
                    self.page = Page::Documents;
                    self.doc_query = q.clone();
                    self.start_documents_search_ui();
                }
                PaletteAction::SortZone { zone, key } => {
                    if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == *zone) {
                        sort_zone_items(z, *key);
                        changed = true;
                    }
                }
                PaletteAction::ToggleZone(zone) => {
                    if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == *zone) {
                        z.collapsed = !z.collapsed;
                        changed = true;
                    }
                }
                PaletteAction::ShowZone(zone) => {
                    self.page = Page::Boxes;
                    self.tab = Tab::Box;
                    self.sel_zone = Some(*zone);
                }
                PaletteAction::CreateBox(name) => {
                    if let Some(id) = self.create_zone_named(name) {
                        self.sel_zone = Some(id);
                        self.page = Page::Boxes;
                        self.tab = Tab::Box;
                        changed = true;
                    } else {
                        self.status = "Kein freier Platz für eine neue Box".to_string();
                    }
                }
                PaletteAction::RenameZone { zone, name } => {
                    if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == *zone) {
                        z.title = name.clone();
                        changed = true;
                    }
                }
                PaletteAction::OpenCleanup => {
                    self.page = Page::Cleanup;
                    self.cleanup_report = Some(self.build_cleanup_report());
                }
                PaletteAction::OpenAi => {
                    self.page = Page::Ai;
                }
                PaletteAction::AutoOrganize { groups } => {
                    self.checkpoint();
                    let (created, moved) = self.auto_organize_desktop(groups.clone());
                    changed = created > 0 || moved > 0;
                    self.status = format!(
                        "{moved} Symbol(e) sortiert, {created} neue Box(en)"
                    );
                }
                PaletteAction::Arrange => {
                    if self.arrange_boxes() {
                        changed = true;
                    }
                }
                PaletteAction::MoveItem { path, zone } => {
                    self.checkpoint();
                    if self.cleanup_move_to_zone(path, *zone) {
                        changed = true;
                    }
                }
                PaletteAction::Help => show_help = true,
            }
        }
        if changed {
            self.persist();
            self.refresh_desk_icons();
        }
        if show_help {
            self.command_status = palette_help_text().to_string();
        } else {
            self.command_status = format!("Ausgeführt: {}", plan.description);
        }
    }

    fn start_palette_command(&mut self) {
        let text = self.command_text.trim().to_string();
        if text.is_empty() {
            return;
        }
        // Frische Desktop-Symbole, damit "verschiebe <Name> nach <Box>"
        // auch direkt nach dem Ablegen funktioniert.
        self.refresh_desk_icons();
        match parse_builtin_command(&text, &self.ws, &self.desk_icons) {
            Ok(plan) => {
                self.command_status.clear();
                self.command_preview = Some(plan);
            }
            Err(err) => {
                if self.command_busy {
                    return;
                }
                if self.ws.settings.ai_enabled {
                    self.command_preview = None;
                    self.command_busy = true;
                    self.command_status = "Lokales Modell wird gefragt ...".to_string();
                    start_ai_request(&text, &self.ws, &self.desk_icons);
                } else {
                    self.command_status = err;
                }
            }
        }
    }

    fn poll_palette_ai(&mut self) {
        let Some(result) = take_ai_result() else {
            return;
        };
        self.command_busy = false;
        if !self.command_open {
            return;
        }
        match result {
            Ok(content) => match parse_ai_plan(&content, &self.ws, &self.desk_icons) {
                Ok(plan) => {
                    self.command_preview = Some(plan);
                    self.command_status =
                        "Vorschlag des lokalen Modells - bitte prüfen.".to_string();
                }
                Err(e) => self.command_status = e,
            },
            Err(e) => self.command_status = e,
        }
    }

    fn command_palette(&mut self, ctx: &egui::Context) {
        let toggle = ctx.input(|i| {
            (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::K)
        });
        if toggle {
            self.command_open = !self.command_open;
            if self.command_open {
                self.command_text.clear();
                self.command_focus = true;
                self.command_status.clear();
                self.command_preview = None;
            } else {
                self.command_preview = None;
                self.command_busy = false;
            }
        }
        if !self.command_open {
            return;
        }

        let preview = self.command_preview.clone();
        let palette_w = ctx.available_rect().width().clamp(280.0, 600.0);
        let mut open = true;
        let mut submit = false;
        let mut execute = false;
        let mut cancel = false;
        egui::Window::new("Befehlspalette")
            .id(egui::Id::new("easydesk-command-palette"))
            .anchor(Align2::CENTER_TOP, [0.0, 90.0])
            .default_width(palette_w)
            .min_width(palette_w)
            .max_width(palette_w)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("Befehl (Strg+K)")
                        .size(11.0)
                        .color(TEXT_DIM),
                );
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.command_text)
                        .hint_text("z. B. sortiere Spiele nach Name")
                        .desired_width(f32::INFINITY),
                );
                if self.command_focus {
                    r.request_focus();
                    self.command_focus = false;
                }
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter && preview.is_some() {
                    // Zweites Enter bestätigt den Vorschlag.
                    execute = true;
                } else if r.lost_focus() && enter {
                    submit = true;
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Befehl ausführen").clicked() {
                        submit = true;
                    }
                    if self.command_busy {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("lokales Modell antwortet ...")
                                .size(10.5)
                                .color(TEXT_DIM),
                        );
                    }
                });
                if let Some(plan) = &preview {
                    ui.separator();
                    ui.label(
                        egui::RichText::new(&plan.description)
                            .size(12.5)
                            .strong()
                            .color(TEXT),
                    );
                    for a in &plan.actions {
                        ui.label(
                            egui::RichText::new(format!("· {}", a.label(&self.ws)))
                                .size(11.0)
                                .color(TEXT_DIM),
                        );
                    }
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        if ui.button("Ausführen").clicked() {
                            execute = true;
                        }
                        if ui.button("Verwerfen").clicked() {
                            cancel = true;
                        }
                    });
                }
                if !self.command_status.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(&self.command_status)
                            .size(10.5)
                            .color(TEXT_DIM),
                    );
                }
                if !self.ws.settings.ai_enabled {
                    ui.label(
                        egui::RichText::new(
                            "Tipp: Lokale KI unter Aufräumen → KI-Assistent aktivieren.",
                        )
                        .size(10.0)
                        .color(TEXT_DIM),
                    );
                }
                ui.collapsing("Befehle anzeigen", |ui| {
                    ui.label(
                        egui::RichText::new(palette_help_text())
                            .size(10.5)
                            .color(TEXT_DIM),
                    );
                });
            });
        if execute {
            if let Some(plan) = preview.clone() {
                self.command_preview = None;
                self.execute_command_plan(&plan);
                self.command_open = false;
            }
        } else if cancel {
            self.command_preview = None;
            self.command_status.clear();
        } else if submit {
            self.command_preview = None;
            self.start_palette_command();
        }
        if !open {
            self.command_open = false;
            self.command_preview = None;
        }
    }

    fn organization_tab(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Box-Regeln");
        ui.label(
            egui::RichText::new(
                "Regeln ordnen Desktop-Symbole und vorhandene Box-Einträge automatisch passenden Boxen zu.",
            )
            .size(12.5)
            .color(TEXT_DIM),
        );
        ui.add_space(8.0);

        let zone_titles: Vec<String> = self.ws.zones.iter().map(|z| z.title.clone()).collect();
        card(ui, |ui| {
            ui.label(egui::RichText::new("Zuletzt verwendete Typen").size(11.5).color(TEXT_DIM));
            ui.horizontal_wrapped(|ui| {
                for (name, color) in [
                    ("Anwendungen", Color32::from_rgb(90, 120, 200)),
                    ("Ordner", Color32::from_rgb(214, 178, 92)),
                    ("Dokumente", Color32::from_rgb(90, 170, 220)),
                    ("Bilder", Color32::from_rgb(200, 100, 160)),
                    ("Videos", Color32::from_rgb(180, 90, 90)),
                    ("Musik", Color32::from_rgb(200, 120, 180)),
                    ("Archive", Color32::from_rgb(150, 150, 170)),
                    ("Weblinks", Color32::from_rgb(90, 170, 170)),
                ] {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(r, Rounding::same(2.0), color);
                    ui.label(egui::RichText::new(name).size(11.0).color(TEXT));
                }
            });
        });

        ui.add_space(12.0);
        card(ui, |ui| {
            ui.label(egui::RichText::new("Regeln").size(13.0).color(TEXT));
            ui.add_space(4.0);
            let mut remove = None;
            for i in 0..self.ws.rules.len() {
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_source(("kind", i))
                        .width(120.0)
                        .selected_text(self.ws.rules[i].kind.label())
                        .show_ui(ui, |ui| {
                            for k in RuleKind::ALL {
                                ui.selectable_value(&mut self.ws.rules[i].kind, k, k.label());
                            }
                        });
                    ui.add(
                        egui::TextEdit::singleline(&mut self.ws.rules[i].pattern)
                            .hint_text("Muster, z. B. pdf")
                            .desired_width(150.0),
                    );
                    ui.label("nach");
                    egui::ComboBox::from_id_source(("target", i))
                        .width(150.0)
                        .selected_text(if self.ws.rules[i].target.is_empty() {
                            "Box wählen".to_string()
                        } else {
                            self.ws.rules[i].target.clone()
                        })
                        .show_ui(ui, |ui| {
                            for title in &zone_titles {
                                ui.selectable_value(
                                    &mut self.ws.rules[i].target,
                                    title.clone(),
                                    title,
                                );
                            }
                        });
                    if ui.small_button("x").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                self.ws.rules.remove(i);
                self.persist();
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Regel hinzufügen").clicked() {
                    self.ws.rules.push(Rule::new(RuleKind::Extension));
                    self.persist();
                }
                if ui.button("Regeln jetzt anwenden").clicked() {
                    let n = apply_rules(&mut self.ws);
                    self.persist();
                    self.status = format!("{n} Einträge nach Regeln verschoben");
                }
            });
        });

        ui.add_space(12.0);
        card(ui, |ui| {
            ui.label(
                egui::RichText::new("Regel-Vorschau")
                    .size(13.0)
                    .strong()
                    .color(TEXT),
            );
            if self.ws.rules.is_empty() {
                ui.label(
                    egui::RichText::new("Noch keine Regeln angelegt.")
                        .size(10.5)
                        .color(TEXT_DIM),
                );
            } else {
                let items: Vec<&Item> = self
                    .ws
                    .zones
                    .iter()
                    .flat_map(|z| z.items.iter())
                    .chain(self.desk_icons.iter())
                    .collect();
                for rule in &self.ws.rules {
                    let hits: Vec<&Item> =
                        items.iter().copied().filter(|it| rule.matches(it)).collect();
                    ui.label(
                        egui::RichText::new(format!(
                            "{} \u{201E}{}\u{201C} \u{2192} {}: {} Treffer",
                            rule.kind.label(),
                            rule.pattern,
                            if rule.target.trim().is_empty() {
                                "(keine Box)"
                            } else {
                                rule.target.as_str()
                            },
                            hits.len()
                        ))
                        .size(11.0)
                        .color(TEXT),
                    );
                    for hit in hits.iter().take(3) {
                        ui.label(
                            egui::RichText::new(format!("   \u{00B7} {}", hit.name))
                                .size(10.0)
                                .color(TEXT_DIM),
                        );
                    }
                }
            }
        });

        ui.add_space(12.0);
        let mut settings = self.ws.settings.clone();
        let mut changed = false;
        card(ui, |ui| {
            changed |= ui
                .checkbox(
                    &mut settings.show_counts,
                    "Anzahl der Symbole in den Titelleisten anzeigen",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut settings.keep_shortcut,
                    "Desktop-Verknüpfung nach Aktualisierung in der Box behalten",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut settings.notify_new,
                    "Benachrichtigen, wenn neue Symbole auf dem Desktop erscheinen",
                )
                .changed();
        });
        if changed {
            self.ws.settings = settings;
            self.persist();
        }
    }

    fn quick_actions_tab(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Schnelle Aktionen");
        ui.label(
            egui::RichText::new("Desktop-Symbole schnell ein- und ausblenden.")
                .size(12.5)
                .color(TEXT_DIM),
        );
        ui.add_space(10.0);
        let mut settings = self.ws.settings.clone();
        let mut changed = false;
        card(ui, |ui| {
            changed |= ui
                .checkbox(
                    &mut settings.double_click_hide,
                    "Doppelklick auf leeren Desktop: Symbole ein-/ausblenden",
                )
                .changed();
            changed |= ui
                .checkbox(&mut settings.show_on_start, "Symbole beim Start anzeigen")
                .changed();
            changed |= ui
                .checkbox(
                    &mut settings.hide_desktop_icons,
                    "Echte Desktop-Symbole ausblenden, solange die Boxen sie zeigen",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut settings.auto_import_new,
                    "Neue Desktop-Symbole automatisch in die Box 'Neue Symbole' aufnehmen",
                )
                .changed();
            changed |= ui
                .checkbox(&mut settings.autostart, "EasyDesk beim Windows-Start laden")
                .changed();
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Jederzeit schneller Zugriff auf Boxen").size(13.0).color(TEXT));
            ui.horizontal(|ui| {
                ui.label("Hotkey zeigen:");
                ui.add(
                    egui::TextEdit::singleline(&mut settings.hotkey_show)
                        .desired_width(110.0),
                );
                ui.label("Hotkey umschalten:");
                ui.add(
                    egui::TextEdit::singleline(&mut settings.hotkey_toggle)
                        .desired_width(110.0),
                );
            });
            ui.label(
                egui::RichText::new(
                    "Format: ALT/CTRL/SHIFT/WIN + Taste oder F1-F12. \
                     ALT+F für die Suche ist fest eingetragen.",
                )
                .size(10.5)
                .color(TEXT_DIM),
            );
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Andere Schnellaktionen").size(13.0).color(TEXT));
            changed |= ui
                .checkbox(
                    &mut settings.single_click_open,
                    "Elemente mit einem einzelnen Klick öffnen",
                )
                .changed();
            if settings.boxes_enabled {
                if ui.button("Boxen ausblenden").clicked() {
                    settings.boxes_enabled = false;
                    changed = true;
                    self.status = "Desktop-Boxen ausgeblendet".to_string();
                }
            } else if ui.button("Boxen einblenden").clicked() {
                settings.boxes_enabled = true;
                changed = true;
                self.status = "Desktop-Boxen eingeblendet".to_string();
            }
        });
        if changed {
            let hotkeys_changed = settings.hotkey_show != self.ws.settings.hotkey_show
                || settings.hotkey_toggle != self.ws.settings.hotkey_toggle;
            if hotkeys_changed {
                let n = tray::set_hotkeys(&settings.hotkey_show, &settings.hotkey_toggle);
                self.status = format!("{n} Hotkeys aktiv");
            }
            if settings.autostart != self.ws.settings.autostart {
                match set_autostart(settings.autostart) {
                    Ok(()) => {
                        self.status = if settings.autostart {
                            "Autostart aktiviert".to_string()
                        } else {
                            "Autostart entfernt".to_string()
                        };
                    }
                    Err(e) => self.status = format!("Autostart: {e}"),
                }
            }
            self.ws.settings = settings;
            self.persist();
        }
    }

    fn layout_tab(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Layout");
        ui.label(
            egui::RichText::new("Auflösungswechsel, Anordnung, Raster und Snapshots.")
                .size(12.5)
                .color(TEXT_DIM),
        );
        ui.add_space(10.0);
        let mut settings = self.ws.settings.clone();
        let mut changed = false;
        card(ui, |ui| {
            for mode in ResolutionMode::ALL {
                if ui
                    .radio(settings.resolution_mode == mode, mode.label())
                    .clicked()
                {
                    settings.resolution_mode = mode;
                    changed = true;
                }
            }
            ui.separator();
            changed |= ui
                .checkbox(
                    &mut settings.avoid_icons,
                    "Automatisch vermeiden, dass Boxen Desktop-Symbole verdecken",
                )
                .changed();
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "Aktuelles Schema: {}  \u{00B7}  {} gespeichert",
                    if self.current_resolution.is_empty() {
                        "..."
                    } else {
                        &self.current_resolution
                    },
                    self.ws.zone_layouts.len()
                ))
                .size(10.5)
                .color(TEXT_DIM),
            );
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(egui::RichText::new("Anordnung und Abstände").size(13.0).color(TEXT));
            changed |= ui
                .checkbox(&mut settings.auto_arrange_boxes, "Boxen beim Wechsel in einer Reihe anordnen")
                .changed();
            changed |= ui
                .checkbox(
                    &mut settings.keep_box_size,
                    "Manuelle Boxhöhe beibehalten (sonst automatisch an Inhalt anpassen)",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut settings.snap,
                    "Boxen am Raster einrasten (Schrittweite in Pixeln)",
                )
                .changed();
            changed |= ui
                .add(
                    egui::Slider::new(&mut settings.snap_step, 4.0..=64.0)
                        .text("Rasterweite")
                        .suffix(" px"),
                )
                .changed();
            let icon_changed = ui
                .add(
                    egui::Slider::new(&mut settings.icon, 24.0..=96.0)
                        .text("Symbolgröße")
                        .suffix(" px"),
                )
                .changed();
            let label_changed = ui
                .add(
                    egui::Slider::new(&mut settings.label_size, 7.0..=22.0)
                        .text("Beschriftungsgröße")
                        .suffix(" pt"),
                )
                .changed();
            changed |= icon_changed || label_changed;
            if icon_changed || label_changed {
                // Feste Boxhöhen aufheben, damit die Boxen mit der neuen
                // Symbol-/Schriftgröße wieder automatisch passen.
                for z in &mut self.ws.zones {
                    z.h = 0.0;
                }
            }
            ui.add_space(8.0);
            if ui
                .button("Boxen jetzt überlappungsfrei anordnen")
                .clicked()
            {
                if self.arrange_boxes() {
                    self.persist();
                }
            }
        });
        if changed {
            self.ws.settings = settings;
            self.persist();
        }

        ui.add_space(12.0);
        section_title(ui, "Snapshot");
        ui.label(
            egui::RichText::new(
                "Sichern Sie den Desktop und die Einstellungen von Boxen. \
                 Ein Schnappschuss lässt sich jederzeit wiederherstellen.",
            )
            .size(12.0)
            .color(TEXT_DIM),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.snapshot_name)
                    .hint_text("Name des Schnappschusses")
                    .desired_width(280.0),
            );
            if ui
                .add(
                    egui::Button::new("Schnappschuss erstellen")
                        .fill(PURPLE)
                        .rounding(Rounding::same(6.0)),
                )
                .clicked()
            {
                let name = if self.snapshot_name.trim().is_empty() {
                    format!("Schnappschuss {}", self.ws.snapshots.len() + 1)
                } else {
                    self.snapshot_name.trim().to_string()
                };
                if self.ws.create_snapshot(&name, "Manuell") {
                    self.snapshot_name.clear();
                    self.persist();
                    self.status = format!("Schnappschuss '{name}' erstellt");
                }
            }
        });
        ui.add_space(8.0);

        let mut restore = None;
        let mut delete = None;
        card(ui, |ui| {
            if self.ws.snapshots.is_empty() {
                ui.label(
                    egui::RichText::new("Noch keine Schnappschüsse vorhanden.")
                        .size(11.5)
                        .color(TEXT_DIM),
                );
            }
            for (i, snap) in self.ws.snapshots.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&snap.name).size(12.5).color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Löschen").clicked() {
                            delete = Some(i);
                        }
                        if ui.small_button("Wiederherstellen").clicked() {
                            restore = Some(i);
                        }
                        ui.label(
                            egui::RichText::new(format!(
                                "{}  \u{00B7}  {}  \u{00B7}  {}",
                                snap.date, snap.kind, snap.view
                            ))
                            .size(10.5)
                            .color(TEXT_DIM),
                        );
                    });
                });
                ui.separator();
            }
        });
        if let Some(i) = restore {
            if self.ws.restore_snapshot(i) {
                self.sel_zone = self.ws.zones.first().map(|z| z.id);
                self.persist();
                self.status = "Schnappschuss wiederhergestellt".to_string();
            }
        }
        if let Some(i) = delete {
            if i < self.ws.snapshots.len() {
                self.ws.snapshots.remove(i);
                self.persist();
            }
        }
    }

    fn fill_portal(&mut self, idx: usize) {
        let path = match self.ws.zones.get(idx) {
            Some(z) if !z.portal.trim().is_empty() => z.portal.trim().to_string(),
            _ => return,
        };
        match scan_folder(&path) {
            Ok(items) => {
                let n = items.len();
                if let Some(z) = self.ws.zones.get_mut(idx) {
                    z.items = items;
                    z.sort = SortKey::Name;
                }
                self.persist();
                self.status = format!("{n} Einträge aus {path} übernommen");
            }
            Err(e) => {
                self.status = format!("Ordner-Portal: {e}");
            }
        }
    }

    fn refresh_portals(&mut self) {
        if self.shot_path.is_some() {
            return;
        }
        let mut changed = false;
        for idx in 0..self.ws.zones.len() {
            let path = self.ws.zones[idx].portal.trim().to_string();
            if path.is_empty() {
                continue;
            }
            let items = match scan_folder(&path) {
                Ok(items) => items,
                Err(_) => continue,
            };
            let same = self.ws.zones[idx].items.len() == items.len()
                && self.ws.zones[idx]
                    .items
                    .iter()
                    .zip(items.iter())
                    .all(|(a, b)| a.path.eq_ignore_ascii_case(&b.path));
            if !same {
                self.ws.zones[idx].items = items;
                self.ws.zones[idx].sort = SortKey::Name;
                changed = true;
            }
        }
        if changed {
            self.persist();
        }
    }

    fn refresh_new_desktop_items(&mut self) {
        if self.shot_path.is_some() || desk::itop_running() {
            return;
        }
        let dirs: Vec<String> = desktop_dirs()
            .iter()
            .map(|d| d.to_string_lossy().to_lowercase())
            .collect();
        let mut pruned = false;
        for z in &mut self.ws.zones {
            let before = z.items.len();
            z.items.retain(|it| {
                let p = it.path.to_lowercase();
                let on_desktop = dirs.iter().any(|d| p.starts_with(d));
                !on_desktop || std::path::Path::new(&it.path).exists()
            });
            if z.items.len() != before {
                pruned = true;
            }
        }
        if pruned {
            self.persist();
        }
        if !self.ws.settings.auto_import_new {
            return;
        }
        // Erste Beobachtung: bestehende Desktop-Symbole gelten als gesehen.
        // Sonst würde ein leerer seen_paths-Puffer beim Start den kompletten
        // Desktop in "Neue Symbole" verschieben.
        if self.ws.seen_paths.is_empty() {
            let mut baseline = Vec::new();
            for dir in desktop_dirs() {
                if let Ok(items) = scan_folder(&dir.to_string_lossy()) {
                    baseline.extend(items.into_iter().map(|it| it.path));
                }
            }
            if !baseline.is_empty() {
                self.ws.seen_paths = baseline;
                self.persist();
                return;
            }
        }
        let mut known: HashSet<String> = HashSet::new();
        for z in &self.ws.zones {
            for it in &z.items {
                known.insert(it.path.to_lowercase());
            }
        }
        let mut seen: HashSet<String> = self
            .ws
            .seen_paths
            .iter()
            .map(|p| p.to_lowercase())
            .collect();
        let mut fresh = Vec::new();
        for dir in desktop_dirs() {
            let dir = dir.to_string_lossy().to_string();
            if let Ok(items) = scan_folder(&dir) {
                for it in items {
                    let key = it.path.to_lowercase();
                    if known.contains(&key) || !seen.insert(key) {
                        continue;
                    }
                    // Ordner bleiben auf dem Desktop: Sie können nicht
                    // verlustfrei verschoben werden, ohne Verknüpfungen zu
                    // zerstören. Der Nutzer kann sie bewusst in eine Box ziehen.
                    if std::path::Path::new(&it.path).is_dir() {
                        continue;
                    }
                    fresh.push(it);
                }
            }
        }
        if fresh.is_empty() {
            return;
        }
        let id = match self
            .ws
            .zones
            .iter()
            .find(|z| z.title.eq_ignore_ascii_case("Neue Symbole"))
            .map(|z| z.id)
        {
            Some(id) => id,
            None => {
                let Some((x, y)) = self.free_spot(320.0, 300.0) else {
                    return;
                };
                let id = self.ws.next_id;
                self.ws.next_id += 1;
                let k = self.ws.zones.len();
                self.ws.zones.push(Zone::new(
                    id,
                    "Neue Symbole",
                    x,
                    y,
                    320.0,
                    palette_color(k),
                ));
                id
            }
        };
        self.checkpoint();
        for it in &mut fresh {
            move_item_into_box(it);
        }
        let n = fresh.len();
        let fresh_paths: Vec<String> = fresh
            .iter()
            .map(|it| it.path.to_lowercase())
            .collect();
        if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
            z.items.extend(fresh);
            z.sort = SortKey::Name;
        }
        self.ws.seen_paths.extend(fresh_paths);
        self.ws.seen_paths.sort();
        self.ws.seen_paths.dedup();
        self.persist();
        self.status = format!("{n} neue Desktop-Symbole aufgenommen");
    }

    /// Liest den echten Desktop und legt neue Einträge in die Box "Desktop".
    /// Bereits vorhandene Pfade werden nicht doppelt aufgenommen.
    fn import_desktop(&mut self) -> usize {
        if self.shot_path.is_some() {
            return 0;
        }
        let mut dirs: Vec<std::path::PathBuf> = Vec::new();
        if let Some(home) = std::env::var_os("USERPROFILE") {
            let home = std::path::PathBuf::from(home);
            dirs.push(home.join("Desktop"));
            dirs.push(home.join("OneDrive").join("Desktop"));
        }
        if let Some(public) = std::env::var_os("PUBLIC") {
            dirs.push(std::path::PathBuf::from(public).join("Desktop"));
        }

        let mut seen: HashSet<String> = HashSet::new();
        for z in &self.ws.zones {
            for it in &z.items {
                seen.insert(it.path.to_lowercase());
            }
        }
        let mut fresh: Vec<Item> = Vec::new();
        for dir in dirs {
            let rd = match std::fs::read_dir(&dir) {
                Ok(rd) => rd,
                Err(_) => continue,
            };
            for entry in rd.flatten() {
                let path = entry.path();
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                if name.is_empty() || name.starts_with('.') {
                    continue;
                }
                // Ordner bleiben auf dem Desktop; nur Dateien/Verknüpfungen
                // werden in die Box-Ablage verschoben.
                if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    continue;
                }
                #[cfg(target_os = "windows")]
                {
                    use std::os::windows::fs::MetadataExt;
                    if let Ok(meta) = entry.metadata() {
                        let attrs = meta.file_attributes();
                        if attrs & 0x2 != 0 || attrs & 0x4 != 0 {
                            continue; // versteckt oder Systemdatei
                        }
                    }
                }
                let key = path.to_string_lossy().to_lowercase();
                if seen.contains(&key) {
                    continue;
                }
                seen.insert(key);
                fresh.push(item_from_path(&path));
            }
        }
        if fresh.is_empty() {
            return 0;
        }
        // Undo-Punkt setzen, bevor Boxen und Dateien verändert werden.
        self.checkpoint();
        // Eingelesene Elemente physisch vom Desktop in die Box-Ablage
        // verschieben. Sonst erscheinen sie gleichzeitig in der Box und auf
        // dem echten Desktop.
        for it in &mut fresh {
            move_item_into_box(it);
        }
        // Wenn noch die unveränderte Beispielanordnung geladen ist, räumen
        // wir sie beim ersten echten Import weg. So bleiben keine Attrappen
        // neben den echten Desktop-Symbolen stehen.
        let is_demo_path = |p: &str| {
            p.starts_with(r"C:\Users\Public\")
                || p.eq_ignore_ascii_case(r"C:\Windows\explorer.exe")
                || p.eq_ignore_ascii_case(r"C:\Windows\System32\notepad.exe")
                || p.eq_ignore_ascii_case(r"C:\Windows\System32\calc.exe")
        };
        let all_demo = !self.ws.zones.is_empty()
            && self
                .ws
                .zones
                .iter()
                .all(|z| z.items.iter().all(|it| is_demo_path(&it.path)));
        if all_demo {
            self.ws.zones.clear();
        }
        let count = fresh.len();
        let fresh_paths: Vec<String> = fresh
            .iter()
            .map(|it| it.path.to_lowercase())
            .collect();
        let mut groups: std::collections::HashMap<&'static str, Vec<Item>> =
            std::collections::HashMap::new();
        for it in fresh {
            groups.entry(category_for(&it)).or_default().push(it);
        }
        let order = [
            "Anwendungen",
            "Ordner",
            "Dokumente",
            "Bilder",
            "Videos",
            "Musik",
            "Archive",
            "Programme",
            "Weblinks",
            "Sonstiges",
        ];
        let mut first_id = None;
        for name in order {
            let items = match groups.remove(name) {
                Some(items) if !items.is_empty() => items,
                _ => continue,
            };
            // Große Kategorien auf mehrere Boxen verteilen, damit keine Box
            // höher als der Bildschirm wird. 12 Symbole = 4 Reihen a 3.
            let chunks: Vec<Vec<Item>> = items.chunks(12).map(|c| c.to_vec()).collect();
            let many = chunks.len() > 1;
            for (ci, chunk) in chunks.into_iter().enumerate() {
                let title = if many {
                    format!("{} {}", name, ci + 1)
                } else {
                    name.to_string()
                };
                let id = match self
                    .ws
                    .zones
                    .iter()
                    .find(|z| z.title.eq_ignore_ascii_case(&title))
                    .map(|z| z.id)
                {
                    Some(id) => id,
                    None => {
                        let Some((x, y)) = self.free_spot(320.0, 300.0) else {
                            continue;
                        };
                        let id = self.ws.next_id;
                        self.ws.next_id += 1;
                        let k = self.ws.zones.len();
                        self.ws
                            .zones
                            .push(Zone::new(id, &title, x, y, 320.0, palette_color(k)));
                        id
                    }
                };
                if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                    z.items.extend(chunk);
                }
                if first_id.is_none() {
                    first_id = Some(id);
                }
            }
        }
        if let Some(id) = first_id {
            self.sel_zone = Some(id);
        }
        self.ws.seen_paths.extend(fresh_paths);
        self.ws.seen_paths.sort();
        self.ws.seen_paths.dedup();
        self.clamp_zones(self.last_ppp.max(1.0));
        self.persist();
        self.refresh_desk_icons();
        count
    }

    /// Ordnet alle Boxen fließend im Arbeitsbereich an, ohne dass sie sich
    /// überlagern. Jede Box bekommt ihre tatsächliche Breite/Höhe.
    fn arrange_boxes(&mut self) -> bool {
        let ppp = self.last_ppp.max(1.0);
        let (wl, wt, wr, _wb) = monitor_work_area(10.0, 10.0, ppp);
        let gap = 16.0f32;
        let widgets: Vec<(f32, f32, f32, f32)> = desk::widget_rects(ppp)
            .into_iter()
            .map(|(_, x, y, w, h)| {
                (
                    x as f32 / ppp,
                    y as f32 / ppp,
                    w as f32 / ppp,
                    h as f32 / ppp,
                )
            })
            .collect();
        let sizes: Vec<(u64, f32, f32)> = self
            .ws
            .zones
            .iter()
            .map(|z| {
                let locked = z.private && !self.unlocked.contains(&z.id);
                let zl = self.layout_of(z, locked);
                (z.id, z.w, zl.rect.height())
            })
            .collect();
        let mut x = wl + gap;
        let mut y = wt + gap;
        let mut row_h = 0.0f32;
        let mut changed = false;
        for (id, w, h) in sizes {
            if x + w > wr - gap && x > wl + gap {
                x = wl + gap;
                y += row_h + gap;
                row_h = 0.0;
            }
            let mut guard = 0;
            while widgets
                .iter()
                .any(|r| rects_overlap_f((x, y, w, h), *r))
                && guard < 200
            {
                x += w + gap;
                if x + w > wr - gap {
                    x = wl + gap;
                    y += row_h.max(h) + gap;
                    row_h = 0.0;
                }
                guard += 1;
            }
            if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == id) {
                if (z.x - x).abs() > 0.5 || (z.y - y).abs() > 0.5 {
                    z.x = x;
                    z.y = y;
                    changed = true;
                }
            }
            x += w + gap;
            row_h = row_h.max(h);
        }
        changed
    }

    fn clamp_zones(&mut self, ppp: f32) -> bool {
        let settings = self.ws.settings.clone();
        let mut changed = false;
        for z in &mut self.ws.zones {
            let (wl, wt, wr, wb) = monitor_work_area(z.x, z.y, ppp);
            let cols = z.cols(&settings).max(1);
            let rows = ((z.items.len() as f32) / (cols as f32)).ceil() as i32;
            let (_, cell_h) = z.cell(&settings);
            let auto_h = if z.items.is_empty() {
                140.0
            } else {
                30.0 + 8.0 + rows as f32 * cell_h + 8.0
            };
            let max_w = (wr - wl).max(180.0);
            let max_h = (wb - wt).max(60.0);
            let nw = z.w.clamp(180.0, max_w);
            let manual_h = if z.h > 0.0 {
                Some(z.h.clamp(60.0, max_h))
            } else {
                None
            };
            let h = if z.collapsed {
                30.0
            } else {
                manual_h.unwrap_or(auto_h)
            };
            let nx = z.x.clamp(wl, (wr - nw).max(wl));
            let ny = z.y.clamp(wt, (wb - h.min(max_h)).max(wt));
            let manual_changed = manual_h.map_or(false, |mh| (z.h - mh).abs() > 0.5);
            if (z.x - nx).abs() > 0.5
                || (z.y - ny).abs() > 0.5
                || (z.w - nw).abs() > 0.5
                || manual_changed
            {
                z.x = nx;
                z.y = ny;
                z.w = nw;
                if let Some(mh) = manual_h {
                    z.h = mh;
                }
                changed = true;
            }
        }
        // Gespeicherte Layouts können sich überlagern. Dann einmal
        // überlappungsfrei anordnen; das ist die einzige Stelle, an der
        // bestehende Boxen automatisch verschoben werden.
        let rects: Vec<(u64, String, Rect)> = self
            .ws
            .zones
            .iter()
            .map(|z| (z.id, z.tab_group.trim().to_string(), self.layout_of(z, false).rect))
            .collect();
        let mut overlap = false;
        'outer: for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                let (id_a, group_a, a) = &rects[i];
                let (id_b, group_b, b) = &rects[j];
                if id_a == id_b
                    || (!group_a.is_empty() && group_a.eq_ignore_ascii_case(group_b))
                {
                    continue;
                }
                if rects_overlap_f(
                    (a.left(), a.top(), a.width(), a.height()),
                    (b.left(), b.top(), b.width(), b.height()),
                ) {
                    overlap = true;
                    break 'outer;
                }
            }
        }
        if !overlap {
            let widgets: Vec<(f32, f32, f32, f32)> = desk::widget_rects(ppp)
                .into_iter()
                .map(|(_, x, y, w, h)| {
                    (
                        x as f32 / ppp,
                        y as f32 / ppp,
                        w as f32 / ppp,
                        h as f32 / ppp,
                    )
                })
                .collect();
            'widgets: for z in &self.ws.zones {
                let r = self.layout_of(z, false).rect;
                for widget in &widgets {
                    if rects_overlap_f(
                        (r.left(), r.top(), r.width(), r.height()),
                        *widget,
                    ) {
                        overlap = true;
                        break 'widgets;
                    }
                }
            }
        }
        if overlap {
            self.arrange_boxes();
            changed = true;
        }
        changed
    }

    fn save_current_layout(&mut self, key: &str) {
        let layouts: Vec<ZoneLayout> = self
            .ws
            .zones
            .iter()
            .map(|z| ZoneLayout {
                id: z.id,
                x: z.x,
                y: z.y,
                w: z.w,
                h: z.h,
            })
            .collect();
        self.ws.zone_layouts.insert(key.to_string(), layouts);
    }

    fn apply_layout(&mut self, key: &str, ppp: f32) -> bool {
        let layouts = match self.ws.zone_layouts.get(key).cloned() {
            Some(v) => v,
            None => return false,
        };
        for l in layouts {
            if let Some(z) = self.ws.zones.iter_mut().find(|z| z.id == l.id) {
                z.x = l.x;
                z.y = l.y;
                z.w = l.w;
                z.h = l.h;
            }
        }
        self.clamp_zones(ppp);
        true
    }

    fn update_resolution_layout(&mut self, ppp: f32) -> bool {
        if self.ws.settings.resolution_mode != ResolutionMode::SavePerResolution {
            return false;
        }
        let key = screen_key(ppp);
        if self.current_resolution.is_empty() {
            self.current_resolution = key.clone();
            if !self.apply_layout(&key, ppp) {
                self.save_current_layout(&key);
            }
            if self.ws.settings.auto_arrange_boxes {
                self.arrange_boxes();
            }
            return true;
        }
        if self.current_resolution != key {
            let old = self.current_resolution.clone();
            self.save_current_layout(&old);
            self.current_resolution = key.clone();
            if !self.apply_layout(&key, ppp) {
                self.save_current_layout(&key);
            }
            if self.ws.settings.auto_arrange_boxes {
                self.arrange_boxes();
            }
            return true;
        }
        false
    }

    fn selected_zone(&self) -> Option<u64> {
        self.sel_zone
            .filter(|id| self.ws.zones.iter().any(|z| z.id == *id))
            .or_else(|| self.ws.zones.first().map(|z| z.id))
    }

    fn render_desktop_mode(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("EasyDesk");
                ui.separator();
                if ui.button("Neue Zone").clicked() {
                    self.new_zone();
                }
                if ui.button("Einstellungen").clicked() {
                    self.desktop_mode = false;
                    self.page = Page::Boxes;
                    self.tab = Tab::Box;
                }
                if ui.button("Speichern").clicked() {
                    self.persist();
                    self.status = format!("Gespeichert: {}", data_file().display());
                }
                ui.separator();
                ui.label("Suche:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(200.0)
                        .hint_text("Symbolname"),
                );
                if !self.search.is_empty() && ui.button("\u{2715}").clicked() {
                    self.search.clear();
                }
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!(
                        "{} Zonen \u{00B7} {} Symbole",
                        self.ws.zones.len(),
                        self.ws.zones.iter().map(|z| z.items.len()).sum::<usize>()
                    ));
                });
            });
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let (resp, painter) =
                    ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
                let rect = resp.rect;
                let ls = self.layouts();
                self.handle_input(&resp, ctx, &ls);

                let dropped = ctx.input(|i| i.raw.dropped_files.clone());
                if !dropped.is_empty() {
                    let p = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());
                    let target = ls
                        .iter()
                        .rev()
                        .find(|zl| zl.rect.contains(p))
                        .map(|zl| (zl.id, zl.locked));
                    let zid: Option<u64> = match target {
                        Some((id, false)) => Some(id),
                        Some((_, true)) => {
                            self.status = "Zone ist gesperrt".to_string();
                            None
                        }
                        None => {
                            self.new_zone();
                            self.ws.zones.last().map(|z| z.id)
                        }
                    };
                    let mut n = 0;
                    if let Some(zid) = zid {
                        for f in dropped {
                            if let Some(path) = f.path {
                                if let Some(z) = self.zone_mut(zid) {
                                    z.items.push(item_from_path(&path));
                                    n += 1;
                                }
                            }
                        }
                    }
                    if n > 0 {
                        self.status = format!("{} Einträge abgelegt", n);
                        self.persist();
                    }
                }

                let ls2 = self.layouts();
                self.paint(ui, &painter, rect, &ls2, ctx);
            });
    }

    fn screenshot_tick(&mut self, ctx: &egui::Context) {
        let path = match &self.shot_path {
            Some(p) => p.clone(),
            None => return,
        };
        if self.shot_done {
            return;
        }
        self.frames += 1;
        if self.frames == 120 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            if let egui::Event::Screenshot { image, .. } = e {
                match save_png(&path, &image) {
                    Ok(_) => {
                        println!("screenshot written: {} ({}x{})", path, image.width(), image.height());
                        self.shot_done = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(err) => {
                        eprintln!("screenshot write failed: {err}");
                        std::process::exit(3);
                    }
                }
            }
        }
        if self.frames > 300 {
            eprintln!("screenshot: no image from the backend after 300 frames");
            std::process::exit(2);
        }
        ctx.request_repaint();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let _ = UI_CTX.set(ctx.clone());
        static ICON_ONCE: std::sync::Once = std::sync::Once::new();
        ICON_ONCE.call_once(|| {
            tray::set_main_icon();
            tray::disable_minimize();
        });
        self.last_ppp = ctx.pixels_per_point();
        self.ensure_window_fits(ctx);
        self.screenshot_tick(ctx);
        if self.shot_path.is_none() {
            let undo = ctx.input(|i| {
                (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::Z)
            });
            if undo {
                self.undo_last();
            }
            let redo = ctx.input(|i| {
                (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::Y)
            });
            if redo {
                self.redo_last();
            }
            self.apply_box_actions(ctx);
            self.apply_icon_moves();
            self.apply_icon_transfers();
            self.apply_desk_to_box();
            self.apply_eject();
            self.apply_multi_moves();
            self.apply_folder_drops();
            if desk::take_remove_selected() {
                self.remove_selected();
            }
            for (kind, x, y) in desk::take_widget_moves() {
                let ppp = self.last_ppp.max(1.0);
                let mut v = self.ws.settings.widget_pos.clone();
                v.resize(4, (0.0, 0.0));
                v[(kind as usize).min(3)] = (x as f32 / ppp, y as f32 / ppp);
                self.ws.settings.widget_pos = v;
                self.persist();
            }
        }

        if tray::take_quit() {
            if self.drive_move_busy {
                self.status =
                    "Duplikat-Aktion läuft noch. Bitte abwarten oder abbrechen.".to_string();
            } else {
                tray::remove();
                self.restore_items_on_exit();
                self.allow_exit = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if tray::take_focus_search() {
            self.page = Page::Boxes;
            self.tab = Tab::Box;
            self.search_focus = true;
        }
        if !self.hotkeys_applied {
            tray::set_hotkeys(
                &self.ws.settings.hotkey_show,
                &self.ws.settings.hotkey_toggle,
            );
            self.hotkeys_applied = true;
        }
        if self.auto_import_pending {
            self.auto_import_pending = false;
            let n = self.import_desktop();
            if n > 0 {
                self.status = format!("{n} Desktop-Symbole automatisch übernommen");
            }
        }
        if self.update_resolution_layout(ctx.pixels_per_point()) {
            self.persist();
        }
        if !self.zones_clamped {
            if self.clamp_zones(ctx.pixels_per_point()) {
                self.persist();
            }
            self.zones_clamped = true;
        }
        if !self.diagnosed {
            self.diagnosed = true;
            self.run_diagnostics();
        }
        if self
            .last_portal_refresh
            .map_or(true, |t| t.elapsed().as_secs() >= 3)
            && !self.allow_exit
        {
            self.refresh_portals();
            self.refresh_new_desktop_items();
            self.refresh_desk_icons();
            // Wandbild-Wechsel außerhalb der App übernehmen, damit die
            // Karten weiterhin den richtigen Hintergrund zeigen.
            let current = current_wallpaper();
            if !current.is_empty() && current != self.wallpaper_path {
                self.wallpaper_path = current;
                desk::refresh_wallpaper();
            }
            if self.ws.settings.widget_calendar {
                let path = self.ws.settings.calendar_ics.clone();
                let text = if path.trim().is_empty() {
                    String::new()
                } else {
                    ics_next_event(path.trim())
                        .unwrap_or_else(|| "Keine anstehenden Termine.".to_string())
                };
                self.calendar_text = text;
            } else {
                self.calendar_text.clear();
            }
            self.last_portal_refresh = Some(std::time::Instant::now());
        }

        // Wie ein Desktop-Organizer im Hintergrund bleiben: das Schließen
        // über den nativen Fensterknopf blendet nur aus. Beenden geht
        // bewusst über den Knopf in der Seitenleiste oder das Tray-Menü.
        if self.shot_path.is_none()
            && ctx.input(|i| i.viewport().close_requested())
        {
            if self.allow_exit {
                // Sicherheitsnetz für jeden Beenden-Pfad: Dateien zurück.
                self.restore_items_on_exit();
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                // Ausblenden statt minimieren: der Update-Loop muss weiterlaufen,
                // sonst bleiben Box-Aktionen und Symbol-Drags liegen.
                tray::park_main();
            }
        }

        if self.desktop_mode {
            self.render_desktop_mode(ctx);
        } else {
            self.apply_style(ctx);
            // Das native Fensterrahmen-Titelfeld liefert Minimieren,
            // Maximieren und Schließen. Ein eigener Titelfeld-Streifen mit
            // zusätzlichen Knöpfen wäre doppelt und wird nicht gezeichnet.
            self.sidebar(ctx);
            self.tab_bar(ctx);
            self.content(ctx);
            self.status_toast(ctx);
        }

        self.poll_palette_ai();
        self.poll_documents();
        self.poll_drive_jobs();
        self.poll_update_jobs();
        if self.drive_busy
            || self.drive_move_busy
            || self.drive_restore_busy
            || self.update_busy
            || self.update_download_busy
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        self.context_menu(ctx);
        self.windows(ctx);
        self.command_palette(ctx);
        if self.command_busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }

        if self.shot_path.is_none() {
            let ppp = ctx.pixels_per_point();
            let layer_active = !desk::itop_running()
                && self.ws.settings.boxes_enabled
                && !tray::boxes_hidden();
            if layer_active {
                desk::ensure_layer(ppp);
                let items: Vec<desk::DeskItem> = self
                    .desk_icons
                    .iter()
                    .map(|it| desk::DeskItem {
                        name: it.name.clone(),
                        path: it.path.clone(),
                        folder: it.is_folder(),
                        color: it.color,
                    })
                    .collect();
                desk::sync_layer(&items, ppp);
                // Echte Symbole sichtbar lassen: Die Farbtransparenz der
                // Ebene lässt Mausklicks außerhalb der Boxen durch, und
                // eingelesene Symbole werden physisch in die Box-Ablage
                // verschoben (siehe import_desktop). So gibt es keine
                // Doppelungen und der Papierkorb bleibt erhalten.
                desk::set_desktop_icons_visible(true);
            } else {
                desk::destroy_layer();
                desk::set_desktop_icons_visible(true);
            }
            widgets::hide_all(&mut self.wwin);
            if !self.ws.settings.boxes_enabled {
                desk::hide_all(&mut self.dwin);
            } else if !tray::boxes_hidden() {
                self.sync_desktop(ctx);
                self.apply_desktop_moves(ctx);
                self.apply_desktop_drops();
            }
        }

        if self.shot_path.is_some() {
            ctx.request_repaint();
        } else {
            // Auch bei verstecktem Einstellungsfenster regelmäßig laufen:
            // so werden Box-Aktionen (Einklappen, Menü) und verschobene
            // Symbole zeitnah übernommen.
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

#[cfg(test)]
mod wallpaper_tests {
    use super::*;

    #[test]
    fn current_wallpaper_preview_is_decodable() {
        let path = current_wallpaper();
        if path.is_empty() || !Path::new(&path).is_file() {
            return;
        }
        let image = load_wallpaper_preview(&path).expect("Vorschau muss lesbar sein");
        assert!(image.size[0] > 0 && image.size[1] > 0);
        assert!(image.size[0] <= 720 && image.size[1] <= 450);
    }
}

#[cfg(test)]
mod snap_tests {
    #[test]
    fn grid_rounding() {
        assert_eq!(super::desk::snap_round(10, 16), 16);
        assert_eq!(super::desk::snap_round(7, 16), 0);
        assert_eq!(super::desk::snap_round(24, 16), 32);
        assert_eq!(super::desk::snap_round(5, 0), 5);
        assert!(super::rects_overlap_f((0.0, 0.0, 10.0, 10.0), (9.0, 9.0, 10.0, 10.0)));
        assert!(!super::rects_overlap_f((0.0, 0.0, 10.0, 10.0), (10.0, 0.0, 10.0, 10.0)));
    }

    #[test]
    fn magnet_edges() {
        let others = [(300, 100, 50, 50)];
        // rechte Kante rastet an der rechten Kante der anderen Box ein
        assert_eq!(
            super::desk::snap_move(270, 300, 85, 40, 16, &others),
            (265, 304)
        );
        // ohne Magnet: Raster
        assert_eq!(
            super::desk::snap_move(10, 10, 40, 40, 16, &[]),
            (16, 16)
        );
    }
}


#[cfg(test)]
mod layer_tests {
    use super::desk::{layer_box_visual_changed, LayerBox};

    fn base_box() -> LayerBox {
        LayerBox {
            zone: 1,
            title: "Test".to_string(),
            rect: (0, 0, 200, 200),
            body: 0x11_22_33,
            frame: 0x44_55_66,
            items: Vec::new(),
            icon: 32,
            label_size: 14,
            cols: 3,
            title_h: 30,
            cell_h: 60,
            labels: true,
            title_mode: 0,
            double_click: 0,
            collapsed: false,
            border: 1,
        }
    }

    /// Regression: Ändert sich nur der Titelmodus oder die
    /// Doppelklick-Funktion, muss die Box trotzdem neu gezeichnet werden.
    #[test]
    fn all_visible_box_fields_trigger_repaint() {
        let base = base_box();
        assert!(!layer_box_visual_changed(&base, &base.clone()));
        let mutators: [fn(&mut LayerBox); 4] = [
            |b| b.title_mode = 2,
            |b| b.double_click = 1,
            |b| b.label_size = 20,
            |b| b.labels = false,
        ];
        for mutate in mutators {
            let mut changed = base.clone();
            mutate(&mut changed);
            assert!(layer_box_visual_changed(&base, &changed));
        }
    }
}


#[cfg(test)]
mod document_tests {
    use super::*;

    #[test]
    fn document_search_matches_name_and_content() {
        let root =
            std::env::temp_dir().join(format!("easydesk-doc-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("Steuerbescheid 2025.txt"),
            "Der Bescheid liegt vor.",
        )
        .unwrap();
        std::fs::write(
            root.join("Notizen.txt"),
            "Rechnung Strom 2025 ist bezahlt.",
        )
        .unwrap();
        std::fs::write(root.join("Urlaub.txt"), "Sommer am See").unwrap();

        let name_request = DocSearchRequest {
            words: vec!["steuerbescheid".to_string()],
            extensions: vec!["txt".to_string()],
            content: false,
            ocr: false,
            folders: vec![root.clone()],
        };
        let name_result = search_documents(&name_request);
        assert_eq!(name_result.hits.len(), 1);
        assert_eq!(name_result.hits[0].kind, DocMatchKind::Name);

        let content_request = DocSearchRequest {
            words: vec!["rechnung".to_string(), "strom".to_string()],
            extensions: vec!["txt".to_string()],
            content: true,
            ocr: false,
            folders: vec![root.clone()],
        };
        let content_result = search_documents(&content_request);
        assert_eq!(content_result.hits.len(), 1);
        assert_eq!(content_result.hits[0].kind, DocMatchKind::Content);
        assert!(content_result.hits[0]
            .snippet
            .to_lowercase()
            .contains("rechnung"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ai_document_query_is_validated() {
        let parsed = parse_doc_ai_query(
            r#"{"query":" Steuer 2025 ","extensions":["PDF",".docx","exe"],"content":true}"#,
        )
        .unwrap();
        assert_eq!(parsed.query, "Steuer 2025");
        assert_eq!(parsed.extensions, vec!["pdf", "docx"]);
        assert!(parsed.content);
        assert!(parse_doc_ai_query(r#"{"query":"","extensions":[]}"#).is_err());
    }
}

#[cfg(test)]
mod drive_dup_tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        // Nicht unter AppData: Der Scanner schließt System-/AppData-Pfade
        // immer aus, auch wenn die Cache-Option aus ist.
        let base = std::env::var_os("PUBLIC")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::current_dir()
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join("target")
            });
        let root = base.join(format!(
            "easydesk-drive-{}-{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn duplicate_scan_finds_same_content_and_skips_appdata() {
        DRIVE_SCAN_CANCEL.store(false, Ordering::SeqCst);
        let root = temp_root("scan");
        std::fs::write(root.join("a.txt"), b"gleicher inhalt").unwrap();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("sub").join("b.txt"), b"gleicher inhalt").unwrap();
        std::fs::write(root.join("sub").join("c.txt"), b"anderer inhalt").unwrap();
        std::fs::create_dir_all(root.join("appdata")).unwrap();
        std::fs::write(root.join("appdata").join("kopie.txt"), b"gleicher inhalt").unwrap();
        std::fs::write(root.join("d.bin"), vec![7u8; 4096]).unwrap();
        std::fs::write(root.join("e.bin"), vec![7u8; 4096]).unwrap();
        // Systemordner und eine echte Systemdatei: beides darf NIE in den
        // Ergebnissen auftauchen, auch wenn AppData erlaubt wird.
        std::fs::create_dir_all(root.join("Windows")).unwrap();
        std::fs::write(root.join("Windows").join("sys1.dll"), vec![9u8; 8192]).unwrap();
        std::fs::write(root.join("Windows").join("sys2.dll"), vec![9u8; 8192]).unwrap();
        let system_file = root.join("systemdatei.txt");
        std::fs::write(&system_file, b"gleicher inhalt").unwrap();
        #[cfg(target_os = "windows")]
        {
            let status = std::process::Command::new("attrib")
                .arg("+s")
                .arg(&system_file)
                .status()
                .unwrap();
            assert!(status.success());
        }

        let report = scan_drive_duplicates(
            vec![root.to_string_lossy().to_string()],
            1,
            true,
            Vec::new(),
        )
        .unwrap();
        assert!(!report.groups.is_empty());
        assert!(report
            .groups
            .iter()
            .all(|g| g.files.iter().all(|f| !f.path.contains("appdata"))));
        assert!(report.groups.iter().all(|g| g.files.iter().all(|f| {
            !f.path.contains("\\Windows\\") && !f.path.contains("systemdatei")
        })));

        // Cache-Option aus: System-/AppData-Ordner und Systemdateien bleiben
        // trotzdem draußen (harte Sicherung).
        let report_cache_off = scan_drive_duplicates(
            vec![root.to_string_lossy().to_string()],
            1,
            false,
            Vec::new(),
        )
        .unwrap();
        assert!(report_cache_off.groups.iter().all(|g| g.files.iter().all(|f| {
            !f.path.contains("\\Windows\\")
                && !f.path.contains("systemdatei")
                && !f.path.contains("appdata")
        })));
        let text_group_cache_off = report_cache_off
            .groups
            .iter()
            .find(|g| {
                g.files
                    .iter()
                    .any(|f| f.name.eq_ignore_ascii_case("a.txt"))
            })
            .expect("Textduplikat fehlt");
        assert_eq!(text_group_cache_off.files.len(), 2);
        let text_group = report
            .groups
            .iter()
            .find(|g| {
                g.files
                    .iter()
                    .any(|f| f.name.eq_ignore_ascii_case("a.txt"))
            })
            .expect("Textduplikat fehlt");
        assert_eq!(text_group.files.len(), 2);
        assert!(text_group.exact);
        assert_eq!(text_group.keep, 0);
        let binary_group = report
            .groups
            .iter()
            .find(|g| {
                g.files
                    .iter()
                    .any(|f| f.name.eq_ignore_ascii_case("d.bin"))
            })
            .expect("Binärduplikat fehlt");
        assert_eq!(binary_group.files.len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn file_compare_and_helper_names() {
        let root = temp_root("helpers");
        let a = root.join("a.txt");
        let b = root.join("b.txt");
        let c = root.join("c.txt");
        std::fs::write(&a, b"abcdef").unwrap();
        std::fs::write(&b, b"abcdef").unwrap();
        std::fs::write(&c, b"abcxef").unwrap();
        assert!(files_equal(&a, &b).unwrap());
        assert!(!files_equal(&a, &c).unwrap());

        assert_eq!(drive_dup_category("Foto.JPG"), "Bilder");
        assert_eq!(drive_dup_category("Bericht.PDF"), "Dokumente");
        assert_eq!(drive_dup_category("unbekannt.xyz"), "Sonstiges");
        assert!(drive_dup_protected_path(Path::new(
            r"C:\Windows\System32\kernel.dll"
        )));
        assert!(drive_dup_protected_path(Path::new(
            r"C:\Users\test\AppData\Roaming\x.txt"
        )));
        assert!(drive_dup_protected_path(Path::new(
            r"C:\Windows.old\Windows\System32\kernel.dll"
        )));
        assert!(drive_dup_protected_path(Path::new(r"C:\pagefile.sys")));
        assert!(drive_dup_protected_path(Path::new(
            r"C:\ProgramData\Microsoft\x.txt"
        )));
        assert!(drive_dup_protected_path(Path::new(
            r"C:\Users\test\NTUSER.DAT"
        )));
        assert!(!drive_dup_protected_path(Path::new(
            r"C:\Users\test\Documents\Foto.jpg"
        )));
        assert!(drive_dup_target_allowed(Path::new(
            r"C:\Users\test\Documents\EasyDesk-Duplikate"
        )));
        assert!(!drive_dup_target_allowed(Path::new(
            r"C:\Windows\EasyDesk-Duplikate"
        )));
        assert!(!drive_dup_target_allowed(Path::new(
            r"C:\Users\test\AppData\EasyDesk-Duplikate"
        )));
        #[cfg(target_os = "windows")]
        {
            // Systemordner werden unabhängig von der Option ausgeblendet.
            assert!(drive_dup_skip_dir(Path::new(r"C:\Windows"), false, &[]));
            assert!(drive_dup_skip_dir(
                Path::new(r"C:\Program Files"),
                false,
                &[]
            ));
            assert!(drive_dup_skip_dir(
                Path::new(r"C:\Users\test\AppData"),
                false,
                &[]
            ));
            assert!(drive_dup_skip_dir(Path::new(r"C:\Windows.old"), true, &[]));
            assert!(drive_dup_skip_dir(Path::new(r"C:\$GetCurrent"), false, &[]));
            assert!(drive_dup_skip_dir(Path::new(r"C:\ESD"), false, &[]));
            assert!(!drive_dup_skip_dir(
                Path::new(r"C:\Users\test\Documents"),
                false,
                &[]
            ));
        }
        assert_eq!(sanitize_component("a:b*c?.txt"), "a_b_c_.txt");
        assert_eq!(sanitize_component("con"), "_con");
        assert_eq!(drive_stamp_text(202_612_131_815), "2026-12-13_1815");

        std::fs::write(root.join("foto.jpg"), b"x").unwrap();
        let second = unique_file(&root, "foto.jpg");
        assert_eq!(
            second.file_name().and_then(|s| s.to_str()),
            Some("foto (2).jpg")
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn collect_moves_redundant_copy_into_structured_folder() {
        DRIVE_MOVE_CANCEL.store(false, Ordering::SeqCst);
        let root = temp_root("collect");
        let keep = root.join("original.txt");
        let copy = root.join("kopie.txt");
        std::fs::write(&keep, b"identisch").unwrap();
        std::fs::write(&copy, b"identisch").unwrap();
        let plan = DriveMovePlan {
            keep_path: keep.to_string_lossy().to_string(),
            name: "original.txt".to_string(),
            category: "Dokumente".to_string(),
            size: 9,
            files: vec![copy.to_string_lossy().to_string()],
        };
        let target = root.join("sammelziel");
        let report =
            drive_run_action(DriveDupAction::Collect, vec![plan], target.clone()).unwrap();
        assert_eq!(report.moved, 1);
        assert_eq!(report.errors, 0);
        assert_eq!(report.backed_up, 1);
        assert!(!report.backup_dir.is_empty());
        assert!(keep.exists());
        assert!(!copy.exists());
        let manifest = Path::new(&report.backup_dir).join("manifest.json");
        assert!(manifest.exists());
        // Ursprung aus der Sicherung wiederherstellen.
        let restore =
            drive_restore_from_backup(Path::new(&report.backup_dir), &AtomicBool::new(false))
                .unwrap();
        assert_eq!(restore.restored, 1);
        assert!(copy.exists());
        assert_eq!(std::fs::read(&copy).unwrap(), b"identisch");
        // Bereits vorhandene Originale werden nicht überschrieben.
        let restore_again =
            drive_restore_from_backup(Path::new(&report.backup_dir), &AtomicBool::new(false))
                .unwrap();
        assert_eq!(restore_again.skipped, 1);
        let mut found = false;
        let dated_root = PathBuf::from(&report.target);
        for entry in std::fs::read_dir(dated_root.join("Dokumente"))
            .unwrap()
            .flatten()
        {
            let dir = entry.path();
            if dir.is_dir() {
                let manifest = dir.join("quellen.txt");
                if manifest.exists() {
                    let text = std::fs::read_to_string(&manifest).unwrap();
                    assert!(text.contains("original.txt"));
                    found = true;
                }
            }
        }
        assert!(found, "Gruppenordner mit quellen.txt fehlt");
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod folder_tests {
    use super::*;

    #[test]
    fn folder_move_keeps_existing_files_and_blocks_recursion() {
        let root = std::env::temp_dir().join(format!(
            "easydesk-folder-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("ziel")).unwrap();
        std::fs::write(root.join("a.txt"), b"a").unwrap();
        let moved = move_path_into_folder(&root.join("a.txt"), &root.join("ziel")).unwrap();
        assert_eq!(
            moved.file_name().and_then(|n| n.to_str()),
            Some("a.txt")
        );
        assert!(!root.join("a.txt").exists());
        std::fs::write(root.join("a.txt"), b"b").unwrap();
        let moved2 = move_path_into_folder(&root.join("a.txt"), &root.join("ziel")).unwrap();
        assert_eq!(
            moved2.file_name().and_then(|n| n.to_str()),
            Some("a (2).txt")
        );
        let folder = root.join("unterordner");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("innen.txt"), b"x").unwrap();
        std::fs::create_dir_all(root.join("ziel2")).unwrap();
        let moved_dir =
            move_path_into_folder(&folder, &root.join("ziel2")).unwrap();
        assert!(moved_dir.join("innen.txt").exists());
        assert!(!folder.exists());
        assert!(move_path_into_folder(&root.join("ziel2"), &root.join("ziel2")).is_err());
        #[cfg(target_os = "windows")]
        assert!(
            move_path_into_folder(
                Path::new(r"C:\Windows"),
                &root.join("ziel2")
            )
            .is_err()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn folder_rename_updates_nested_paths_and_keeps_color() {
        let mut ws = Workspace::empty();
        let mut z = Zone::new(1, "Test", 0.0, 0.0, 300.0, 0);
        z.items.push(Item {
            name: "Alt".to_string(),
            path: r"C:\Boxen\Alt".to_string(),
            kind: ItemKind::Folder,
            color: folder_palette_color(1),
        });
        z.items.push(Item {
            name: "Datei.txt".to_string(),
            path: r"C:\Boxen\Alt\Unter\Datei.txt".to_string(),
            kind: ItemKind::File,
            color: 0,
        });
        ws.zones.push(z);
        retarget_item_paths(&mut ws, r"C:\Boxen\Alt", r"C:\Boxen\Neu", "Neu");
        let items = &ws.zones[0].items;
        assert_eq!(items[0].path, r"C:\Boxen\Neu");
        assert_eq!(items[0].name, "Neu");
        assert_eq!(items[0].kind, ItemKind::Folder);
        assert_eq!(items[0].color, folder_palette_color(1));
        assert_eq!(items[1].path, r"C:\Boxen\Neu\Unter\Datei.txt");
        assert_eq!(items[1].name, "Datei.txt");
    }
}

#[cfg(test)]
mod update_tests {
    use super::*;

    #[test]
    fn version_and_url_validation() {
        assert!(update_is_newer("0.40.0", "0.39.0"));
        assert!(update_is_newer("v0.40.0", "0.39.9"));
        assert!(!update_is_newer("0.39.0", "0.39.0"));
        assert!(!update_is_newer("0.38.9", "0.39.0"));
        assert_eq!(version_tuple("v0.40.1"), Some((0, 40, 1)));
        assert!(update_asset_url_ok(
            "https://github.com/mlnc21/EasyDesk/releases/download/v0.40.0/EasyDesk.exe"
        ));
        assert!(!update_asset_url_ok(
            "https://evil.example/EasyDesk.exe"
        ));
        assert!(update_page_url_ok(
            "https://github.com/mlnc21/EasyDesk/releases/tag/v0.40.0"
        ));
        assert!(!update_page_url_ok("https://evil.example/release"));
    }

    #[test]
    fn sha256_matches_known_vector() {
        let path = std::env::temp_dir().join(format!(
            "easydesk-sha-test-{}",
            std::process::id()
        ));
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod command_tests {
    use super::*;

    fn ws_with_zones() -> Workspace {
        let mut ws = Workspace::empty();
        ws.zones
            .push(Zone::new(1, "Spiele", 0.0, 0.0, 300.0, 0x123456));
        ws.zones
            .push(Zone::new(2, "Dokumente", 0.0, 0.0, 300.0, 0x654321));
        ws
    }

    #[test]
    fn builtin_sort_and_search() {
        let ws = ws_with_zones();
        let plan = parse_builtin_command("sortiere Spiele nach Name", &ws, &[]).unwrap();
        assert_eq!(plan.actions.len(), 1);
        match &plan.actions[0] {
            PaletteAction::SortZone { zone, key } => {
                assert_eq!(*zone, 1);
                assert_eq!(*key, 1);
            }
            _ => panic!("falsche Aktion"),
        }
        let plan = parse_builtin_command("sortiere alle Boxen nach Typ", &ws, &[]).unwrap();
        assert_eq!(plan.actions.len(), 2);
        assert!(matches!(
            parse_builtin_command("suche Rechnung", &ws, &[])
                .unwrap()
                .actions[0],
            PaletteAction::Search(_)
        ));
        assert!(matches!(
            parse_builtin_command("finde Unterlagen zur Steuer", &ws, &[])
                .unwrap()
                .actions[0],
            PaletteAction::DocumentSearch(_)
        ));
        assert!(matches!(
            parse_ai_plan(
                r#"{"summary":"","actions":[{"type":"document_search","query":"Steuer 2025"}]}"#,
                &ws,
                &[]
            )
            .unwrap()
            .actions[0],
            PaletteAction::DocumentSearch(_)
        ));
        let auto = parse_builtin_command(
            "erstelle jetzt sinnvolle Boxen und sortiere meinen Desktop",
            &ws,
            &[],
        )
        .unwrap();
        assert!(matches!(
            auto.actions[0],
            PaletteAction::AutoOrganize { .. }
        ));
        let steam = Item {
            name: "Steam.lnk".to_string(),
            path: "C:\\Users\\Test\\Desktop\\Steam.lnk".to_string(),
            kind: ItemKind::Shortcut,
            color: 0,
        };
        assert_eq!(smart_group_for(&steam), "Spiele");
        let pdf = Item {
            name: "Rechnung.pdf".to_string(),
            path: "C:\\Users\\Test\\Desktop\\Rechnung.pdf".to_string(),
            kind: ItemKind::File,
            color: 0,
        };
        assert_eq!(smart_group_for(&pdf), "Dokumente");
        let remote = Item {
            name: "Chrome Remote Desktop.lnk".to_string(),
            path: "C:\\Users\\Test\\Desktop\\Chrome Remote Desktop.lnk".to_string(),
            kind: ItemKind::Shortcut,
            color: 0,
        };
        assert_eq!(smart_group_for(&remote), "System & Tools");
        let desk = vec![
            steam.clone(),
            Item {
                name: "Chrome.lnk".to_string(),
                path: "C:\\Users\\Test\\Desktop\\Chrome.lnk".to_string(),
                kind: ItemKind::Shortcut,
                color: 0,
            },
            remote.clone(),
            pdf.clone(),
        ];
        let groups = smart_desktop_groups_for(&desk, &ws);
        assert!(groups.iter().any(|(t, _)| t == "Dokumente"));
        assert!(
            groups
                .iter()
                .any(|(t, items)| t == "Spiele" && items.len() == 1),
            "Vorhandene Boxen sollen auch Einzelkategorien aufnehmen: {groups:?}"
        );
        assert!(
            groups
                .iter()
                .any(|(t, items)| t == "Sonstiges" && items.len() == 2),
            "Einzelkategorien ohne Zielbox sollen in Sonstiges landen: {groups:?}"
        );
    }

    #[test]
    fn builtin_accepts_ascii_umlauts() {
        let ws = ws_with_zones();
        assert!(matches!(
            parse_builtin_command("raeume auf", &ws, &[])
                .unwrap()
                .actions[0],
            PaletteAction::OpenCleanup
        ));
        assert!(matches!(
            parse_builtin_command("aufraeumen", &ws, &[])
                .unwrap()
                .actions[0],
            PaletteAction::OpenCleanup
        ));
        let plan =
            parse_builtin_command("sortiere Spiele nach zuletzt geaendert", &ws, &[]).unwrap();
        match &plan.actions[0] {
            PaletteAction::SortZone { key, .. } => assert_eq!(*key, 3),
            _ => panic!("falsche Aktion"),
        }
    }

    #[test]
    fn builtin_move_resolves_desktop_item() {
        let ws = ws_with_zones();
        let desk = vec![Item {
            name: "Blender.lnk".to_string(),
            path: "C:\\Users\\Test\\Desktop\\Blender.lnk".to_string(),
            kind: ItemKind::Shortcut,
            color: 0,
        }];
        let plan =
            parse_builtin_command("verschiebe Blender.lnk nach Spiele", &ws, &desk).unwrap();
        assert!(matches!(plan.actions[0], PaletteAction::MoveItem { .. }));
    }

    #[test]
    fn ai_plan_is_validated() {
        let ws = ws_with_zones();
        let json = r#"{"summary":"Sortieren","actions":[{"type":"sort_zone","box":"Spiele","key":"name"}]}"#;
        let plan = parse_ai_plan(json, &ws, &[]).unwrap();
        assert_eq!(plan.actions.len(), 1);
        let bad = r#"{"summary":"x","actions":[{"type":"delete_everything"}]}"#;
        assert!(parse_ai_plan(bad, &ws, &[]).is_err());
        let unknown_box = r#"{"summary":"x","actions":[{"type":"sort_zone","box":"Nirgendwo","key":"name"}]}"#;
        assert!(parse_ai_plan(unknown_box, &ws, &[]).is_err());
        let auto = r#"{"summary":"Desktop organisieren","actions":[{"type":"auto_organize"}]}"#;
        assert!(matches!(
            parse_ai_plan(auto, &ws, &[]).unwrap().actions[0],
            PaletteAction::AutoOrganize { .. }
        ));
    }

    #[test]
    fn chunked_http_body_is_decoded() {
        let raw = b"4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n";
        assert_eq!(dechunk_body(raw).unwrap(), b"Wikipedia");
    }

    #[test]
    fn http_client_reads_ollama_style_json() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf);
            let body = r#"{"message":{"role":"assistant","content":"{\"actions\":[]}"}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).unwrap();
        });
        let text = http_post_json(
            &format!("http://127.0.0.1:{port}/api/chat"),
            r#"{"model":"test"}"#,
        )
        .unwrap();
        assert!(text.contains("message"));
        server.join().unwrap();
    }

    #[test]
    fn ai_endpoint_must_be_loopback() {
        assert!(is_loopback_endpoint("http://127.0.0.1:11434/api/chat"));
        assert!(is_loopback_endpoint("http://localhost:11434/api/chat"));
        assert!(!is_loopback_endpoint("http://192.168.1.5:11434/api/chat"));
        assert!(!is_loopback_endpoint("https://example.com/api/chat"));
        let s = Settings::default();
        assert!(!s.ai_enabled);
        assert!(is_loopback_endpoint(&s.ai_endpoint));
    }

    #[test]
    fn fingerprint_matches_identical_content() {
        let dir = std::env::temp_dir().join(format!("easydesk-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        std::fs::write(&a, b"gleicher Inhalt").unwrap();
        std::fs::write(&b, b"gleicher Inhalt").unwrap();
        let fa = file_fingerprint(&a, 15).unwrap();
        let fb = file_fingerprint(&b, 15).unwrap();
        assert_eq!(fa.0, fb.0);
        assert!(fa.1 && fb.1);
        std::fs::remove_dir_all(&dir).ok();
    }
}
