//! Datenmodell von EasyDesk.
//!
//! Alle gemessenen Werte stammen aus der statischen Analyse der Originaldatei
//! `C:\Program Files\iTop Easy Desktop\iEasyDesk.exe` (PE32+, x86-64, gestrippt,
//! sha256 76dccbf8...b0181afa, Image-Basis 0x400000). Jede Konstante nennt die
//! Funktion bzw. den Speicherbereich, aus dem sie gelesen wurde. Es ist kein
//! kopierter Code: die Struktur ist aus Delphi-RTTI und Zeigerarithmetik
//! abgeleitet und hier neu geschrieben.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

// ---------------------------------------------------------------------------
// Einträge
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ItemKind {
    File,
    Folder,
    Shortcut,
}

impl ItemKind {
    /// Deutsche Bezeichnung; wird für Regeln der Art `RuleKind::Kind`
    /// verglichen. Im Original nicht belegt (eigene Zutat des Neubaus).
    pub fn label(self) -> &'static str {
        match self {
            ItemKind::File => "Datei",
            ItemKind::Folder => "Ordner",
            ItemKind::Shortcut => "Verknüpfung",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    pub path: String,
    pub kind: ItemKind,
    /// Eigene Farbe für das Ordnersymbol als `0x00RRGGBB`.
    /// `0` bedeutet: System-Symbol des Explorers verwenden.
    #[serde(default)]
    pub color: u32,
}

impl Item {
    pub fn is_folder(&self) -> bool {
        matches!(self.kind, ItemKind::Folder)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortKey {
    Manual,
    Name,
    Kind,
    Date,
}

// ---------------------------------------------------------------------------
// Ansichtsmodi -- VCL-RTTI, gemessen bei MEM 0x00701b40 (dump3)
// ---------------------------------------------------------------------------

/// VCL `TViewStyle`: `vsIcon`, `vsSmallIcon`, `vsList`, `vsReport`.
/// Im Original steuert das den `TListView` der Symbolansicht.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ViewStyle {
    #[default]
    Icon,
    SmallIcon,
    List,
    Report,
}

impl ViewStyle {
    pub const ALL: [ViewStyle; 4] = [
        ViewStyle::Icon,
        ViewStyle::SmallIcon,
        ViewStyle::List,
        ViewStyle::Report,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ViewStyle::Icon => "Symbole",
            ViewStyle::SmallIcon => "Kleine Symbole",
            ViewStyle::List => "Liste",
            ViewStyle::Report => "Bericht",
        }
    }

    pub fn single_column(self) -> bool {
        matches!(self, ViewStyle::List | ViewStyle::Report)
    }

    pub fn small(self) -> bool {
        !matches!(self, ViewStyle::Icon)
    }
}

/// VCL `TListArrangement`: `arAlignBottom`, `arAlignLeft`, `arAlignRight`,
/// `arAlignTop`, `arDefault`, `arSnapToGrid` (MEM 0x00701b40). Gespeichert wird
/// der Wert unter dem Schlüssel `AutoArrangePro` (UTF-8, 0x00a879c7).
///
/// Wie das Original die Reihenfolge legt, ist **nicht** belegt; die Abbildung
/// hier (Spiegelung der Spalten bzw. Zeilen im Raster) ist unsere Auslegung.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Arrangement {
    #[default]
    Default,
    AlignTop,
    AlignBottom,
    AlignLeft,
    AlignRight,
    SnapToGrid,
}

impl Arrangement {
    pub const ALL: [Arrangement; 6] = [
        Arrangement::Default,
        Arrangement::AlignTop,
        Arrangement::AlignBottom,
        Arrangement::AlignLeft,
        Arrangement::AlignRight,
        Arrangement::SnapToGrid,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Arrangement::Default => "arDefault",
            Arrangement::AlignTop => "arAlignTop",
            Arrangement::AlignBottom => "arAlignBottom",
            Arrangement::AlignLeft => "arAlignLeft",
            Arrangement::AlignRight => "arAlignRight",
            Arrangement::SnapToGrid => "arSnapToGrid",
        }
    }

    pub fn as_i64(self) -> i64 {
        match self {
            Arrangement::Default => 0,
            Arrangement::AlignTop => 1,
            Arrangement::AlignBottom => 2,
            Arrangement::AlignLeft => 3,
            Arrangement::AlignRight => 4,
            Arrangement::SnapToGrid => 5,
        }
    }

    pub fn from_i64(v: i64) -> Self {
        match v {
            1 => Arrangement::AlignTop,
            2 => Arrangement::AlignBottom,
            3 => Arrangement::AlignLeft,
            4 => Arrangement::AlignRight,
            5 => Arrangement::SnapToGrid,
            _ => Arrangement::Default,
        }
    }
}

// ---------------------------------------------------------------------------
// Zone = ein Datensatz der Symbolsammlung
// ---------------------------------------------------------------------------

/// Ein Eintrag der Sammlung. Feldreihenfolge und Größe folgen dem
/// RTTI-Datensatz, den `FN 0x00b065a0` (Einfügen) mit 64 Byte Schrittweite
/// (0x40) klont; die Offsets stammen aus der Feldtabelle `MEM 0x00af6a60`.
/// Windows-DPAPI: verschlüsselt das Passwort mit dem Benutzerkonto. In der
/// JSON-Datei steht dann `dpapi:<hex>` statt des Klartexts. Auf anderen
/// Systemen bleibt der Klartext-Fallback.
#[cfg(target_os = "windows")]
mod dpapi {
    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            data_in: *const DataBlob,
            description: *const u16,
            entropy: *const DataBlob,
            reserved: *mut std::ffi::c_void,
            prompt: *mut std::ffi::c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            data_in: *const DataBlob,
            description: *mut *mut u16,
            entropy: *const DataBlob,
            reserved: *mut std::ffi::c_void,
            prompt: *mut std::ffi::c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }

    fn to_hex(bytes: &[u8]) -> String {
        let mut s = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            s.push_str(&format!("{:02x}", b));
        }
        s
    }

    fn from_hex(text: &str) -> Option<Vec<u8>> {
        if text.len() % 2 != 0 || !text.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let mut out = Vec::with_capacity(text.len() / 2);
        let bytes = text.as_bytes();
        for i in (0..bytes.len()).step_by(2) {
            let hi = (bytes[i] as char).to_digit(16)?;
            let lo = (bytes[i + 1] as char).to_digit(16)?;
            out.push((hi * 16 + lo) as u8);
        }
        Some(out)
    }

    pub fn encrypt(text: &str) -> Option<String> {
        let mut input = text.as_bytes().to_vec();
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let blob = DataBlob {
            cb_data: input.len() as u32,
            pb_data: input.as_mut_ptr(),
        };
        let ok = unsafe {
            CryptProtectData(
                &blob,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                &mut output,
            )
        };
        if ok == 0 {
            return None;
        }
        let bytes = unsafe {
            std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec()
        };
        unsafe { LocalFree(output.pb_data as *mut std::ffi::c_void) };
        Some(to_hex(&bytes))
    }

    pub fn decrypt(hex: &str) -> Option<String> {
        let mut input = from_hex(hex)?;
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let blob = DataBlob {
            cb_data: input.len() as u32,
            pb_data: input.as_mut_ptr(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                &mut output,
            )
        };
        if ok == 0 {
            return None;
        }
        let bytes = unsafe {
            std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec()
        };
        unsafe { LocalFree(output.pb_data as *mut std::ffi::c_void) };
        String::from_utf8(bytes).ok()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Zone {
    pub id: u64,
    pub title: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// 0 = Höhe automatisch aus den Symbolreihen; > 0 = frei gewählte Höhe.
    #[serde(default)]
    pub h: f32,
    pub collapsed: bool,
    pub private: bool,
    pub password: String,
    /// Wenn gesetzt, zeigt die Box den Inhalt dieses Ordners und wird
    /// regelmäßig aktualisiert (Folder Portal).
    #[serde(default)]
    pub portal: String,
    /// Gleicher nicht-leerer Name = Boxen werden auf dem Desktop als
    /// Registerkarten (Tab-Modus) zusammengefasst.
    #[serde(default)]
    pub tab_group: String,

    /// `+0x10 BackgroundColor` (dword). Gelesen in `FN 0x00aff170` aus dem
    /// JSON-Feld `BackgroundColor` des Abschnitts `DesktopIcon_<Name>`.
    #[serde(default)]
    pub bg: u32,
    /// `+0x14 FrameColor` (dword), gleicher Weg wie `BackgroundColor`.
    #[serde(default)]
    pub frame: u32,
    /// `+0x18 FrameWidth` (int). Kommt im Original **nur** aus `config.ini`
    /// (`ReadInteger`, vtable `+0x18`); der JSON-Wert wird gelesen und
    /// verworfen (`FUN 0x00816950` liefert ein Double, das nicht verwendet wird).
    #[serde(default)]
    pub frame_width: i32,
    /// `+0x20 RoundRatio` (`Double`). Geteilter Vorgabewert `0.0`
    /// (`DAT_00b00100`, MEM 0x00b000f0) bedeutet "nicht gesetzt".
    #[serde(default)]
    pub round_ratio: f64,
    /// `+0x28 IconRatio` (`Double`), gleicher Vorgabewert `0.0`.
    #[serde(default)]
    pub icon_ratio: f64,

    pub items: Vec<Item>,
    pub sort: SortKey,
}

/// Innenabstand, den die Rasterrechnung des Originals verwendet (aus
/// `FN 0x00aff170`/Layout abgeleitet, gerundet).
pub const PAD: f32 = 10.0;

impl Zone {
    /// Setzt das Passwort. Unter Windows wird es per DPAPI verschlüsselt
    /// abgelegt; nur wenn das fehlschlägt, bleibt es Klartext.
    pub fn set_password(&mut self, password: &str) {
        if password.is_empty() {
            self.password.clear();
            return;
        }
        #[cfg(target_os = "windows")]
        {
            if let Some(enc) = dpapi::encrypt(password) {
                self.password = format!("dpapi:{enc}");
                return;
            }
        }
        self.password = password.to_string();
    }

    /// Prüft ein Passwort. `dpapi:`-Werte werden entschlüsselt; alte
    /// Klartextwerte bleiben lesbar.
    pub fn check_password(&self, password: &str) -> bool {
        if let Some(hex) = self.password.strip_prefix("dpapi:") {
            #[cfg(target_os = "windows")]
            {
                return dpapi::decrypt(hex)
                    .map(|p| p == password)
                    .unwrap_or(false);
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = hex;
                return false;
            }
        }
        self.password == password
    }

    pub fn new(id: u64, title: &str, x: f32, y: f32, w: f32, frame: u32) -> Self {
        Zone {
            id,
            title: title.to_string(),
            x,
            y,
            w,
            h: 0.0,
            collapsed: false,
            private: false,
            password: String::new(),
            portal: String::new(),
            tab_group: String::new(),
            // Gemessene Vorgabewerte: alle drei Zahlenfelder stehen im Original
            // auf 0, wenn der Schlüssel fehlt (ReadInteger ohne Vorgabe,
            // ReadFloat mit DAT_00b00100 = 0.0).
            bg: 0,
            frame,
            frame_width: 0,
            round_ratio: 0.0,
            icon_ratio: 0.0,
            items: Vec::new(),
            sort: SortKey::Manual,
        }
    }

    /// Zellgröße im Raster, abhängig von `TViewStyle`.
    pub fn cell(&self, s: &Settings) -> (f32, f32) {
        let base = if s.view.small() { s.icon * 0.6 } else { s.icon };
        if s.view.single_column() {
            let extra = if s.view == ViewStyle::List { 30.0 } else { 34.0 };
            return ((self.w - 2.0 * PAD).max(48.0), base + extra);
        }
        // Unter dem Symbol muss die Beschriftung Platz haben. Die Höhe
        // richtet sich nach der eingestellten Schriftgröße, damit auch
        // drei Zeilen (lange Dateinamen) nicht abgeschnitten werden.
        let label_extra = if s.labels {
            (s.label_size * 3.9).max(36.0)
        } else {
            24.0
        };
        let c = base + label_extra;
        (c, c)
    }

    pub fn cols(&self, s: &Settings) -> i32 {
        if s.view.single_column() {
            return 1;
        }
        let (cw, _) = self.cell(s);
        (((self.w - 2.0 * PAD) / cw).floor() as i32).max(1)
    }

    /// Wirksame Symbolkante. `IconRatio` (Double, `+0x28`) wird als Anteil der
    /// Zellbreite gelesen; 0.0 (geteilter Vorgabewert) heißt "nicht gesetzt"
    /// und fällt auf `IconSize` zurück. Die genaue Bedeutung des Anteils im
    /// Original ist nicht bewiesen -- abgeleitet.
    pub fn icon_px(&self, s: &Settings, cell_w: f32) -> f32 {
        if self.icon_ratio > 0.0 {
            (cell_w as f64 * self.icon_ratio).clamp(12.0, (s.icon as f64) * 1.6) as f32
        } else if s.view.small() {
            (s.icon * 0.6).max(12.0)
        } else {
            s.icon
        }
    }

    /// Eckenrundung: `RoundRatio` ist ein Anteil; 0.0 = nicht gesetzt -> 8 px.
    pub fn corner(&self, height: f32) -> f32 {
        if self.round_ratio > 0.0 {
            (self.round_ratio as f32 * height.min(self.w)).clamp(0.0, 40.0)
        } else {
            8.0
        }
    }

    /// Rahmenstärke: `FrameWidth` der INI, 0 = nicht gesetzt -> 1 px (2 px
    /// bei Auswahl).
    pub fn border(&self, selected: bool) -> f32 {
        let b = self.frame_width.clamp(0, 8) as f32;
        if b > 0.0 {
            if selected {
                b + 1.0
            } else {
                b
            }
        } else if selected {
            2.0
        } else {
            1.0
        }
    }

    /// Füllfarbe der Zone: `BackgroundColor`, 0 = nicht gesetzt -> neutral.
    pub fn body_rgb(&self) -> (u8, u8, u8) {
        if self.bg != 0 {
            color_rgb(self.bg)
        } else {
            // Neutrales Grau wie die Standardboxen im Original.
            (58, 58, 58)
        }
    }

    /// Rahmen-/Titelfarbe: `FrameColor`, 0 = nicht gesetzt -> Palettenfarbe 0.
    pub fn frame_rgb(&self) -> (u8, u8, u8) {
        if self.frame != 0 {
            color_rgb(self.frame)
        } else {
            color_rgb(palette_color(0))
        }
    }
}

// ---------------------------------------------------------------------------
// Farbwerte -- FN 0x00afdf90
// ---------------------------------------------------------------------------

/// Die beiden Präfixe des Farbparsers als Zeichenketten, wie sie im Original
/// als Literale liegen: `"#"` bei `MEM 0x00afe020`, `"$"` bei `MEM 0x00afe030`,
/// Terminator `0x00` bei `0x00afe034`. `FN 0x00afdf90` ersetzt `#` durch `$`
/// und wandelt den Rest als Hexadezimalzahl; das Ergebnis ist 32 Bit breit,
/// bei Fehlschlag 0.
pub const COLOR_PREFIX_HASH: &str = "#";
pub const COLOR_PREFIX_DOLLAR: &str = "$";

fn swap_red_blue(c: u32) -> u32 {
    ((c & 0x0000_00FF) << 16) | (c & 0x0000_FF00) | ((c >> 16) & 0x0000_00FF)
}

/// Farbwert einlesen. `#RRGGBB` ist RGB; `$00BBGGRR` ist die
/// Delphi-Schreibweise (BGR) und wird auf unser internes `0x00RRGGBB`
/// umgedreht. 1 bis 8 Hexadezimalstellen; alles andere liefert `fallback`.
pub fn parse_color(text: &str, fallback: u32) -> u32 {
    parse_color_ex(text, fallback, true)
}

/// Wie `parse_color`, aber mit umschaltbarer Deutung von `$`. Alte
/// `config.ini`-Dateien dieses Nachbaus schrieben `$00RRGGBB`; neue Dateien
/// tragen die Markierung `farbformat=delphi-bgr`.
pub fn parse_color_ex(text: &str, fallback: u32, dollar_is_bgr: bool) -> u32 {
    let t = text.trim();
    let (hex, bgr) = if let Some(rest) = t.strip_prefix(COLOR_PREFIX_HASH) {
        (rest, false)
    } else if let Some(rest) = t.strip_prefix(COLOR_PREFIX_DOLLAR) {
        (rest, dollar_is_bgr)
    } else {
        return fallback;
    };
    let hex = hex.trim();
    if hex.is_empty() || hex.len() > 8 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return fallback;
    }
    let value = u32::from_str_radix(hex, 16).unwrap_or(fallback);
    if bgr {
        swap_red_blue(value)
    } else {
        value
    }
}

/// 32-Bit-Wert zu RGB. Die Byte-Reihenfolge des Originals ist **nicht** belegt
/// (Delphi schreibt üblicherweise `$00BBGGRR`); hier wird bewusst
/// `0x00RRGGBB` gelesen, damit `#RRGGBB` so aussieht wie geschrieben.
pub fn color_rgb(c: u32) -> (u8, u8, u8) {
    (((c >> 16) & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, (c & 0xFF) as u8)
}

/// Schreibweise für die INI: `$` und acht Hexadezimalstellen in der
/// Delphi-Reihenfolge `$00BBGGRR`.
pub fn color_to_ini(c: u32) -> String {
    format!("${:08X}", swap_red_blue(c))
}

/// Farbfolge des Menüpunkts "Farbe wechseln". Die Werte sind unsere Palette,
/// werden aber durch den echten Parser (`parse_color`) geschickt.
pub const FRAME_PALETTE: [&str; 6] = [
    "#5C8CD6", "#66AD7E", "#CE9656", "#B06AB0", "#C86868", "#6EA0AA",
];

pub fn palette_color(i: usize) -> u32 {
    parse_color(FRAME_PALETTE[i % FRAME_PALETTE.len()], 0)
}

/// Farben für Ordnersymbole in Boxen. Name und Wert werden sowohl im
/// nativen Kontextmenü als auch auf der Boxen-Seite verwendet.
pub const FOLDER_PALETTE: [(&str, &str); 8] = [
    ("Gold", "#D9A441"),
    ("Blau", "#5C8CD6"),
    ("Grün", "#66AD7E"),
    ("Orange", "#CE7A3A"),
    ("Rot", "#C86868"),
    ("Violett", "#B06AB0"),
    ("Türkis", "#4FA3A3"),
    ("Grau", "#8A8F99"),
];

pub fn folder_palette_color(i: usize) -> u32 {
    parse_color(FOLDER_PALETTE[i % FOLDER_PALETTE.len()].1, 0)
}

// ---------------------------------------------------------------------------
// Einstellungen -- Schlüssel aus config.ini, Abschnitt [General]
// ---------------------------------------------------------------------------

fn yes() -> bool {
    true
}

fn default_transparency() -> u8 {
    35
}

/// Wann eine Box ihren Titel zeigt. Im Original über die drei Karten
/// "Immer / Beim Überfahren / Nie" wählbar (Screenshot 205916).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TitleMode {
    #[default]
    Always,
    Hover,
    Never,
}

impl TitleMode {
    pub const ALL: [TitleMode; 3] = [TitleMode::Always, TitleMode::Hover, TitleMode::Never];

    pub fn label(self) -> &'static str {
        match self {
            TitleMode::Always => "Immer",
            TitleMode::Hover => "Beim Überfahren mit der Maus",
            TitleMode::Never => "Nie",
        }
    }
}

/// Aktion bei Doppelklick auf die Titelzeile einer Box.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TitleDoubleClick {
    /// Sofort umbenennen (Standard).
    #[default]
    Rename,
    /// Ein-/Ausklappen.
    Collapse,
    /// Nichts tun.
    Nothing,
}

impl TitleDoubleClick {
    pub const ALL: [TitleDoubleClick; 3] = [
        TitleDoubleClick::Rename,
        TitleDoubleClick::Collapse,
        TitleDoubleClick::Nothing,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TitleDoubleClick::Rename => "Umbenennen",
            TitleDoubleClick::Collapse => "Einklappen/Ausklappen",
            TitleDoubleClick::Nothing => "Nichts",
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            TitleDoubleClick::Rename => 0,
            TitleDoubleClick::Collapse => 1,
            TitleDoubleClick::Nothing => 2,
        }
    }
}

/// Datumsformat der Uhr-Widgets.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ClockDateFormat {
    #[default]
    Dmy,
    Ymd,
    Dm,
}

impl ClockDateFormat {
    pub const ALL: [ClockDateFormat; 3] = [
        ClockDateFormat::Dmy,
        ClockDateFormat::Ymd,
        ClockDateFormat::Dm,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ClockDateFormat::Dmy => "TT.MM.JJJJ",
            ClockDateFormat::Ymd => "JJJJ-MM-TT",
            ClockDateFormat::Dm => "TT.MM.",
        }
    }
}

/// Verhalten beim Wechsel der Bildschirmauflösung (Screenshot 205949).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ResolutionMode {
    #[default]
    SavePerResolution,
    ForgetLayout,
}

impl ResolutionMode {
    pub const ALL: [ResolutionMode; 2] =
        [ResolutionMode::SavePerResolution, ResolutionMode::ForgetLayout];

    pub fn label(self) -> &'static str {
        match self {
            ResolutionMode::SavePerResolution => {
                "Positionen je Bildschirmauflösung merken"
            }
            ResolutionMode::ForgetLayout => "Mein Desktop-Layout nicht beibehalten",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub snap: bool,
    pub snap_step: f32,
    /// `IconSize`: Kantenlänge der Symbole in Pixeln.
    pub icon: f32,
    /// `IconSizeShow`: Beschriftungen anzeigen.
    pub labels: bool,
    /// Schriftgröße der Symbol-Beschriftungen in logischen Punkten.
    #[serde(default = "default_label_size")]
    pub label_size: f32,
    /// Eigene Zutat des Neubaus, nicht im Original belegt.
    pub show_grid: bool,
    /// `AutoArrangePro` -> `TListArrangement`.
    #[serde(default)]
    pub arrangement: Arrangement,
    /// `TViewStyle`, eigene Zutat des Neubaus (Steuerung der Ansicht).
    #[serde(default)]
    pub view: ViewStyle,
    /// `AutoHide`: Beschriftungen nur bei Auswahl zeigen (Auslegung).
    #[serde(default)]
    pub auto_hide: bool,

    // --- Felder der neuen Einstellungsseiten. Alle mit `serde(default)`,
    // damit alte `zonen.json` weiterhin laden.
    #[serde(default = "yes")]
    pub boxes_enabled: bool,
    #[serde(default = "yes")]
    pub double_click_hide: bool,
    #[serde(default = "yes")]
    pub show_on_start: bool,
    #[serde(default)]
    pub single_click_open: bool,
    #[serde(default = "yes")]
    pub auto_arrange_boxes: bool,
    #[serde(default)]
    pub keep_box_size: bool,
    #[serde(default = "yes")]
    pub avoid_icons: bool,
    #[serde(default = "yes")]
    pub show_counts: bool,
    #[serde(default = "yes")]
    pub keep_shortcut: bool,
    #[serde(default = "yes")]
    pub notify_new: bool,
    #[serde(default)]
    pub title_mode: TitleMode,
    /// Aktion bei Doppelklick auf die Titelzeile (Standard: Umbenennen).
    #[serde(default)]
    pub title_double_click: TitleDoubleClick,
    /// Hintergrund-Transparenz in Prozent (0 = deckend, 100 = durchsichtig).
    #[serde(default = "default_transparency")]
    pub transparency: u8,
    #[serde(default = "yes")]
    pub save_title_in_tab: bool,
    #[serde(default)]
    pub resolution_mode: ResolutionMode,
    #[serde(default = "default_hotkey_show")]
    pub hotkey_show: String,
    #[serde(default = "default_hotkey_toggle")]
    pub hotkey_toggle: String,
    #[serde(default)]
    pub autostart: bool,
    /// Echte Desktop-Symbole ausblenden, solange die Boxen sie darstellen.
    #[serde(default)]
    pub hide_desktop_icons: bool,
    #[serde(default)]
    pub seen_tab_hint: bool,
    #[serde(default)]
    pub auto_import_new: bool,
    /// Beim ersten Start automatisch einlesen und Kategorien anlegen.
    #[serde(default)]
    pub auto_import_first: bool,
    #[serde(default)]
    pub widget_clock: bool,
    #[serde(default)]
    pub widget_notes: bool,
    #[serde(default)]
    pub widget_pomodoro: bool,
    #[serde(default)]
    pub notes_text: String,
    /// Frei gewählte Widget-Positionen in logischen Pixeln (0,0 = automatisch).
    #[serde(default)]
    pub widget_pos: Vec<(f32, f32)>,
    #[serde(default)]
    pub widget_calendar: bool,
    #[serde(default)]
    pub calendar_ics: String,
    #[serde(default)]
    pub clock_date_format: ClockDateFormat,
    /// Aufräum-Assistent: Dateien älter als diese Zahl an Tagen melden.
    #[serde(default = "default_cleanup_age")]
    pub cleanup_age_days: u32,
    /// Aufräum-Assistent: Dateien ab dieser Größe (MB) melden.
    #[serde(default = "default_cleanup_large")]
    pub cleanup_large_mb: u32,
    /// Duplikatsuche über ganze Laufwerke: Mindestgröße in MB (0 = alle).
    #[serde(default = "default_drive_dup_min")]
    pub drive_dup_min_mb: u32,
    /// Cache- und Build-Ordner bei der Laufwerkssuche zusätzlich überspringen.
    /// System-, Programm- und AppData-Ordner sowie Systemdateien sind immer
    /// ausgeschlossen (unabhängig von dieser Option).
    #[serde(default = "yes")]
    pub drive_dup_skip_system: bool,
    /// Zielordner für gesammelte Duplikate (leer = Standard unter Dokumente).
    #[serde(default)]
    pub drive_dup_target: String,
    /// Ausgewählte Laufwerkswurzeln, mit ';' getrennt. Leer = alle festen.
    #[serde(default)]
    pub drive_dup_roots: String,
    /// Sicherungsordner der letzten Duplikat-Aktion (leer = keine).
    #[serde(default)]
    pub drive_dup_last_backup: String,
    /// Beim Start höchstens einmal täglich nach GitHub-Updates suchen.
    #[serde(default = "yes")]
    pub update_check: bool,
    /// Zeitpunkt der letzten Update-Prüfung (Unix-Sekunden).
    #[serde(default)]
    pub update_last_check: u64,
    /// Optionaler lokaler KI-Assistent (Ollama). Standardmäßig aus.
    #[serde(default)]
    pub ai_enabled: bool,
    #[serde(default = "default_ai_endpoint")]
    pub ai_endpoint: String,
    #[serde(default = "default_ai_model")]
    pub ai_model: String,
    /// Lokale Dokumentensuche: Suchordner, mit ';' getrennt. Leer = Standard.
    #[serde(default)]
    pub doc_folders: String,
    /// Auch Dateiinhalte durchsuchen (Text, DOCX/XLSX/PPTX, PDF-Textlayer).
    #[serde(default = "default_doc_content")]
    pub doc_content: bool,
    /// Alle Dateitypen statt nur Dokumente durchsuchen.
    #[serde(default)]
    pub doc_all_files: bool,
    /// Kommagetrennte Endungen; leer = Dokumenttypen.
    #[serde(default)]
    pub doc_extensions: String,
    /// OCR für Bild-Scans und PDFs ohne Textlayer (OCRia-nano-1/LiteParse).
    #[serde(default)]
    pub ocr_enabled: bool,
}

fn default_cleanup_age() -> u32 {
    90
}

fn default_cleanup_large() -> u32 {
    100
}

fn default_drive_dup_min() -> u32 {
    1
}

fn default_ai_endpoint() -> String {
    "http://127.0.0.1:11434/api/chat".to_string()
}

fn default_ai_model() -> String {
    // Sparmodus: läuft auch auf sehr langsamen PCs (ca. 1,2 GB Download).
    "qwen3.5:0.8b".to_string()
}

fn default_doc_content() -> bool {
    true
}

fn default_label_size() -> f32 {
    11.0
}

fn default_hotkey_show() -> String {
    "ALT + 6".to_string()
}

fn default_hotkey_toggle() -> String {
    "ALT + T".to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            snap: true,
            snap_step: 16.0,
            icon: 44.0,
            labels: true,
            label_size: 11.0,
            show_grid: false,
            arrangement: Arrangement::Default,
            view: ViewStyle::Icon,
            auto_hide: false,
            boxes_enabled: true,
            double_click_hide: true,
            show_on_start: true,
            single_click_open: false,
            auto_arrange_boxes: true,
            keep_box_size: false,
            avoid_icons: true,
            show_counts: false,
            keep_shortcut: true,
            notify_new: true,
            title_mode: TitleMode::Always,
            title_double_click: TitleDoubleClick::Rename,
            transparency: 35,
            save_title_in_tab: true,
            resolution_mode: ResolutionMode::SavePerResolution,
            hotkey_show: default_hotkey_show(),
            hotkey_toggle: default_hotkey_toggle(),
            autostart: false,
            hide_desktop_icons: false,
            seen_tab_hint: false,
            auto_import_new: false,
            auto_import_first: false,
            widget_clock: true,
            widget_notes: false,
            widget_pomodoro: false,
            notes_text: String::new(),
            widget_pos: Vec::new(),
            widget_calendar: false,
            calendar_ics: String::new(),
            clock_date_format: ClockDateFormat::Dmy,
            cleanup_age_days: default_cleanup_age(),
            cleanup_large_mb: default_cleanup_large(),
            drive_dup_min_mb: default_drive_dup_min(),
            drive_dup_skip_system: true,
            drive_dup_target: String::new(),
            drive_dup_roots: String::new(),
            drive_dup_last_backup: String::new(),
            update_check: true,
            update_last_check: 0,
            ai_enabled: false,
            ai_endpoint: default_ai_endpoint(),
            ai_model: default_ai_model(),
            doc_folders: String::new(),
            doc_content: true,
            doc_all_files: false,
            doc_extensions: String::new(),
            ocr_enabled: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Regeln -- eigene Zutat des Neubaus
// ---------------------------------------------------------------------------
//
// Im Original ist nur die Anordnung belegt (`AutoArrangePro`, ein
// `TListArrangement`). Ein Regelwerk, das Einträge nach Mustern in Zonen
// einsortiert, ist aus der statischen Analyse NICHT bewiesen; es setzt die
// Beschreibung des Herstellers ("grouping icons, files, folders, and
// shortcuts based on your rules") um. Aufbau, Auswertung und Ablage in
// `zonen.json` sind daher frei gewählt und dokumentiert.

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleKind {
    /// Endung des Dateinamens, z. B. `pdf`.
    Extension,
    /// Teil des Namens, ohne Rücksicht auf Groß-/Kleinschreibung.
    Name,
    /// Teil des übergeordneten Ordners.
    Folder,
    /// Art des Eintrags (`Datei`, `Ordner`, `Verknüpfung`).
    Kind,
}

impl RuleKind {
    pub const ALL: [RuleKind; 4] = [
        RuleKind::Extension,
        RuleKind::Name,
        RuleKind::Folder,
        RuleKind::Kind,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RuleKind::Extension => "Endung",
            RuleKind::Name => "Name enthält",
            RuleKind::Folder => "Ordner enthält",
            RuleKind::Kind => "Art",
        }
    }
}

/// Eine Regel: alles, was `pattern` erfüllt, wandert in die Zone `target`.
#[derive(Clone, Serialize, Deserialize)]
pub struct Rule {
    pub kind: RuleKind,
    pub pattern: String,
    pub target: String,
}

impl Rule {
    pub fn new(kind: RuleKind) -> Self {
        Rule {
            kind,
            pattern: String::new(),
            target: String::new(),
        }
    }

    /// Leere Muster treffen nichts -- sonst würde eine halb getippte Regel
    /// beim nächsten Lauf alles einsammeln.
    pub fn matches(&self, it: &Item) -> bool {
        let pat = self.pattern.trim();
        if pat.is_empty() {
            return false;
        }
        match self.kind {
            RuleKind::Extension => match it.name.rsplit_once('.') {
                Some((_, ext)) => ext.eq_ignore_ascii_case(pat.trim_start_matches('.')),
                None => false,
            },
            RuleKind::Name => it.name.to_lowercase().contains(&pat.to_lowercase()),
            RuleKind::Folder => {
                let parent = it
                    .path
                    .rsplit_once(['\\', '/'])
                    .map(|(p, _)| p)
                    .unwrap_or("");
                parent.to_lowercase().contains(&pat.to_lowercase())
            }
            RuleKind::Kind => {
                let label = it.kind.label();
                label.eq_ignore_ascii_case(pat)
                    || (matches!(it.kind, ItemKind::Shortcut)
                        && (pat.eq_ignore_ascii_case("Verkuerfung")
                            || pat.eq_ignore_ascii_case("Verknuepfung")))
            }
        }
    }
}

/// Ein Schnappschuss ist eine vollständige Kopie des Arbeitsblatts. Die
/// Daten liegen als JSON im Eintrag selbst; das hält die Sicherung an einer
/// Stelle und braucht keinen zweiten Dateityp.
#[derive(Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub name: String,
    pub date: String,
    /// "Automatisch" oder "Manuell"
    #[serde(default)]
    pub kind: String,
    /// Kurzbeschreibung der Ansicht, z. B. "4 Boxen"
    #[serde(default)]
    pub view: String,
    #[serde(default)]
    pub data: String,
}

/// Position und Breite einer Box in einem bestimmten Bildschirm-Schema.
#[derive(Clone, Serialize, Deserialize)]
pub struct ZoneLayout {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    #[serde(default)]
    pub h: f32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub version: u32,
    pub settings: Settings,
    pub zones: Vec<Zone>,
    pub next_id: u64,
    /// Eigene Zutat des Neubaus; ältere Dateien bleiben lesbar.
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Eigene Zutat des Neubaus; ältere Dateien bleiben lesbar.
    #[serde(default)]
    pub snapshots: Vec<Snapshot>,
    /// Pfade, die bereits automatisch aufgenommen wurden. Verhindert, dass
    /// ein bewusst aus einer Box entfernter Eintrag sofort wiederkommt.
    #[serde(default)]
    pub seen_paths: Vec<String>,
    /// Gespeicherte Box-Positionen je Bildschirmauflösung.
    #[serde(default)]
    pub zone_layouts: HashMap<String, Vec<ZoneLayout>>,
}

/// Lokales Datum im Format `TT.MM.JJJJ HH:MM`. Unter Windows über
/// `GetLocalTime`; auf anderen Systemen als Unix-Sekunden-Fallback.
pub fn now_label() -> String {
    #[cfg(target_os = "windows")]
    {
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
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(t: *mut SystemTime);
        }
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
        unsafe { GetLocalTime(&mut t) };
        return format!(
            "{:02}.{:02}.{} {:02}:{:02}",
            t.day, t.month, t.year, t.hour, t.minute
        );
    }
    #[cfg(not(target_os = "windows"))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("Unix {secs}")
    }
}

impl Workspace {
    /// Leerer Arbeitsbereich: nichts wird ungefragt angelegt.
    pub fn empty() -> Self {
        Workspace {
            version: 1,
            settings: Settings::default(),
            zones: Vec::new(),
            next_id: 1,
            rules: Vec::new(),
            snapshots: Vec::new(),
            seen_paths: Vec::new(),
            zone_layouts: HashMap::new(),
        }
    }

    pub fn demo() -> Self {
        let mut z1 = Zone::new(1, "Dokumente", 40.0, 40.0, 300.0, palette_color(0));
        z1.items = vec![
            item(r"C:\Users\Public\Documents\Notizen.txt"),
            item(r"C:\Users\Public\Documents\Angebot.docx"),
            item(r"C:\Users\Public\Documents\Rechnung.pdf"),
            item(r"C:\Users\Public\Documents\Archiv"),
        ];
        let mut z2 = Zone::new(2, "Projekte", 40.0, 300.0, 300.0, palette_color(1));
        z2.items = vec![
            item(r"C:\Users\Public\Projects\Website"),
            item(r"C:\Users\Public\Projects\App"),
            item(r"C:\Users\Public\Projects\Notizen.md"),
        ];
        let mut z3 = Zone::new(3, "Privat", 380.0, 40.0, 300.0, palette_color(3));
        z3.private = true;
        z3.set_password("1234");
        z3.items = vec![
            item(r"C:\Users\Public\Privat\Tagebuch.txt"),
            item(r"C:\Users\Public\Privat\Scans"),
        ];
        // Eine Zone mit ausdrücklichen Farben und Rundung, damit der
        // gemessene Parser und die Felder sichtbar werden.
        let mut z4 = Zone::new(4, "System", 380.0, 260.0, 300.0, palette_color(4));
        z4.bg = parse_color("#2A3038", 0);
        z4.frame = parse_color("#C86868", 0);
        z4.frame_width = 2;
        z4.round_ratio = 0.2;
        z4.items = vec![
            item(r"C:\Windows\explorer.exe"),
            item(r"C:\Windows\System32\notepad.exe"),
            item(r"C:\Windows\System32\calc.exe"),
        ];
        Workspace {
            version: 1,
            settings: Settings::default(),
            zones: vec![z1, z2, z3, z4],
            next_id: 5,
            rules: Vec::new(),
            snapshots: Vec::new(),
            seen_paths: Vec::new(),
            zone_layouts: HashMap::new(),
        }
    }

    /// Legt eine Sicherung an. Die Sicherung enthält keine weiteren
    /// Sicherungen, damit sie nicht rekursiv wächst.
    pub fn create_snapshot(&mut self, name: &str, kind: &str) -> bool {
        let mut copy = self.clone();
        copy.snapshots.clear();
        let data = match serde_json::to_string(&copy) {
            Ok(s) => s,
            Err(_) => return false,
        };
        let view = format!("{} Boxen", self.zones.len());
        self.snapshots.insert(
            0,
            Snapshot {
                name: name.to_string(),
                date: now_label(),
                kind: kind.to_string(),
                view,
                data,
            },
        );
        true
    }

    /// Stellt eine Sicherung wieder her; die Sicherungsliste selbst bleibt
    /// erhalten, damit man mehrere Stände vergleichen kann.
    pub fn restore_snapshot(&mut self, index: usize) -> bool {
        let data = match self.snapshots.get(index) {
            Some(s) => s.data.clone(),
            None => return false,
        };
        let mut restored: Workspace = match serde_json::from_str(&data) {
            Ok(w) => w,
            Err(_) => return false,
        };
        restored.snapshots = self.snapshots.clone();
        restored.version = self.version;
        *self = restored;
        true
    }
}

pub fn item(path: &str) -> Item {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path).to_string();
    Item {
        name,
        path: path.to_string(),
        kind: ItemKind::File,
        color: 0,
    }
}

pub fn item_from_path(p: &std::path::Path) -> Item {
    let is_dir = p.is_dir();
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| p.to_string_lossy().to_string());
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let kind = if is_dir {
        ItemKind::Folder
    } else if ext.eq_ignore_ascii_case("lnk") || ext.eq_ignore_ascii_case("url") {
        ItemKind::Shortcut
    } else {
        ItemKind::File
    };
    Item {
        name,
        path: p.to_string_lossy().to_string(),
        kind,
        color: 0,
    }
}

// ---------------------------------------------------------------------------
// Ablage: config.ini neben dem Programm
// ---------------------------------------------------------------------------

/// Verzeichnis der laufenden Programmdatei. Nur noch als Altlast-Fallback:
/// Ein Programm unter `C:\Program Files` darf dort nicht schreiben.
pub fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Beschreibbares Benutzerverzeichnis. `%APPDATA%\EasyDesk` entspricht dem,
/// was unter Windows für Anwendungsdaten vorgesehen ist; ohne `APPDATA`
/// bleibt der Programmordner als Notlösung.
pub fn app_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(resolve_app_dir).clone()
}

/// Früherer Datenordner. Wird nur für die einmalige Migration gelesen.
pub fn old_app_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(|v| PathBuf::from(v).join("iEasyDesk"))
}

fn resolve_app_dir() -> PathBuf {
    let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) else {
        return base_dir();
    };
    let root = PathBuf::from(appdata);
    let new = root.join("EasyDesk");
    let old = root.join("iEasyDesk");
    // Einmalige, verlustfreie Migration. Schlägt sie fehl (z. B. weil noch
    // eine alte Instanz Dateien hält), bleibt der alte Ordner aktiv.
    if !new.exists() && old.exists() && std::fs::rename(&old, &new).is_ok() {
        return new;
    }
    if new.exists() || !old.exists() {
        new
    } else {
        old
    }
}

/// Ersetzt den alten AppData-Präfix in gespeicherten Box-Pfaden, nachdem der
/// Datenordner umbenannt wurde. Nur umschreiben, wenn die Datei am neuen Ort
/// liegt oder am alten Ort fehlt.
fn redirect_old_path(path: &str, old_prefix: &str, new_prefix: &str) -> String {
    let lower = path.to_ascii_lowercase();
    let old_lower = old_prefix.to_ascii_lowercase();
    if !lower.starts_with(&old_lower) {
        return path.to_string();
    }
    let suffix = &path[old_prefix.len()..];
    let candidate = format!("{new_prefix}{suffix}");
    let old_exists = std::path::Path::new(path).exists();
    let new_exists = std::path::Path::new(&candidate).exists();
    if new_exists || !old_exists {
        candidate
    } else {
        path.to_string()
    }
}

/// Korrigiert die in `zonen.json` gespeicherten Pfade nach der Umbenennung
/// des Datenordners. Die Box-Zuordnung selbst bleibt unverändert.
pub fn migrate_workspace_paths(ws: &mut Workspace) {
    let Some(old) = old_app_dir() else {
        return;
    };
    let new = app_dir();
    if old == new {
        return;
    }
    let old_prefix = old.to_string_lossy().to_string();
    let new_prefix = new.to_string_lossy().to_string();
    for z in &mut ws.zones {
        for it in &mut z.items {
            it.path = redirect_old_path(&it.path, &old_prefix, &new_prefix);
        }
    }
    // Schnappschüsse enthalten den kompletten Workspace als JSON-Text.
    // Dort sind Backslashes doppelt escaped; beide Formen ersetzen.
    let old_json = old_prefix.replace('\\', "\\\\");
    let new_json = new_prefix.replace('\\', "\\\\");
    for s in &mut ws.snapshots {
        if s.data.contains(&old_prefix) || s.data.contains(&old_json) {
            s.data = s.data.replace(&old_json, &new_json);
            s.data = s.data.replace(&old_prefix, &new_prefix);
        }
    }
}

pub fn ensure_dir() -> std::io::Result<()> {
    std::fs::create_dir_all(app_dir())
}

pub fn data_file() -> PathBuf {
    app_dir().join("zonen.json")
}

pub fn config_path() -> PathBuf {
    app_dir().join("config.ini")
}

/// Alte Ablage neben der EXE -- wird beim ersten Start noch gelesen, damit
/// vorhandene Zonen nicht verloren gehen.
pub fn legacy_data_file() -> PathBuf {
    base_dir().join("zonen.json")
}

pub fn legacy_config_path() -> PathBuf {
    base_dir().join("config.ini")
}

/// Abschnitt der Zonen. Gemessen: Zeichenkette `DesktopIcon_` bei
/// `MEM 0x00b004cc`, in `FN 0x00aff170` fünfmal je Zone mit dem Namen
/// zusammengesetzt.
pub const ZONE_PREFIX: &str = "DesktopIcon_";

/// Abschnitt der allgemeinen Schlüssel. **Erfunden** -- im Original nicht
/// beobachtet; die Schlüsselnamen darin sind es aber wohl.
pub const GENERAL_SECTION: &str = "General";

pub type IniSections = Vec<(String, Vec<(String, String)>)>;

fn ini_key<'a>(keys: &'a [(String, String)], name: &str) -> Option<&'a str> {
    keys.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn ini_num(v: &str) -> Option<f64> {
    let t = v.trim();
    if let Some(rest) = t.strip_prefix('$') {
        return u32::from_str_radix(rest, 16).ok().map(|n| n as f64);
    }
    if let Some(rest) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u32::from_str_radix(rest, 16).ok().map(|n| n as f64);
    }
    t.replace(',', ".").parse::<f64>().ok()
}

fn ini_int(v: &str) -> Option<i64> {
    ini_num(v).map(|n| n as i64)
}

fn ini_bool(v: &str) -> bool {
    let t = v.trim().to_ascii_lowercase();
    if matches!(t.as_str(), "true" | "yes" | "ja" | "on" | "an") {
        return true;
    }
    ini_int(&t).map(|n| n != 0).unwrap_or(false)
}

/// Kleiner INI-Leser: `[Abschnitt]`, `Schlüssel=Wert`, `;` und `#` am
/// Zeilenanfang sind Kommentar. Reihenfolge bleibt erhalten, doppelte
/// Abschnitte werden zusammengeführt.
pub fn parse_ini(text: &str) -> IniSections {
    let mut out: IniSections = Vec::new();
    let mut current: Option<usize> = None;
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            if let Some(end) = rest.find(']') {
                let name = rest[..end].trim().to_string();
                match out.iter().position(|(n, _)| n.eq_ignore_ascii_case(&name)) {
                    Some(i) => current = Some(i),
                    None => {
                        out.push((name, Vec::new()));
                        current = Some(out.len() - 1);
                    }
                }
                continue;
            }
        }
        if let Some(eq) = line.find('=') {
            if let Some(i) = current {
                let key = line[..eq].trim().to_string();
                let val = line[eq + 1..].trim().to_string();
                if !key.is_empty() {
                    out[i].1.push((key, val));
                }
            }
        }
    }
    out
}

/// Zonenname als INI-Abschnitt: `]`, Zeilenumbrüche und Leerraum am Rand
/// werden ersetzt, weil sie den Abschnitt unlesbar machen würden.
pub fn section_for(title: &str) -> String {
    let mut name: String = title
        .chars()
        .map(|c| match c {
            ']' | '[' | '\r' | '\n' | '\t' => '_',
            c => c,
        })
        .collect();
    name = name.trim().to_string();
    if name.is_empty() {
        name = "Zone".to_string();
    }
    format!("{}{}", ZONE_PREFIX, name)
}

/// `config.ini` in ein geladenes Arbeitsblatt einmischen.
pub fn apply_config(ws: &mut Workspace, text: &str) {
    // Neue Dateien schreiben Delphi-BGR; alte Dateien dieses Nachbaus
    // schrieben RGB. Die Markierung entscheidet, ohne Altdateien zu brechen.
    let dollar_is_bgr = text.contains("farbformat=delphi-bgr");
    for (name, keys) in parse_ini(text) {
        if name.eq_ignore_ascii_case(GENERAL_SECTION) {
            let s = &mut ws.settings;
            if let Some(v) = ini_key(&keys, "IconSize") {
                if let Some(n) = ini_num(v) {
                    s.icon = (n as f32).clamp(16.0, 128.0);
                }
            }
            if let Some(v) = ini_key(&keys, "IconSizeShow") {
                s.labels = ini_bool(v);
            }
            if let Some(v) = ini_key(&keys, "LabelSize") {
                if let Some(n) = ini_num(v) {
                    s.label_size = (n as f32).clamp(7.0, 24.0);
                }
            }
            if let Some(v) = ini_key(&keys, "AutoHide") {
                s.auto_hide = ini_bool(v);
            }
            if let Some(v) = ini_key(&keys, "AutoStart") {
                s.autostart = ini_bool(v);
            }
            if let Some(v) = ini_key(&keys, "HideDesktopIcons") {
                s.hide_desktop_icons = ini_bool(v);
            }
            if let Some(v) = ini_key(&keys, "AutoImportNew") {
                s.auto_import_new = ini_bool(v);
            }
            if let Some(v) = ini_key(&keys, "AutoArrangePro") {
                s.arrangement = Arrangement::from_i64(ini_int(v).unwrap_or(0));
            }
            continue;
        }
        let title = match name.strip_prefix(ZONE_PREFIX) {
            Some(t) => t.to_string(),
            None => continue,
        };
        if let Some(z) = ws.zones.iter_mut().find(|z| z.title == title) {
            if let Some(v) = ini_key(&keys, "BackgroundColor") {
                z.bg = parse_color_ex(v, 0, dollar_is_bgr);
            }
            if let Some(v) = ini_key(&keys, "FrameColor") {
                z.frame = parse_color_ex(v, 0, dollar_is_bgr);
            }
            if let Some(v) = ini_key(&keys, "FrameWidth") {
                z.frame_width = ini_int(v).unwrap_or(0) as i32;
            }
            if let Some(v) = ini_key(&keys, "RoundRatio") {
                z.round_ratio = ini_num(v).unwrap_or(0.0);
            }
            if let Some(v) = ini_key(&keys, "IconRatio") {
                z.icon_ratio = ini_num(v).unwrap_or(0.0);
            }
        }
    }
}

/// Inhalt der zu schreibenden `config.ini`.
pub fn config_text(ws: &Workspace) -> String {
    let s = &ws.settings;
    let mut out = String::new();
    out.push_str("; Zonen -- config.ini\r\n");
    out.push_str("; Aufbau wie im Original: je Zone ein Abschnitt DesktopIcon_<Name>\r\n");
    out.push_str("; mit BackgroundColor, FrameColor, FrameWidth, RoundRatio, IconRatio.\r\n");
    out.push_str("; Der Abschnitt [General] ist eine eigene Zutat des Neubaus.\r\n");
    out.push_str("; farbformat=delphi-bgr: Farben stehen als $00BBGGRR wie im Original.\r\n\r\n");
    out.push_str(&format!("[{}]\r\n", GENERAL_SECTION));
    out.push_str(&format!("IconSize={:.0}\r\n", s.icon));
    out.push_str(&format!("IconSizeShow={}\r\n", if s.labels { 1 } else { 0 }));
    out.push_str(&format!("LabelSize={:.1}\r\n", s.label_size));
    out.push_str(&format!(
        "AutoArrangePro={}\r\n",
        s.arrangement.as_i64()
    ));
    out.push_str(&format!("AutoHide={}\r\n", if s.auto_hide { 1 } else { 0 }));
    out.push_str(&format!("AutoStart={}\r\n", if s.autostart { 1 } else { 0 }));
    out.push_str(&format!(
        "HideDesktopIcons={}\r\n",
        if s.hide_desktop_icons { 1 } else { 0 }
    ));
    out.push_str(&format!(
        "AutoImportNew={}\r\n",
        if s.auto_import_new { 1 } else { 0 }
    ));
    for z in &ws.zones {
        out.push_str(&format!("\r\n[{}]\r\n", section_for(&z.title)));
        out.push_str(&format!("BackgroundColor={}\r\n", color_to_ini(z.bg)));
        out.push_str(&format!("FrameColor={}\r\n", color_to_ini(z.frame)));
        out.push_str(&format!("FrameWidth={}\r\n", z.frame_width));
        out.push_str(&format!("RoundRatio={:.4}\r\n", z.round_ratio));
        out.push_str(&format!("IconRatio={:.4}\r\n", z.icon_ratio));
    }
    out
}

pub fn save_config(ws: &Workspace) -> std::io::Result<()> {
    ensure_dir()?;
    std::fs::write(config_path(), config_text(ws))
}

pub fn load_config(ws: &mut Workspace) {
    if let Ok(text) = std::fs::read_to_string(config_path()) {
        apply_config(ws, &text);
    } else if let Ok(text) = std::fs::read_to_string(legacy_config_path()) {
        apply_config(ws, &text);
    }
}

/// Ordnet die Einträge nach den Regeln neu und gibt zurück, wie viele
/// Einträge die Zone gewechselt haben. Reine Rechnung: kein Zugriff auf
/// die Platte, kein Speichern -- das macht der Aufrufer, damit der Status
/// nur einmal gesetzt wird.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_roundtrip_and_storage() {
        let mut z = Zone::new(1, "Test", 0.0, 0.0, 300.0, 0x5C8CD6);
        z.set_password("geheim");
        assert!(z.check_password("geheim"));
        assert!(!z.check_password("falsch"));
        #[cfg(target_os = "windows")]
        assert!(z.password.starts_with("dpapi:"));
    }

    #[test]
    fn config_color_roundtrip() {
        let c = parse_color("#5C8CD6", 0);
        let ini = color_to_ini(c);
        assert_eq!(parse_color_ex(&ini, 0, true), c);
    }

    #[test]
    fn item_color_defaults_and_roundtrips() {
        // Alte zonen.json ohne "color" muss weiter laden.
        let old = r#"{"name":"Archiv","path":"C:\\Boxen\\Archiv","kind":"Folder"}"#;
        let it: Item = serde_json::from_str(old).unwrap();
        assert_eq!(it.color, 0);
        assert!(it.is_folder());
        let mut colored = it.clone();
        colored.color = folder_palette_color(2);
        let text = serde_json::to_string(&colored).unwrap();
        let back: Item = serde_json::from_str(&text).unwrap();
        assert_eq!(back.color, colored.color);
    }

    #[test]
    fn box_path_prefix_is_migrated() {
        let root = std::env::temp_dir().join(format!("easydesk-path-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let old = root.join("iEasyDesk").join("Boxen");
        let new = root.join("EasyDesk").join("Boxen");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        let old_file = old.join("Test.lnk");
        let new_file = new.join("Test.lnk");
        std::fs::write(&old_file, b"x").unwrap();
        std::fs::rename(&old_file, &new_file).unwrap();
        let old_prefix = root.join("iEasyDesk").to_string_lossy().to_string();
        let new_prefix = root.join("EasyDesk").to_string_lossy().to_string();
        // Datei liegt schon am neuen Ort, der gespeicherte Pfad zeigt noch alt.
        assert_eq!(
            redirect_old_path(&old_file.to_string_lossy(), &old_prefix, &new_prefix),
            new_file.to_string_lossy()
        );
        // Noch vorhandene Datei im alten Ordner bleibt unangetastet.
        let still_old = old.join("Andere.lnk");
        std::fs::write(&still_old, b"y").unwrap();
        assert_eq!(
            redirect_old_path(&still_old.to_string_lossy(), &old_prefix, &new_prefix),
            still_old.to_string_lossy()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn snapshot_restore() {
        let mut ws = Workspace::demo();
        let zones = ws.zones.len();
        assert!(ws.create_snapshot("Test", "Manuell"));
        ws.zones.clear();
        assert!(ws.restore_snapshot(0));
        assert_eq!(ws.zones.len(), zones);
        assert_eq!(ws.snapshots.len(), 1);
    }
}

pub fn apply_rules(ws: &mut Workspace) -> usize {
    if ws.rules.is_empty() {
        return 0;
    }
    // Erst sammeln, dann umbauen: die Regeln sollen während des Umbaus
    // nicht mehr gebraucht werden, und der Borrow endet vor dem Verschieben.
    let mut plan: Vec<(usize, Item, String)> = Vec::new();
    for (zi, z) in ws.zones.iter().enumerate() {
        for it in z.items.iter() {
            for r in ws.rules.iter() {
                let target = r.target.trim();
                if target.is_empty() || target.eq_ignore_ascii_case(&z.title) {
                    continue;
                }
                if r.matches(it) {
                    plan.push((zi, it.clone(), target.to_string()));
                    break;
                }
            }
        }
    }
    if plan.is_empty() {
        return 0;
    }
    let mut moved = 0usize;
    for (zi, it, target) in plan {
        // Zielzone suchen oder neu anlegen.
        let mut found = ws
            .zones
            .iter()
            .position(|z| z.title.eq_ignore_ascii_case(&target));
        if found.is_none() {
            let id = ws.next_id;
            ws.next_id += 1;
            let k = ws.zones.len();
            let x = 40.0 + 340.0 * ((k % 3) as f32);
            let y = 40.0 + 260.0 * ((k / 3) as f32);
            let frame = palette_color(k);
            ws.zones.push(Zone::new(id, &target, x, y, 300.0, frame));
            found = Some(ws.zones.len() - 1);
        }
        let ti = match found {
            Some(i) => i,
            None => continue,
        };
        if ti == zi {
            continue;
        }
        let pos = ws.zones[zi]
            .items
            .iter()
            .position(|x| x.path == it.path && x.name == it.name);
        if let Some(pos) = pos {
            let item = ws.zones[zi].items.remove(pos);
            ws.zones[ti].items.push(item);
            moved += 1;
        }
    }
    moved
}
