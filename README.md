# Veil Browser

**Русский** · [English](#veil-browser--english)

Лёгкий настольный веб-клиент для Windows на чистом Rust (`tao` + `wry` + `tokio`) с эфемерными сессиями, встроенным локальным фильтрующим прокси, цепочкой `SOCKS5` / Tor без утечек DNS и живым конструктором тем.

---

## Скачать (Windows 10 / 11 x64)

Готовые сборки опубликованы в разделе **[GitHub Releases](https://github.com/Aexa3848/veil-browser/releases/latest)**:

- **[`Veil-Browser-Setup-0.1.0-x64.exe`](https://github.com/Aexa3848/veil-browser/releases/latest/download/Veil-Browser-Setup-0.1.0-x64.exe)** — мастер установки для Windows. Создаёт ярлыки в меню «Пуск» и (по выбору) на Рабочем столе, регистрирует Veil Browser в списке установленных приложений Windows со штатным деинсталлятором. Устанавливается в профиль пользователя без запроса прав администратора.
- **[`Veil-Browser-Portable-0.1.0-x64.exe`](https://github.com/Aexa3848/veil-browser/releases/latest/download/Veil-Browser-Portable-0.1.0-x64.exe)** — автономная портативная версия в одном `.exe` (~2 МБ). Запускается из любой папки или с USB-накопителя без установки.

> **Системные требования:** Windows 10 (1809+) или Windows 11 (x64) со стандартным системным компонентом Microsoft Edge WebView2 Runtime (предустановлен в актуальных сборках Windows 10 и Windows 11).

---

## Скриншоты

| Тёмная тема (`Obsidian Dark`) | Светлая тема (`Minimal Light`) |
| :---: | :---: |
| ![Veil Browser — тёмная тема](docs/screenshots/dark.png) | ![Veil Browser — светлая тема](docs/screenshots/light.png) |

---

## Основные возможности

- **Эфемерные сессии в `%TEMP%`** — каждый запуск создаёт изолированный профиль с уникальным UUID во временном каталоге ОС. При закрытии окна (а также при следующем старте после принудительного завершения процесса) каталог сессии с cookies, кэшем, историей и локальным хранилищем физически удаляется с диска.
- **Кнопка «Паника» (`Ctrl+Shift+X`)** — мгновенно закрывает открытые вкладки, переключает сеанс на новый чистый UUID-каталог и удаляет предыдущий профиль с диска без перезапуска приложения.
- **Встроенный асинхронный Rust-прокси (`127.0.0.1:0`)** — локальный HTTP/CONNECT-фильтр на `tokio`, работающий внутри процесса приложения:
  - блокирует 58+ рекламных, аналитических и телеметрических доменов (включая все поддомены и типовые префиксы `adserver.*`, `adservice.*`, `telemetry.*`);
  - вырезает заголовки `Referer` и `X-Client-Data` и добавляет `DNT: 1` и `Sec-GPC: 1`;
  - устанавливает `navigator.doNotTrack = "1"` и `navigator.globalPrivacyControl = true` до выполнения скриптов страницы;
  - очищает URL от трекинговых параметров (`utm_*`, `fbclid`, `gclid`, `yclid`, `dclid`, `msclkid` и др.).
- **Цепочка `SOCKS5` / Tor без утечек DNS** — подключение к внешнему прокси (`socks5://127.0.0.1:9050` для Tor или `http://host:port`) на лету. При использовании `socks5://` доменные имена передаются напрямую удалённому узлу (`RFC 1928`, `ATYP = 0x03`) без обращения к локальному DNS-резолверу системы.
- **Приватный поиск** — быстрый выбор между `DuckDuckGo`, `Startpage` и `Brave Search`.
- **Живой конструктор тем (Theme Studio)** — 5 встроенных пресетов (*Гравюра*, *Obsidian Dark*, *Nord Frost*, *Cyberpunk*, *Minimal Light*), настройка цветов, шрифта, размера текста, радиуса скругления, прозрачности панелей и системного материала окна Windows 11 (`Mica`, `Acrylic`, `Solid`). Поддерживается импорт/экспорт темы в JSON и отключение сохранения `theme.json` на диск.

---

## Приватность и модель угроз

Veil Browser спроектирован с чётким разделением того, от чего он защищает сам по себе, а для чего требуется внешний сетевой транспорт:

**От чего защищает:**
- **Локальные следы на диске:** история посещений, cookies, кэш и `localStorage` не переживают закрытие окна или нажатие `Ctrl+Shift+X` (единственный опциональный файл на диске — `%APPDATA%\VeilBrowser\theme.json`, запись которого можно отключить в настройках темы).
- **Массовые веб-трекеры и утечки заголовков:** встроенный прокси режет соединения с основными рекламными/аналитическими сетями, удаляет трекинговые query-параметры и заголовок `Referer` в HTTP-запросах.
- **Локальные утечки DNS при работе через SOCKS5/Tor:** резолвинг хостов делегируется SOCKS5-серверу (`ATYP=0x03`).

**Ограничения, о которых важно помнить:**
- **Скрытие IP-адреса:** сам по себе локальный прокси не меняет ваш внешний IP. Для анонимизации сетевого маршрута перед сайтами и интернет-провайдером укажите запущенный локально Tor (`socks5://127.0.0.1:9050`) или доверенный `SOCKS5`/HTTP-прокси во вкладке «Анонимность».
- **Движок рендеринга и фингерпринтинг:** для отрисовки веб-страниц используется системный Windows WebView2 (Chromium). Это обеспечивает минимальный размер бинарного файла (~2 МБ) и актуальные патчи безопасности ОС, но не даёт идентичного всем пользователям цифрового отпечатка уровня Tor Browser против целенаправленного криминалистического фингерпринтинга (WebGL/Canvas/AudioContext).

---

## Горячие клавиши

| Сочетание | Действие |
| :--- | :--- |
| `Ctrl + Shift + X` | **Паника:** закрыть все вкладки и уничтожить данные текущей сессии |
| `Ctrl + T` | Открыть новую вкладку |
| `Ctrl + L` | Перевести фокус в адресную строку |
| `Ctrl + R` | Перезагрузить активную вкладку |
| `/` | Фокус на поле поиска (на стартовой странице новой вкладки) |
| `1` – `5` | Быстрый переход по плиткам стартовой страницы / открытие настроек |
| `Средняя кнопка мыши` / `Delete` | Закрыть вкладку (кликом колеса или клавишей `Delete` при фокусе на вкладке) |

---

## Сборка из исходного кода

Требуется установленный тулчейн **Rust** (1.85+, `edition = "2024"`) на Windows x64 и (опционально) **Inno Setup 6** для сборки установщика.

```powershell
git clone https://github.com/Aexa3848/veil-browser.git
cd veil-browser

# Запуск модульных тестов (прокси, блоклист, ротация сессий, темы)
cargo test

# Сборка релизного бинарного файла (target\release\veil-browser.exe)
cargo build --release

# Опционально: сборка Windows-установщика через Inno Setup 6
ISCC installer/veil-browser.iss
```

---

## Лицензия

Распространяется под лицензией [MIT](LICENSE). Copyright (c) 2026 Aexa3848.

---
---

<a id="veil-browser--english"></a>

# Veil Browser — English

[Русский](#veil-browser) · **English**

A lightweight Windows desktop browser written in pure Rust (`tao` + `wry` + `tokio`) featuring ephemeral sessions, a built-in local filtering proxy, zero-DNS-leak `SOCKS5` / Tor chaining, and a live Theme Studio.

---

## Download (Windows 10 / 11 x64)

Prebuilt binaries are available on **[GitHub Releases](https://github.com/Aexa3848/veil-browser/releases/latest)**:

- **[`Veil-Browser-Setup-0.1.0-x64.exe`](https://github.com/Aexa3848/veil-browser/releases/latest/download/Veil-Browser-Setup-0.1.0-x64.exe)** — Windows installer wizard. Creates Start Menu and optional Desktop shortcuts, registers in Windows Installed Apps with a clean uninstaller, and installs per-user without requiring administrator privileges.
- **[`Veil-Browser-Portable-0.1.0-x64.exe`](https://github.com/Aexa3848/veil-browser/releases/latest/download/Veil-Browser-Portable-0.1.0-x64.exe)** — Standalone single-file portable executable (~2 MB). Runs directly from any folder or USB drive with zero installation.

> **System Requirements:** Windows 10 (1809+) or Windows 11 (x64) with the Microsoft Edge WebView2 Runtime (preinstalled on modern Windows 10 and Windows 11 systems).

---

## Screenshots

| Dark Theme (`Obsidian Dark`) | Light Theme (`Minimal Light`) |
| :---: | :---: |
| ![Veil Browser — Dark Theme](docs/screenshots/dark.png) | ![Veil Browser — Light Theme](docs/screenshots/light.png) |

---

## Key Features

- **Ephemeral `%TEMP%` Sessions** — every launch creates a fresh UUID-isolated profile directory under `%TEMP%`. On window close (and via startup sweep if a previous process was force-killed), cookies, cache, browsing history, and DOM storage are physically wiped from disk.
- **Panic Button (`Ctrl+Shift+X`)** — immediately closes all open tabs, rotates the browser to a brand-new UUID session directory, and deletes the old profile directory on disk without restarting the app.
- **Built-in Async Rust HTTP/CONNECT Filtering Proxy (`127.0.0.1:0`)** — in-process `tokio` proxy that filters traffic before it leaves the machine:
  - blocks 58+ ad, analytics, and fingerprinting domains (including all subdomains and common `adserver.*`, `adservice.*`, `telemetry.*` prefixes);
  - strips `Referer` and `X-Client-Data` headers on HTTP requests while injecting `DNT: 1` and `Sec-GPC: 1`;
  - enforces `navigator.doNotTrack = "1"` and `navigator.globalPrivacyControl = true` via document-start initialization scripts;
  - strips tracking query parameters (`utm_*`, `fbclid`, `gclid`, `yclid`, `dclid`, `msclkid`, etc.).
- **Zero-DNS-Leak `SOCKS5` / Tor Chaining** — chain traffic dynamically through an upstream `socks5://` proxy (such as Tor on `socks5://127.0.0.1:9050`) or HTTP proxy (`http://host:port`). SOCKS5 connections send domain names directly using `RFC 1928` (`ATYP = 0x03`), ensuring DNS resolution happens remotely rather than leaking through the local OS resolver.
- **Private Search Engines** — switch seamlessly between `DuckDuckGo`, `Startpage`, and `Brave Search`.
- **Live Theme Studio** — 5 built-in presets (*Engraving*, *Obsidian Dark*, *Nord Frost*, *Cyberpunk*, *Minimal Light*), custom hex color pickers, typography and corner-radius controls, panel opacity, Windows 11 `Mica` / `Acrylic` / `Solid` window backdrop effects, JSON theme import/export, and an option to disable saving `theme.json` to disk.

---

## Privacy & Threat Model

Veil Browser is transparent about what it protects against out of the box and where external tools are required:

**What Veil Browser protects against:**
- **Local disk forensics & persistent state:** browsing history, cookies, cache, and site storage are stored exclusively in an ephemeral temporary session directory and wiped on exit or `Ctrl+Shift+X` (the only optional persistent file is `%APPDATA%\VeilBrowser\theme.json`, which can be disabled in Theme Studio).
- **Common web trackers & link decoration:** built-in domain blocking, tracking query-parameter stripping, `Referer` header removal on HTTP traffic, and Global Privacy Control (`Sec-GPC: 1`).
- **Local DNS leaks when chained to SOCKS5/Tor:** hostnames are tunnelled over `RFC 1928 ATYP=0x03` directly to the SOCKS5 proxy.

**Known boundaries:**
- **Network IP hiding:** Veil Browser does not bundle a VPN or Tor daemon inside the executable. To hide your IP address from websites and your ISP, point the upstream proxy setting to a local Tor daemon (`socks5://127.0.0.1:9050`) or trusted `SOCKS5`/HTTP proxy.
- **Rendering engine & active fingerprinting:** Veil Browser uses the Windows WebView2 (Chromium) runtime to keep the binary compact (~2 MB) and leverage OS-level browser engine security updates. Unlike Tor Browser, it does not enforce uniform cross-user hardware/canvas/WebGL fingerprint normalization against targeted active fingerprinting.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + Shift + X` | **Panic Button:** close all tabs and wipe the active ephemeral session |
| `Ctrl + T` | Open a new tab |
| `Ctrl + L` | Focus the address bar |
| `Ctrl + R` | Reload the active tab |
| `/` | Focus search bar (on the New Tab page) |
| `1` – `5` | Trigger New Tab quick tiles / toggle Theme & Privacy settings |
| `Middle-Click` / `Delete` | Close tab (middle-click any tab, or press `Delete` while focused on a tab) |

---

## Build from Source

Requires the **Rust** toolchain (1.85+, `edition = "2024"`) on Windows x64, plus **Inno Setup 6** if building the installer wizard.

```powershell
git clone https://github.com/Aexa3848/veil-browser.git
cd veil-browser

# Run unit & integration tests (proxy, blocklist, ephemeral session rotation, themes)
cargo test

# Build release executable (target\release\veil-browser.exe)
cargo build --release

# Optional: build the Windows Setup wizard with Inno Setup 6
ISCC installer/veil-browser.iss
```

---

## License

Licensed under the [MIT License](LICENSE). Copyright (c) 2026 Aexa3848.
