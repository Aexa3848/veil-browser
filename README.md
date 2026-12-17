# Veil Browser

**Русский** · [English](#veil-browser--english)

Лёгкий настольный браузер для Windows на чистом Rust (`tao` + `wry` + `tokio`) с эфемерными сессиями, встроенным локальным фильтрующим прокси, цепочкой `SOCKS5` / Tor без утечек DNS, монохромной гравюрной эстетикой и живым конструктором тем.

![Veil Browser — тема «Гравюра» (по умолчанию)](docs/screenshots/dark.png)

---

## Скачать (Windows 10 / 11 x64)

Готовые сборки опубликованы в **[GitHub Releases](https://github.com/Aexa3848/veil-browser/releases/latest)**:

- **[`Veil-Browser-Setup-0.1.0-x64.exe`](https://github.com/Aexa3848/veil-browser/releases/latest/download/Veil-Browser-Setup-0.1.0-x64.exe)** — мастер установки для Windows. Создаёт ярлыки в меню «Пуск» и (по выбору) на Рабочем столе, регистрирует приложение в Windows со штатным деинсталлятором. Устанавливается в профиль пользователя без прав администратора.
- **[`Veil-Browser-Portable-0.1.0-x64.exe`](https://github.com/Aexa3848/veil-browser/releases/latest/download/Veil-Browser-Portable-0.1.0-x64.exe)** — портативная сборка в одном `.exe` (~2 МБ). Запускается из любой папки или с USB-накопителя без установки.

> **Системные требования:** Windows 10 (1809+) или Windows 11 (x64) с системным компонентом Microsoft Edge WebView2 Runtime (предустановлен в актуальных сборках Windows 10 и Windows 11).

---

## Интерфейс и темы

| Конструктор тем (`Гравюра`) | Светлая тема (`Minimal Light`) |
| :---: | :---: |
| ![Veil Browser — конструктор тем](docs/screenshots/studio.png) | ![Veil Browser — светлая тема Minimal Light](docs/screenshots/light.png) |

- **Стартовая страница «Гравюра»** — полноэкранная монохромная гравюра с интерактивным HTML5 Canvas: зрачок плавно следит за курсором, моргает и осматривается в режиме ожидания (при включённом системном параметре `prefers-reduced-motion` анимация отключается).
- **Быстрая навигация** — встроенная строка поиска с переключением между `DuckDuckGo`, `Startpage` и `Brave`, пять пронумерованных плиток быстрого доступа (`01 DuckDuckGo`, `02 BrowserLeaks`, `03 Tor Check`, `04 Wikipedia`, `05 Настройки`), счётчик вкладок и нижняя строка состояния с числом заблокированных трекеров и текущим сетевым маршрутом.
- **Живой конструктор тем (`Настройки Veil`)** — 5 встроенных пресетов: **Гравюра** (по умолчанию), **Obsidian Dark**, **Nord Frost**, **Cyberpunk** и **Minimal Light**. Настраиваются акцент и палитра, 5 семейств шрифтов (`Bahnschrift`, `Segoe UI`, `Cascadia Code`, `Georgia`, `System UI`), размер текста (`11–17px`), радиус скругления (`0–18px`), плотность панелей (`55–100%`) и системный материал окна Windows 11 (`Mica`, `Acrylic`, `Solid`). Есть импорт/экспорт темы в JSON и переключатель, отключающий запись `theme.json` на диск.

---

## Приватность и сетевая архитектура

- **Эфемерные сессии в `%TEMP%`** — каждый запуск создаёт изолированный профиль с уникальным UUID во временном каталоге ОС. При закрытии окна (и при следующем запуске после аварийного завершения) каталог сессии с cookies, кэшем, историей и локальным хранилищем удаляется с диска.
- **Кнопка «Паника» (`Ctrl+Shift+X`)** — мгновенно закрывает все вкладки, очищает данные WebView2, переключает браузер на новый UUID-каталог, обнуляет счётчики прокси и удаляет предыдущую сессию с диска без перезапуска приложения.
- **Встроенный асинхронный Rust-прокси (`127.0.0.1:0`)** — локальный HTTP/CONNECT-фильтр на `tokio` внутри процесса:
  - блокирует 58+ рекламных, аналитических и телеметрических доменов (включая все поддомены и эвристические префиксы `adserver.*`, `adservice.*`, `adsystem.*`, `telemetry.*`, `metrics-collector.*`);
  - удаляет заголовки `Referer`, `X-Client-Data`, `X-Forwarded-For` и `X-Real-IP` в HTTP-запросах и добавляет `DNT: 1` и `Sec-GPC: 1`;
  - до выполнения скриптов страницы задаёт `navigator.doNotTrack = "1"` и `navigator.globalPrivacyControl = true`;
  - вырезает трекинговые параметры из URL (`utm_*`, `fbclid`, `gclid`, `dclid`, `yclid`, `msclkid`, `twclid`, `igshid` и др.).
- **Цепочка `SOCKS5` / Tor без утечек DNS** — подключение на лету к внешнему прокси (`socks5://127.0.0.1:9050` для Tor или `http://host:port`) во вкладке «Анонимность». При работе через `socks5://` доменные имена передаются прокси напрямую (`RFC 1928`, `ATYP = 0x03`), поэтому DNS разрешается на удалённой стороне без обращений к локальному DNS-резолверу ОС.

---

## Модель угроз

**От чего защищает из коробки:**
- **Локальные следы на диске:** история посещений, cookies, кэш и `localStorage` хранятся только во временном каталоге сессии и удаляются при закрытии окна или по `Ctrl+Shift+X` (единственный опциональный файл — `%APPDATA%\VeilBrowser\theme.json`, сохранение которого можно выключить в конструкторе тем).
- **Типовые трекеры и разметка ссылок:** блокировка рекламных и аналитических доменов на уровне локального прокси, очистка query-параметров и заголовка `Referer` в HTTP-запросах, передача `Sec-GPC: 1`.
- **Локальные утечки DNS при работе через SOCKS5/Tor:** имена хостов туннелируются по `RFC 1928 ATYP=0x03`.

**Ограничения, о которых важно знать:**
- **Скрытие IP-адреса:** локальный прокси сам по себе не подменяет ваш внешний IP. Чтобы скрыть маршрут от сайтов и провайдера, укажите запущенный локально Tor (`socks5://127.0.0.1:9050`) или доверенный `SOCKS5`/HTTP-прокси в панели «Анонимность».
- **Движок рендеринга и фингерпринтинг:** веб-страницы отрисовываются системным WebView2 (Chromium). Это даёт компактный бинарный файл (~2 МБ) и актуальные обновления безопасности ОС, но не обеспечивает унифицированный цифровой отпечаток уровня Tor Browser против целенаправленного активного фингерпринтинга (Canvas/WebGL/AudioContext).

---

## Горячие клавиши

| Сочетание | Действие |
| :--- | :--- |
| `Ctrl + Shift + X` | **Паника:** закрыть все вкладки и уничтожить данные текущей сессии |
| `Ctrl + T` | Открыть новую вкладку |
| `Ctrl + L` | Перевести фокус в адресную строку |
| `Ctrl + R` | Перезагрузить активную вкладку |
| `/` | Фокус на поле поиска (на стартовой странице) |
| `Esc` | Очистить поле поиска или снять фокус (на стартовой странице) |
| `1` – `5` | Открыть быстрые плитки `01`–`04` или переключить панель настроек (`05`) |
| `Средняя кнопка мыши` / `Delete` | Закрыть вкладку (кликом колеса или клавишей `Delete` при фокусе на вкладке) |

---

## Сборка из исходного кода

Потребуется тулчейн **Rust** (1.85+, `edition = "2024"`) на Windows x64 и (опционально) **Inno Setup 6** для сборки установщика.

```powershell
git clone https://github.com/Aexa3848/veil-browser.git
cd veil-browser

# Запуск модульных и интеграционных тестов (прокси, блоклист, сессии, темы)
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

A lightweight Windows desktop browser written in pure Rust (`tao` + `wry` + `tokio`) featuring ephemeral sessions, an in-process filtering proxy, zero-DNS-leak `SOCKS5` / Tor chaining, a monochrome engraving visual identity, and a live Theme Studio.

![Veil Browser — Engraving theme (default)](docs/screenshots/dark.png)

---

## Download (Windows 10 / 11 x64)

Prebuilt binaries are published on **[GitHub Releases](https://github.com/Aexa3848/veil-browser/releases/latest)**:

- **[`Veil-Browser-Setup-0.1.0-x64.exe`](https://github.com/Aexa3848/veil-browser/releases/latest/download/Veil-Browser-Setup-0.1.0-x64.exe)** — Windows installer wizard. Creates Start Menu and optional Desktop shortcuts, registers in Windows Installed Apps with a clean uninstaller, and installs per-user without requiring administrator privileges.
- **[`Veil-Browser-Portable-0.1.0-x64.exe`](https://github.com/Aexa3848/veil-browser/releases/latest/download/Veil-Browser-Portable-0.1.0-x64.exe)** — Standalone single-file portable executable (~2 MB). Runs directly from any folder or USB drive with zero installation.

> **System Requirements:** Windows 10 (1809+) or Windows 11 (x64) with the Microsoft Edge WebView2 Runtime (preinstalled on modern Windows 10 and Windows 11 systems).

---

## Interface & Themes

| Theme Studio (`Engraving`) | Light Theme (`Minimal Light`) |
| :---: | :---: |
| ![Veil Browser — Theme Studio](docs/screenshots/studio.png) | ![Veil Browser — Minimal Light theme](docs/screenshots/light.png) |

- **Interactive Engraving Start Page** — full-bleed monochrome intaglio artwork paired with an HTML5 Canvas eye that smoothly tracks the pointer, blinks, and scans when idle (automatically disabled when `prefers-reduced-motion: reduce` is active).
- **Focused Navigation** — inline search bar with one-click switching between `DuckDuckGo`, `Startpage`, and `Brave`, five numbered quick-launch tiles (`01 DuckDuckGo`, `02 BrowserLeaks`, `03 Tor Check`, `04 Wikipedia`, `05 Settings`), a tab-position indicator, and a live footer showing blocked tracker count and active network route.
- **Live Theme Studio** — 5 built-in presets: **Engraving** (*Гравюра*, default), **Obsidian Dark**, **Nord Frost**, **Cyberpunk**, and **Minimal Light**. Includes custom color pickers, 5 font families (`Bahnschrift`, `Segoe UI`, `Cascadia Code`, `Georgia`, `System UI`), font size (`11–17px`), corner radius (`0–18px`), panel opacity (`55–100%`), Windows 11 `Mica` / `Acrylic` / `Solid` window backdrop modes, JSON theme import/export, and an option to disable saving `theme.json` to disk.

---

## Privacy & Network Architecture

- **Ephemeral `%TEMP%` Sessions** — every launch creates a fresh UUID-isolated profile directory under `%TEMP%`. On window close (and via a startup sweep if a previous process was force-killed), cookies, cache, browsing history, and DOM storage are physically wiped from disk.
- **Panic Button (`Ctrl+Shift+X`)** — immediately closes all open tabs, clears WebView2 browsing data, rotates the browser to a brand-new UUID session directory, resets proxy counters, and deletes the previous profile directory on disk without restarting the app.
- **Built-in Async Rust HTTP/CONNECT Proxy (`127.0.0.1:0`)** — in-process `tokio` proxy filtering traffic before it leaves the machine:
  - blocks 58+ ad, analytics, and telemetry domains (including all subdomains and heuristic prefixes `adserver.*`, `adservice.*`, `adsystem.*`, `telemetry.*`, `metrics-collector.*`);
  - strips `Referer`, `X-Client-Data`, `X-Forwarded-For`, and `X-Real-IP` headers on HTTP requests while injecting `DNT: 1` and `Sec-GPC: 1`;
  - sets `navigator.doNotTrack = "1"` and `navigator.globalPrivacyControl = true` via document-start initialization scripts;
  - strips tracking query parameters (`utm_*`, `fbclid`, `gclid`, `dclid`, `yclid`, `msclkid`, `twclid`, `igshid`, etc.).
- **Zero-DNS-Leak `SOCKS5` / Tor Chaining** — dynamically route traffic through an upstream `socks5://` proxy (such as Tor on `socks5://127.0.0.1:9050`) or `http://` proxy from the Privacy tab. SOCKS5 connections transmit domain names directly using `RFC 1928` (`ATYP = 0x03`), resolving DNS remotely rather than leaking through the local OS resolver.

---

## Threat Model

**What Veil Browser protects against:**
- **Local disk traces & persistent state:** browsing history, cookies, cache, and site storage live strictly inside an ephemeral temporary session folder and are wiped on exit or `Ctrl+Shift+X` (the only optional persistent file is `%APPDATA%\VeilBrowser\theme.json`, which can be turned off in Theme Studio).
- **Common web trackers & link decoration:** built-in domain blocking at the local proxy, tracking query-parameter stripping, `Referer` removal on HTTP traffic, and Global Privacy Control (`Sec-GPC: 1`).
- **Local DNS leaks when chained to SOCKS5/Tor:** hostnames are tunnelled over `RFC 1928 ATYP=0x03` directly to the SOCKS5 proxy.

**Known boundaries:**
- **Network IP hiding:** Veil Browser does not bundle a VPN or Tor daemon inside the executable. To hide your IP address from websites and your ISP, point the upstream proxy setting to a local Tor daemon (`socks5://127.0.0.1:9050`) or a trusted `SOCKS5`/HTTP proxy.
- **Rendering engine & active fingerprinting:** Veil Browser uses the Windows WebView2 (Chromium) runtime to keep the binary compact (~2 MB) and inherit OS-level browser security patches. Unlike Tor Browser, it does not enforce uniform cross-user Canvas/WebGL/AudioContext fingerprint normalization against targeted active fingerprinting.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + Shift + X` | **Panic Button:** close all tabs and wipe the active ephemeral session |
| `Ctrl + T` | Open a new tab |
| `Ctrl + L` | Focus the address bar |
| `Ctrl + R` | Reload the active tab |
| `/` | Focus the search bar (on the New Tab page) |
| `Esc` | Clear or blur the search bar (on the New Tab page) |
| `1` – `5` | Open New Tab quick tiles (`01`–`04`) or toggle Settings (`05`) |
| `Middle-Click` / `Delete` | Close tab (middle-click any tab, or press `Delete` while focused in the tab strip) |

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
