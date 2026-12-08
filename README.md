<a id="readme-top"></a>

[![Contributors][contributors-shield]][contributors-url]
[![Forks][forks-shield]][forks-url]
[![Stargazers][stars-shield]][stars-url]
[![Issues][issues-shield]][issues-url]
[![License][license-shield]][license-url]

<br />
<div align="center">
  <a href="https://github.com/akiciemir/paste">
    <img src="assets/logo.svg" alt="Logo" width="80" height="80">
  </a>

  <h3 align="center">Paste</h3>

  <p align="center">
    Clipboard history for Windows. Search, tags, favorites, automatic categories, encrypted history, masked passwords.
    <br />
    <a href="#usage"><strong>Explore the docs »</strong></a>
    <br />
    <br />
    <a href="https://github.com/akiciemir/paste/releases/latest">Download</a>
    &middot;
    <a href="https://github.com/akiciemir/paste/issues/new?labels=bug">Report Bug</a>
    &middot;
    <a href="https://github.com/akiciemir/paste/issues/new?labels=enhancement">Request Feature</a>
    <br />
    English | <a href="README.tr.md">Türkçe</a>
  </p>
</div>

<details>
  <summary>Table of Contents</summary>
  <ol>
    <li><a href="#about-the-project">About The Project</a><ul><li><a href="#built-with">Built With</a></li></ul></li>
    <li><a href="#getting-started">Getting Started</a><ul><li><a href="#prerequisites">Prerequisites</a></li><li><a href="#installation">Installation</a></li></ul></li>
    <li><a href="#usage">Usage</a></li>
    <li><a href="#roadmap">Roadmap</a></li>
    <li><a href="#contributing">Contributing</a></li>
    <li><a href="#license">License</a></li>
    <li><a href="#contact">Contact</a></li>
    <li><a href="#acknowledgments">Acknowledgments</a></li>
  </ol>
</details>

<a id="about-the-project"></a>

## About The Project

### Features

- Keeps what you copy: text (with its HTML and RTF formatting), images and files (as paths).
- Opens a compact popup at the cursor with a global shortcut (default `Ctrl+Shift+V`), from the tray icon, or from the Start Menu.
- Choose an item and Paste pastes it into the window you were in. `Shift+Enter` pastes plain text without formatting. `Ctrl+Enter` only copies.
- Search as you type: content, `#tag`, or the name of the program it was copied from.
- Tags, favorites, and filters for each category.
- Automatic categories: text, links, code, images, files, paths, emails, colors, numbers.
- Large preview of the selected item (`Ctrl+P`): full text, the image, or every file path with missing files marked.
- Shows which program each item came from. Copies from programs you list are never kept.
- Pause capture from the menu or the tray.
- History and images are encrypted with your Windows account (DPAPI).
- Passwords from password managers are masked, kept in memory only and forgotten after 15 minutes (see [Privacy](#privacy)).
- Settings screen inside the app (`Ctrl+,`); the same settings live in a JSON file.
- Copying the same thing again moves it to the top instead of adding a duplicate. Favorites are never removed by the item limit or by "Clear history".
- Short open, selection and preview animations.
- Hidden startup and Windows autostart. No Tauri and no webview.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="built-with"></a>

### Built With

* [![Rust][Rust-badge]][Rust-url]
* [![egui][egui-badge]][egui-url]

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="getting-started"></a>

## Getting Started

<a id="prerequisites"></a>

### Prerequisites

- Windows 10 version 2004 or later, or Windows 11.
- Rust stable, only when building from source.

<a id="installation"></a>

### Installation

Download the latest release, register autostart, and start Paste:

```powershell
irm https://raw.githubusercontent.com/akiciemir/paste/main/install.ps1 | iex
```

Or build from a clone:

```powershell
.\install.ps1 -FromSource
```

The script stops a running copy first, copies `paste.exe` to `%LOCALAPPDATA%\paste`, adds a Start Menu shortcut and the autostart entry, and starts Paste in the background. Options: `-InstallDir <path>`, `-Token <github token>` (or `GH_TOKEN`) for a private repository.

Updating from 0.1: the first start converts `history.json` and the PNG images to the encrypted format. Settings missing from an old `config.json` use their defaults.

#### Uninstall

```powershell
.\uninstall.ps1
```

Stops Paste, removes the autostart entry and the Start Menu shortcut, and deletes `%LOCALAPPDATA%\paste` and `%USERPROFILE%\.config\aea\.paste`. Add `-KeepData` to keep `%USERPROFILE%\.config\aea\.paste` (history, images and config).

#### Build and run

```powershell
cargo build --release
.\target\release\paste.exe
```

Started by hand, Paste shows its popup. Started with `--background` (as autostart does), it stays hidden. Only one Paste runs at a time: starting it again shows the running one.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="usage"></a>

## Usage

### Keys

| Key | Action |
|---|---|
| `Ctrl+Shift+V` | Open or close the popup |
| Type | Search. `#work` matches items tagged `work`, `chrome` matches items copied from Chrome |
| `↑` `↓` `PgUp` `PgDn` | Move the selection |
| `Enter` or click | Paste into the previous window |
| `Shift+Enter` | Paste as plain text |
| `Ctrl+Enter` | Copy without pasting |
| `Ctrl+P` | Show or hide the preview |
| `Ctrl+D` | Add to or remove from favorites |
| `Ctrl+T` | Edit tags (comma separated), `Enter` saves |
| `Ctrl+R` | Show or hide a masked item |
| `Shift+Delete` | Delete the item |
| `Ctrl+,` | Settings. `Ctrl+S` saves, `Esc` cancels |
| `Esc` | Clear the search, then close |

Right-click an item for the same actions, plus "Never keep copies from <program>". The `⋯` menu opens settings, pauses capture, toggles the preview, opens the config file and the data folder, clears the history (favorites stay) and quits Paste.

The tray icon opens Paste with a left click. Its right-click menu has Open, Pause capture, Settings and Quit.

### Privacy

- History and images are stored in `%USERPROFILE%\.config\aea\.paste`, **encrypted with your Windows account** (DPAPI, `history.dat` and `images\*.bin`). Other Windows users and other computers cannot read them. Programs running under your own account can, so this protects against other people and copied disks, not against malware you run.
- With `encrypt_history: false` the history is stored as plain `history.json` and PNG files. Paste then shows a red warning. Switching the setting converts the existing files.
- Many password managers, KeePass and KeePassXC among them, mark the passwords they copy as private (`ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory = 0`). Paste detects these marks. It shows such items masked (`••••••`) and keeps them **in memory only**, so they are never written to disk. They are forgotten `sensitive_ttl_minutes` after their last use (default 15) or when Paste exits. Favorites stay until exit.
- Search does not look inside masked items. It only matches their tags and source program. Formatting of private items is never kept.
- When a private item is copied back, Paste copies the private marks with it, so Windows clipboard history and other tools skip it again.
- A password copied from an app that does not set these marks (for example a plain text file) is stored like any other text. Paste cannot tell that it is a password. Add such programs to `ignore_apps`, or pause capture.
- `save_sensitive: true` writes private items to disk as well (encrypted if `encrypt_history` is on). `capture_sensitive: false` stops Paste from keeping them at all, not even in memory.
- The source program is the clipboard owner. A few tools (such as `clip.exe`) copy without a window; Paste then records the program in the foreground.
- Paste shows these points once on first start.

### Config

Settings can be changed in the app (`Ctrl+,`) or in the config file, created on first start:

```text
%USERPROFILE%\.config\aea\.paste\config.json
```

If the file is missing or invalid, Paste uses defaults and does not crash. A single invalid value falls back to its own default; the other values are kept.

```json
{
  "shortcut": "Ctrl+Shift+V",
  "max_items": 500,
  "paste_on_select": true,
  "capture_sensitive": true,
  "save_sensitive": false,
  "sensitive_ttl_minutes": 15,
  "encrypt_history": true,
  "keep_formatting": true,
  "ignore_apps": ["keepass.exe"],
  "tray_icon": true,
  "width": 460,
  "height": 560,
  "background_color": "#16161a",
  "surface_color": "#1f1f25",
  "accent_color": "#3b82f6",
  "text_color": null
}
```

`shortcut` takes the modifiers `Win`, `Ctrl`, `Alt`, `Shift` plus one key, for example `Win+Alt+V`. A key without a modifier is accepted only for `F1`–`F24`. Invalid shortcuts fall back to `Ctrl+Shift+V`. If another program already owns the shortcut, Paste still catches it with a keyboard hook for letters, digits and `F1`–`F24`. Some programs use `Ctrl+Shift+V` for "paste as plain text"; while Paste runs, it takes that shortcut, so pick another one if you need it. A shortcut changed in the settings screen applies at once.

`max_items` is the number of items kept, `1` to `5000`. Favorites do not count toward it. When the limit is reached, the oldest item goes first.

`paste_on_select: false` makes `Enter` and click only copy the item.

`sensitive_ttl_minutes` is `0` to `10080`; `0` keeps private items until Paste exits. `capture_sensitive`, `save_sensitive` and `encrypt_history` are described under [Privacy](#privacy).

`keep_formatting: false` keeps plain text only.

`ignore_apps` lists executable names, case-insensitive. Copies made in these programs are not kept.

`tray_icon: false` hides the tray icon.

`width` and `height` set the popup size, at least `380` × `360`. `background_color`, `surface_color`, `accent_color` and `text_color` accept `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`; `text_color: null` keeps the theme default.

Changes made in the config file apply after a restart; changes made in the settings screen apply at once.

### Data

```text
%USERPROFILE%\.config\aea\.paste\history.dat     (or history.json without encryption)
%USERPROFILE%\.config\aea\.paste\images\         (*.bin, or *.png without encryption)
%USERPROFILE%\.config\aea\.paste\paste.log
```

The history stores text and its formatting, file paths, tags, favorites, source programs and times. `paste.log` stores shortcut, clipboard and save errors when they occur. A history file that cannot be read (for example one copied from another Windows account) is renamed to `*.unreadable` and Paste starts with an empty history. Text larger than 4 MB, formatting larger than 2 MB and images larger than 40 megapixels are skipped.

### Autostart

The installer registers Paste under:

```text
HKCU\Software\Microsoft\Windows\CurrentVersion\Run
```

Value name: `paste`, command `"<path>\paste.exe" --background`. No administrator rights are required.

### Tests

```powershell
cargo test
```

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="roadmap"></a>

## Roadmap

- [x] Text, image and file history
- [x] Search, tags, favorites and automatic categories
- [x] Encrypted history and masked passwords
- [ ] New icons in the release .exe

See the [open issues](https://github.com/akiciemir/paste/issues) for a full list of proposed features (and known issues).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="contributing"></a>

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first, then:

1. Fork the Project
2. Create your Feature Branch (`git checkout -b feature/AmazingFeature`)
3. Commit your Changes (`git commit -m 'feat: add AmazingFeature'`)
4. Push to the Branch (`git push origin feature/AmazingFeature`)
5. Open a Pull Request

### Top contributors:

<a href="https://github.com/akiciemir/paste/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=akiciemir/paste" alt="contrib.rocks image" />
</a>

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="license"></a>

## License

Distributed under the GPL-3.0 License. See [`LICENSE.md`](LICENSE.md) for more information.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="contact"></a>

## Contact

Emir Akıcı - [akici.is-a.dev](https://akici.is-a.dev) - [@akiciemir](https://github.com/akiciemir)

Project Link: [https://github.com/akiciemir/paste](https://github.com/akiciemir/paste)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="acknowledgments"></a>

## Acknowledgments

* [egui](https://github.com/emilk/egui)
* [Best-README-Template](https://github.com/othneildrew/Best-README-Template)
* [Img Shields](https://shields.io)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

[contributors-shield]: https://img.shields.io/github/contributors/akiciemir/paste.svg?style=for-the-badge
[contributors-url]: https://github.com/akiciemir/paste/graphs/contributors
[forks-shield]: https://img.shields.io/github/forks/akiciemir/paste.svg?style=for-the-badge
[forks-url]: https://github.com/akiciemir/paste/network/members
[stars-shield]: https://img.shields.io/github/stars/akiciemir/paste.svg?style=for-the-badge
[stars-url]: https://github.com/akiciemir/paste/stargazers
[issues-shield]: https://img.shields.io/github/issues/akiciemir/paste.svg?style=for-the-badge
[issues-url]: https://github.com/akiciemir/paste/issues
[license-shield]: https://img.shields.io/github/license/akiciemir/paste.svg?style=for-the-badge
[license-url]: https://github.com/akiciemir/paste/blob/main/LICENSE.md
[Rust-badge]: https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white
[Rust-url]: https://www.rust-lang.org/
[egui-badge]: https://img.shields.io/badge/egui-1E1E1E?style=for-the-badge&logo=rust&logoColor=white
[egui-url]: https://github.com/emilk/egui
