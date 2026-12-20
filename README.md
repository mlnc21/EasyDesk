# EasyDesk

**Version 0.42.2** · Windows-Desktop-Organizer mit echten Desktop-Boxen · Rust + eframe/egui · werbefrei, ohne Cloud, ohne Konto.

EasyDesk ordnet Desktop-Symbole in frei platzierbare, halbtransparente Boxen. Die Boxen liegen über dem Windows-Desktop, aber unter normalen Fenstern. Symbole lassen sich per Drag-and-drop zwischen Boxen und dem Desktop verschieben; Sortieren, Einklappen, Scrollen und überlappungsfreies Anordnen sind integriert.

## Screenshots

| Boxen | Ordner verwalten |
|---|---|
| ![EasyDesk: Boxen mit ausgewählter Box](docs/screenshots/boxen.png) | ![EasyDesk: Ordner in einer Box verwalten](docs/screenshots/ordner.png) |

> Die Screenshots stammen aus einem neutralen Testprofil ohne Benutzernamen oder persönliche Dateien; sichtbare Pfade sind Windows-Standardpfade.

---

## 1. Funktionen

- **Desktop-Boxen** mit Titelzeile, Farbe, Transparenz, Rahmen und frei wählbarer Größe/Position.
- **Echte Windows-Symbole**: Verknüpfungen, Dateien und Ordner werden über die Shell-Icons dargestellt.
- **Drag-and-drop**:
  - Box → Box
  - Box → Desktop
  - Desktop → Box
  - sichtbarer Ghost + markierte Zielzelle
- **Sortieren** je Box: Name A–Z, Name Z–A, Typ, zuletzt geändert, manuell.
- **Einklappen/Ausklappen** über Chevron oder Kontextmenü.
- **Doppelklick auf die Titelzeile**: standardmäßig **sofort umbenennen** (Dialog mit fokussiertem Feld); in den Einstellungen wahlweise „Einklappen/Ausklappen“ oder „Nichts“. Der Einklapp-Chevron ist ein eigener Button: Ein Doppelklick darauf klappt nur ein/aus und löst nie die Titel-Aktion aus.
- **Box löschen**: der Inhalt wandert automatisch zurück auf den Desktop.
- **Titelmodi**: immer, beim Überfahren, nie.
- **Scrollen** in verkleinerten Boxen per Mausrad, mit sichtbarem Scrollbalken.
- **Überlappungsfreies Anordnen** aller Boxen (Button im Layout-Tab, automatisch beim Auflösungswechsel).
- **Tabs** in einer Box (gleiche Tab-Gruppe = gemeinsame Titelleiste).
- **Widgets**: Uhr, iNotes, iPomodoro, Termin (ICS).
- **Wandbild pro Monitor** inkl. Windows-Anzeigemodus (Füllen, Einpassen, Zentriert, Gestreckt, Kacheln, Gespannt).
- **Regeln, Snapshots, Passwortschutz** (DPAPI), Ordner-Portale, Suche.
- **Aufräum-Assistent**: findet Duplikate (Größe + Inhalts-Hash), alte und große Dateien, fehlende Box-Einträge, verwaiste Dateien in der Box-Ablage sowie leere Boxen. Vorschläge werden erst nach Klick ausgeführt; Löschen geht nur in den Windows-Papierkorb.
- **Zuordnungsvorschläge**: neue Desktop-Symbole werden anhand von Regeln, Kategorie und Box-Titel passenden Boxen vorgeschlagen.
- **Befehlspalette** (`Strg+K`): deutsche Kurzbefehle wie `sortiere Spiele nach Name`, `verschiebe Blender.lnk nach Spiele`, `räume auf`.
- **Desktop automatisch organisieren:** `organisiere meinen desktop` oder `erstelle sinnvolle boxen und sortiere meinen desktop` erzeugt Kategorien wie Spiele, Browser, Grafik & 3D, Büro, System & Tools und verschiebt die nicht zugeordneten Desktop-Symbole hinein. Vorschau und Undo inklusive.
- **Sicherer Auto-Import:** Beim ersten Beobachten werden vorhandene Desktop-Symbole als gesehen markiert; nur danach neu erscheinende Symbole landen in „Neue Symbole“. Ein leerer `seen_paths`-Puffer verschiebt nicht mehr den ganzen Desktop.
- **Boxen und Widgets bleiben im Arbeitsbereich:** Verschieben und Größenändern werden auf den sichtbaren Desktop begrenzt; Boxen und Widgets können sich nicht gegenseitig oder untereinander überlagern. Neue Boxen werden nur auf einem freien Platz angelegt; Widgets weichen belegten Bereichen automatisch aus.
- **Sofortige Aktualisierung:** Einstellungen und Box-Anpassungen werden ohne Hover oder Klick auf alle Boxen und Widgets angewendet.
- **Lokale Dokumentensuche:** Eigene Seite „Dokumente“ durchsucht Dokumente, Desktop und Downloads nach Namen, Pfad und Dateiinhalt; eigene Ordner (z. B. OneDrive) lassen sich bewusst eintragen. Inhalte werden aus Textdateien, DOCX/XLSX/PPTX (XML) und PDF-Textlayern gelesen; Treffer lassen sich öffnen oder im Explorer zeigen. Suchordner und Dateitypen sind einstellbar, die Suche läuft im Hintergrund mit Zeitlimit.
- **KI-Suche:** Ein lokales Modell übersetzt eine natürliche Anfrage wie „Unterlagen zur Steuer 2025“ in Suchbegriffe, Dateitypen und die Entscheidung „Inhalt durchsuchen“. Die KI erhält **nur die Suchanfrage**, niemals Dateinamen, Pfade oder Inhalte; Cloud-Tags bleiben gesperrt. Ohne KI funktioniert die normale Suche weiter.
- **Festplatten-Duplikate:** Auf „Aufräumen“ durchsucht ein Hintergrundscan ausgewählte Laufwerke nach gleichen Dateien (Mindestgröße; Windows-, Programm-, AppData- und Systemordner sowie Systemdateien sind **immer** ausgeschlossen, Cache-/Build-Ordner optional). Gruppen lassen sich prüfen, die zu behaltende Datei wählen und die übrigen entweder in einen strukturierten Sammelordner (`Datum/Kategorie/Gruppe` mit `quellen.txt`) verschieben oder nach Bestätigung in den Papierkorb legen. **Vor jedem Verschieben/Löschen wird eine Sicherung unter `<Ziel>\Sicherung\<Datum>` angelegt und im Manifest protokolliert; ohne erfolgreiche Sicherung wird keine Datei angefasst.** Über „Ursprung wiederherstellen“ lassen sich die Dateien an ihre Originalpfade zurückholen. Vor jeder Aktion wird byteweise verglichen; Systempfade und Cloud-Platzhalter bleiben unangetastet.
- **Ordner in Boxen:** Echte Ordner lassen sich in einer Box anlegen („Neuer Ordner“ im Panel oder im Rechtsklick-Menü der Box), umbenennen, öffnen und einfärben. Dafür gibt es die eigene Registerkarte **„Ordner“** mit einer ausgerichteten Verwaltungsliste; das native Menü bietet dieselben Aktionen plus „Aus Box entfernen (auf den Desktop)“. Dateien und Ordner aus derselben oder einer anderen Box sowie direkt aus dem Explorer können auf einen Ordner gezogen werden; sie werden physisch in den Ordner verschoben, verschwinden aus der Quellbox und der Zielordner bleibt stehen. Namen werden nicht überschrieben, Selbst-/Unterordner-Drops sind gesperrt. Ordnerfarben werden in `zonen.json` gespeichert; `0` verwendet wieder das System-Symbol.
- **Stabile Boxgrößen:** Manuelles Verkleinern/Vergrößern bleibt erhalten; die App aktiviert dafür automatisch „Manuelle Boxhöhe beibehalten“, statt die Höhe wieder auf die automatische Inhaltshöhe zu setzen.
- **Start, Vorschau und Rückmeldung:** Das Einstellungsfenster startet mittig im Arbeitsbereich des Monitors und wird bei hoher DPI oder kleinen Bildschirmen automatisch passend verkleinert. Die Hintergrundbilder-Seite zeigt eine echte Bildvorschau; kurze Status- und Fehlermeldungen erscheinen als Hinweis im Inhaltsbereich. Oberfläche und Doku verwenden echte deutsche Umlaute; ASCII-Befehle wie `raeume auf` bleiben als Aliase gültig.
- **Updates:** Die Seite „Update“ prüft die neueste GitHub-Version (`mlnc21/EasyDesk`) höchstens einmal täglich im Hintergrund. Downloads sind auf GitHub-Release-URLs begrenzt, werden per SHA256 geprüft und erst nach Bestätigung durch einen separaten Updater ersetzt; bei Fehlern bleibt die bisherige Version erhalten. Es gibt keine Telemetrie.
- **Beenden und Start:** Beim echten Beenden (Seitenleiste oder Tray) wandern alle Symbole aus den Boxen zurück auf den Desktop. Beim nächsten Start schiebt EasyDesk dieselben Einträge wieder in ihre Boxen; die Zuordnung bleibt erhalten. Das Schließen mit **X** blendet nur aus.
- **Einheitlicher Name:** Anwendung, Fenster, Tray, Autostart, EXE und Datenordner heißen **EasyDesk**. Ein vorhandener alter Datenordner `%APPDATA%\iEasyDesk` wird beim ersten Start automatisch nach `%APPDATA%\EasyDesk` umbenannt, inklusive aller gespeicherten Box-Pfade.
- **Mehrstufiges Undo/Redo:** Bis zu 30 Aktionen inklusive Datei-Moves, mit Verlauf und Strg+Z/Strg+Y.
- **Selbsttest und Reparatur:** Prüft Konfiguration, Sicherung, fehlende/verwaiste Einträge und Überlappungen; repariert nach vorheriger Sicherung.
- **Regel-Vorschau und Suchfilter:** Treffer je Regel vor dem Anwenden; Suche nach Boxen/Desktop, Kategorie und optional Dateiinhalt.
- **Sicherung zurückspielen:** Letzte Desktop-Sicherung wiederherstellen; die aktuelle Box-Ablage bleibt als `Boxen-vor-restore-*` erhalten.
- **Optionaler lokaler KI-Assistent**: eigene Seite „KI“ mit Ein/Aus, Profilen (Sparmodus/Balance/Qualität) und frei wählbarem Modell-Tag. Standardmäßig aus, nur `127.0.0.1`/`localhost`, keine Cloud, keine Telemetrie. Sparmodus-Default: `qwen3.5:0.8b` (ca. 1,2 GB).
- **Hotkeys**: `ALT+6` Fenster, `ALT+T` Boxen ein-/ausblenden, `ALT+F` Suche, `Strg+K` Befehlspalette.
- **DPI-fähig**, getestet bei 250 % (3456×2160, Arbeitsbereich 3456×2040).
- **Kein Konsolenfenster**, **keine Werbung**, **keine Cloud-Konten**; Netzwerk nur für die abschaltbare GitHub-Updateprüfung (nur Release-Metadaten/EXE) und die optionale lokale KI auf `127.0.0.1`. Keine Telemetrie.

---

## 2. Schnellstart

### Fertige Version
Lade `EasyDesk.exe` und `EasyDesk.exe.sha256` aus dem neuesten
[GitHub-Release](https://github.com/mlnc21/EasyDesk/releases/latest) und
prüfe die Prüfsumme vor dem Start. In der Seitenleiste muss die Version
**0.42.2** stehen.

> **Nur eine Instanz:** Läuft bereits eine ältere EasyDesk-Instanz, zeigt die neue EXE einen Hinweis und beendet sich. Alte Instanz im Tray-Menü oder Task-Manager beenden, dann die neue EXE erneut starten.

### Aus dem Quellcode bauen
```powershell
cd app
cargo build --release
cargo test --release
```
Ergebnis: `app\target\release\easydesk.exe` (als `EasyDesk.exe` kopierbar).

Voraussetzungen: Windows 10/11, Rust-Toolchain (stable, MSVC), keine weiteren Dienste.

Jeder Push auf `main` startet den Workflow und erzeugt/aktualisiert das Release
`v<Version aus app/Cargo.toml>`. Für ein neues Release muss die Version dort
erhöht werden; sonst werden nur die Assets des bestehenden Releases ersetzt.
Das Release ist nicht code-signiert; die veröffentlichte SHA256 bindet die EXE
an das GitHub-Release.

---

## 3. Bedienung

| Aktion | Bedienung |
|---|---|
| Box verschieben | Titelzeile ziehen |
| Box verkleinern/vergrößern | Rand oder Ecke ziehen (Mauszeiger ändert sich) |
| Box einklappen/ausklappen | Chevron oben rechts oder Kontextmenü |
| Box umbenennen | Doppelklick auf Titelzeile (Standard) oder Kontextmenü |
| Box löschen | Kontextmenü oder „Entfernen“ im Erscheinungsbild; Inhalt geht zurück auf den Desktop |
| Box sortieren | Rechtsklick auf Titelzeile → Sortieren |
| Aufräumen | Seitenleiste "Aufräumen" → "Desktop & Boxen prüfen" |
| Festplatten-Duplikate | Aufräumen → "Festplatten-Duplikate" → Laufwerke wählen → "Laufwerke scannen" |
| Update suchen | Seitenleiste "Update" → "Jetzt nach Updates suchen" |
| Befehl eingeben | `Strg+K` oder Knopf "Befehl" |
| Lokale KI nutzen | Seitenleiste "KI" → Assistent aktivieren, Profil/Modell wählen (Ollama) |
| Symbol verschieben | Symbol ziehen; Ghost folgt, Zielzelle wird umrahmt |
| Symbol auf Desktop legen | Symbol außerhalb aller Boxen loslassen |
| Symbol vom Desktop in Box | Symbol vom Desktop in die Box ziehen |
| Mehrfachauswahl | Strg+Klick oder Gummiband in der Box |
| In Box scrollen | Mausrad über der Box |
| Boxen anordnen | Layout-Tab → „Boxen jetzt überlappungsfrei anordnen“ |
| Einstellungen ausblenden | Fenster mit **X** schließen (nicht minimieren) |
| App beenden | Seitenleiste „Beenden“ oder Tray-Menü |

**Hinweis:** Beim Schließen wird das Einstellungsfenster als 1×1-Fenster geparkt, damit der Hintergrund-Update-Loop weiterläuft. Wird es doch minimiert, stellt ein Watchdog es binnen 200 ms wieder her und parkt es erneut.

---

### 3.1 Aufräumen und lokale KI (optional)

Der Aufräum-Assistent arbeitet vollständig offline. Er zeigt nur Funde an; verschoben oder in den Papierkorb gelegt wird erst nach einem Klick. Vor jeder Papierkorb-Aktion wird ein Undo-Punkt gesetzt.

Die Befehlspalette versteht feste Befehle ohne KI, darunter auch den breiten Befehl `organisiere meinen desktop` bzw. `erstelle sinnvolle boxen und sortiere meinen desktop`. Die App gruppiert dann regelbasiert nach Kategorien und Regeln; das funktioniert auch ohne Modell. Für freie Formulierungen kann zusätzlich ein lokales Ollama-Modell verwendet werden:

```powershell
ollama pull qwen3.5:0.8b
ollama serve
```

Danach in der Seitenleiste unter **KI** aktivieren. Endpunkt `http://127.0.0.1:11434/api/chat` und Modell `qwen3.5:0.8b` sind voreingestellt; der Assistent ist standardmäßig **aus**. Er akzeptiert ausschließlich `127.0.0.1`/`localhost`, zeigt jede Aktion als Vorschau und führt sie erst nach Bestätigung aus. Eigene Modell-Tags sind im Feld „Modell-Tag“ frei eintragbar.

| Profil | Modell | Download | Tempo | Deutsch | Empfehlung |
|---|---|---:|---|---|---|
| **Sparmodus (Standard)** | `qwen3.5:0.8b` | ca. 1,2 GB | unter 1 s | schwach | Auch auf sehr langsamen 4-GB-PCs |
| Balance | `qwen3.5:4b` | ca. 3,3-4,0 GB | 1,5-3 s (8-Kern-CPU) | gut | Besser im Deutschen |
| Qualität | `qwen3.5:9b` | ca. 6,6-7,6 GB | 3-10 s | sehr gut | 16 GB RAM, Qualität vor Tempo |

Die Werte sind Momentaufnahmen (12/2026) und hängen von CPU, RAM und Quantisierung ab. Der Sparmodus ist der Standard, damit die Funktion auch auf schwacher Hardware läuft; bei unklaren Befehlen zeigt die App trotzdem nur eine Vorschau und führt nichts automatisch aus.

---

## 4. Daten und Speicherorte

| Pfad | Inhalt |
|---|---|
| `%APPDATA%\EasyDesk\zonen.json` | Boxen, Symbole, Einstellungen, Layouts |
| `%APPDATA%\EasyDesk\zonen.bak.json` | letzte gute Sicherung |
| `%APPDATA%\EasyDesk\config.ini` | optionale Alt-/Importkonfiguration |
| `%APPDATA%\EasyDesk\Boxen\` | physisch verschobene Verknüpfungen/Dateien |
| `%APPDATA%\EasyDesk\Boxen\verschoben.log` | Protokoll der Datei-Verschiebungen |

**Wichtig:** „Desktop einlesen“ verschiebt Verknüpfungen und Dateien physisch in die Box-Ablage, damit sie nicht doppelt erscheinen. Ordner bleiben auf dem Desktop. „Alle Symbole zurück auf den Desktop“ macht die Verschiebungen rückgängig.

Nach jedem Verschieben zwischen Box und Desktop wird `SHChangeNotify` an den Explorer gesendet, damit das Symbol sofort erscheint bzw. verschwindet.

---

## 5. Architektur in Kürze

- **`DeskLayer`**: ein vollflächiges, farbtransparentes Top-Level-Fenster (WS_EX_LAYERED + ColorKey), direkt über dem echten Desktop-Container (`Progman` bzw. `WorkerW` mit `SHELLDLL_DefView`) und unter normalen Fenstern.
- **Layer-Thread**: eigener Thread mit `GetMessage`-Loop; zeichnet Wallpaper, Boxen, Widgets, Drag-Ghost und Scrollbar; verarbeitet Maus/Tastatur, Kontextmenüs, Mausrad und Drag-and-drop.
- **UI-Thread (eframe/egui)**: besitzt das `Workspace`-Modell, Einstellungsfenster, Persistenz und Aktionen.
- **Aktionswarteschlangen** verbinden beide Threads (`ACTIONS`, `ICON_MOVES`, `ICON_TRANSFERS`, `DESK_TO_BOX`, `EJECT`, `MULTI_MOVE`, `WIDGET_MOVES`).
- **Double-Buffering** im Layer; vollständiger `BitBlt` pro Paint, damit keine Textreste stehen bleiben.
- **Drop-Ziel** wird beim Loslassen aus der Cursorposition neu berechnet; ein 200-ms-Timer schließt verlorene Drags ab.
- **Single-Instance-Mutex** verhindert zwei Layer/UI-Instanzen.

Details: [Release-Workflow](.github/workflows/release.yml), [Quellcode](app/src/main.rs).

---

## 6. Dokumentationsindex

| Datei | Zweck |
|---|---|
| `README.md` | Überblick, Funktionen, Build, Bedienung |
| `LICENSE` | MIT-Lizenz |
| `app/src/main.rs` | Oberfläche, Layer, Update, Aufräumen |
| `app/src/model.rs` | Workspace, Einstellungen, Persistenz |
| `.github/workflows/release.yml` | Windows-Build, Tests, Release + SHA256 |

---

## 7. Versionshistorie (Auszug)

| Version | Schwerpunkt |
|---|---|
| 0.42.2 | Tanzbühne/Gag-Widget entfernt: keine tanzende Silhouette mehr in den Einstellungen, im Layer, in der Widget-Positionierung und in den Dokumenten. Bestehende `zonen.json` bleibt ohne Migration lesbar (unbekanntes Feld wird ignoriert). 26 Tests |
| 0.42.1 | UI/UX-Prüfung nach Figma- und Enterprise-UX-Prinzipien: eigene Registerkarte „Ordner“ statt versteckter Verwaltung, ausgerichtete Ordnerliste per Grid, Inline-Fehler beim Umbenennen, Farbnamen-Tooltips, deutsche Kategoriebegriffe, klarere Layout-Beschreibung. Zusätzlich echte deutsche Umlaute in UI und Doku (ASCII-Befehle bleiben als Aliase gültig), Startfenster mittig und passend im Monitor-Arbeitsbereich (DPI/Mehrmonitor), Wallpaper-Vorschau, Status-Toast, „Erweitert“-Bereich und breiteres Suchfeld. 26 Tests |
| 0.42 | Ordnerverwaltung in Boxen: Ordner anlegen (Panel + Rechtsklick der Box), umbenennen (echtes Verzeichnis, alle Pfade werden nachgezogen), einfärben (8 Farben oder System-Symbol) und aus der Box zurück auf den Desktop legen. Eigene, farbige Ordnersymbole in der Desktop-Ebene; Explorer-Drops landen direkt im Ordner unter dem Cursor. 24 Tests |
| 0.41 | Ordner in Boxen: „Neuer Ordner“, Dateien/Ordner aus jeder Box per Drag-and-drop in einen Ordner verschieben (physisch, rekursionsgeschützt, ohne Überschreiben); manuelle Boxgrößen bleiben nach dem Resize erhalten (kein Zurückspringen); 22 Tests |
| 0.40 | GitHub-Updateprüfung (`mlnc21/EasyDesk`): täglicher Hintergrundcheck, Release-Notes, SHA256-geprüfter Download und Neustart-Updater; Release-Workflow für Windows-EXE + Prüfsumme bei jedem Push auf `main`; Sicherheitsfilter und Pflichtsicherung vor Duplikat-Aktionen |
| 0.39 | Neue Seite „Dokumente“: lokale Suche in Dokumenten/Desktop/Downloads (eigene Ordner optional) nach Name, Pfad und Inhalt (Text, DOCX/XLSX/PPTX, PDF-Textlayer); KI-Suche übersetzt nur die Anfrage in Suchparameter; OCRia-nano-1/LiteParse als optionale Scan-OCR vorgemerkt; responsive Seitenleiste (Icon-Modus unter 780 pt, scrollbare Navigation mit sichtbarer Scrollbar unter 560 pt Höhe, feststehender Fußbereich, Suchfeld bricht um); Festplatten-Duplikatsuche über alle Laufwerke mit Hintergrundscan, Behalten-Auswahl und strukturiertem Sammelordner/Papierkorb (Systempfade/Cloud-Platzhalter geschützt) |
| 0.38 | Doppelklick-Trennung: Nur die Titelzeile löst die eingestellte Aktion aus; der Einklapp-Chevron klappt separat ein/aus, ohne Umbenennen-Dialog |
| 0.37 | Umbenennung zu EasyDesk (Fenster, Tray, Autostart, EXE, ZIP, Datenordner), automatische Migration von `%APPDATA%\iEasyDesk` samt Pfadkorrektur; Beenden legt alle Box-Symbole zurück auf den Desktop, der Start schiebt sie wieder in ihre Boxen |
| 0.36 | Titelmodus und Doppelklick wirken sofort: alle sichtbaren Boxfelder lösen ein Neuzeichnen aus, die Layer-Klasse empfängt echte Doppelklicks (CS_DBLCLKS), Umbenennen/Einklappen folgen der Einstellung |
| 0.35 | Mehrstufiges Undo/Redo mit Verlauf, Selbsttest/Reparatur, Regel-Vorschau, Suchfilter/Inhaltssuche, Sicherung zurückspielen, Widget-Datumsformat und Widget-Snap |
| 0.34 | Boxen und Widgets bleiben vollständig im Arbeitsbereich, können sich nicht überlagern und werden nur auf freien Plätzen angelegt |
| 0.33 | Hochstufiger Befehl „Desktop organisieren“: KI erkennt die Absicht, App erstellt sinnvolle Kategorie-Boxen und verschiebt die Symbole mit Vorschau/Undo |
| 0.32 | Uhr-Datum bleibt bei jeder DPI-Skalierung im Hintergrund; eigene KI-Seite mit Sparmodus `qwen3.5:0.8b`, Profilen und freiem Modell-Tag; Standard aus |
| 0.31 | Aufräum-Assistent, Desktop-Suche, Zuordnungsvorschläge, Befehlspalette und optionaler lokaler Ollama-Assistent |
| 0.30 | Box-Löschen stellt Inhalt auf dem Desktop wieder her; Doppelklick auf Titel konfigurierbar (Standard: Umbenennen mit sofortigem Fokus) |
| 0.29 | Explorer-Sofortaktualisierung (`SHChangeNotify`) nach Box↔Desktop |
| 0.28 | Minimieren-Watchdog, sichtbare Scrollbar, klarer Alt-Instanz-Hinweis |
| 0.27 | Drag über Desktop (Timer-Fallback), Hover-Clip, Scrollen, überlappungsfreies Anordnen |
| 0.26 | Drop-Ziel beim Loslassen, kein hängender Ghost |
| 0.25 | 1×1-Parken hält den UI-Loop am Leben; Drag-Drops/Sortieren bei geschlossenem Fenster |
| 0.24 | Kein Konsolenfenster; keine Textreste beim Verkleinern |
| 0.23 | Z-Ordner-Erkennung (mehrere WorkerW), Drag-Ghost, hängender Modus |
| 0.22 | Große einstellbare Labels, sofortiger Titelmodus, eigenes Logo, weicher Chevron |
| 0.21 | Keine doppelten Symbole, Cursor/Hover, responsive GUI, intelligente Überlagerung |
| 0.20 | Double-Buffering, gezielte Invalidierung, korrekte Mauskoordinaten |

---

## 8. Bekannte Grenzen

- Nur Windows 10/11 (Win32/GDI/GDI+).
- Getestet auf einem Monitor bei 250 % DPI; Mehrmonitor-Code ist vorhanden, aber nicht vollständig verifiziert.
- Shell-Namespace-Symbole (Papierkorb, Dieser PC) bleiben echte Desktop-Symbole und werden nicht in Boxen verwaltet.
- Cloud-Wallpaper und Konto-Funktionen des Originals sind bewusst nicht enthalten.
- KI ist optional und ausschließlich lokal (Ollama auf `127.0.0.1`); ohne installiertes Modell bleibt die Befehlspalette bei den festen Befehlen.
- Beim Verschieben von Dateien/Ordnern in Boxen werden echte Dateien in `%APPDATA%\EasyDesk\Boxen` abgelegt; das ist beabsichtigt. Beim normalen Beenden über „Beenden“ wandern sie zurück auf den Desktop und beim nächsten Start wieder in ihre Boxen. Nach einem harten Prozessabbruch bleiben sie in der Ablage und werden beim nächsten Start wieder den Boxen zugeordnet.
- **Dokumentinhalte:** Durchsucht werden PDF-Textlayer, DOCX/XLSX/PPTX (XML) und Textformate. Reine Bild-Scans ohne Textlayer werden derzeit nur über den Dateinamen gefunden. OCRia-nano-1 (`llamaindex/OCRia-nano-1`) ist als lokale CPU-OCR-Erweiterung vorgesehen, benötigt aber LiteParse plus ONNX Runtime (ca. 60–75 MB) als separaten Laufzeitbaustein.
- **Duplikat-Sicherung:** Die Pflichtsicherung vor jeder Aktion ist eine vollständige Kopie und benötigt zusätzlichen Platz unter `<Ziel>\Sicherung`; sie bleibt nach der Aktion liegen und kann nach erfolgreicher Wiederherstellung manuell gelöscht werden. Eine Wiederherstellung kopiert die Dateien an die Originalpfade zurück, überschreibt aber keine bereits vorhandenen Dateien.
