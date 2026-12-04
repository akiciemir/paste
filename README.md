<p align="center"><img src="assets/logo.svg" width="96" alt="Paste"></p>
<h1 align="center">Paste</h1>
<p align="center">Clipboard history for Windows. Search, tags, favorites, automatic categories, masked passwords.</p>
<p align="center">English | <a href="README.tr.md">Türkçe</a></p>

---

## Features

- Keeps what you copy: text, images and files (as paths).
- Opens a compact popup at the cursor with a global shortcut (default `Ctrl+Shift+V`).
- Choose an item and Paste pastes it into the window you were in. `Ctrl+Enter` only copies it.
- Search as you type. `#tag` filters by tag.
- Tags, favorites, and filters for each category.
- Automatic categories: text, links, code, images, files, paths, emails, colors, numbers.
- Copying the same thing again moves it to the top instead of adding a duplicate.
- Passwords from password managers are masked and kept in memory only (see [Privacy](#privacy)).
- Favorites are never removed by the item limit or by "Clear history".
- JSON config for the shortcut, item limit, paste behavior, privacy, window size and colors.
- Hidden startup and Windows autostart. Open it from the Start Menu, Windows Search or a launcher such as [zest](https://github.com/akiciemir/zest).
- No Tauri and no webview.

## Keys

| Key | Action |
|---|---|
| `Ctrl+Shift+V` | Open or close the popup |
| Type | Search. `#work` matches items tagged `work` |
| `↑` `↓` `PgUp` `PgDn` | Move the selection |
| `Enter` or click | Paste into the previous window |
| `Ctrl+Enter` | Copy without pasting |
| `Ctrl+D` | Add to or remove from favorites |
| `Ctrl+T` | Edit tags (comma separated), `Enter` saves |
| `Ctrl+R` | Show or hide a masked item |
| `Shift+Delete` | Delete the item |
| `Esc` | Clear the search, then close |

Right-click an item for the same actions. The `⋯` menu opens the config and the data folder, clears the history (favorites stay) and quits Paste.

## Privacy

> [!WARNING]
> History is stored in `%USERPROFILE%\.config\aea\.paste` **without encryption**. Anyone who can read your user folder can read it.

- Many password managers, KeePass and KeePassXC among them, mark the passwords they copy as private (`ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory = 0`). Paste detects these marks. It shows such items masked (`••••••`) and keeps them **in memory only**. They are never written to disk and are gone when Paste exits.
- Search does not look inside masked items. It only matches their tags.
- When a private item is copied back, Paste copies the private marks with it, so Windows clipboard history and other tools skip it again.
- A password copied from an app that does not set these marks (for example a plain text file) is stored like any other text. Paste cannot tell that it is a password.
- `save_sensitive: true` writes private items to `history.json` as well. This is unencrypted. While it is on, Paste shows a red warning.
- `capture_sensitive: false` stops Paste from keeping private items at all, not even in memory.
- Paste shows these points once on first start.

## Requirements

- Windows 10 version 2004 or later, or Windows 11.
- Rust stable, only when building from source.

## Install

Download the latest release, register autostart, and start Paste:

```powershell
irm https://raw.githubusercontent.com/akiciemir/paste/main/install.ps1 | iex
```

Or build from a clone:

```powershell
.\install.ps1 -FromSource
```

The script stops a running copy first, copies `paste.exe` to `%LOCALAPPDATA%\paste`, adds a Start Menu shortcut and the autostart entry, and starts Paste in the background. Options: `-InstallDir <path>`, `-Token <github token>` (or `GH_TOKEN`) for a private repository.

## Uninstall

```powershell
.\uninstall.ps1
```

Stops Paste, removes the autostart entry and the Start Menu shortcut, and deletes `%LOCALAPPDATA%\paste` and `%USERPROFILE%\.config\aea\.paste`. Add `-KeepData` to keep `%USERPROFILE%\.config\aea\.paste` (history, images and config).

## Build and run

```powershell
cargo build --release
.\target\release\paste.exe
```

Started by hand, Paste shows its popup. Started with `--background` (as autostart does), it stays hidden. Only one Paste runs at a time: starting it again shows the running one.

## Config

Config file, created on first start:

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
  "width": 460,
  "height": 560,
  "background_color": "#16161a",
  "surface_color": "#1f1f25",
  "accent_color": "#3b82f6",
  "text_color": null
}
```

`shortcut` takes the modifiers `Win`, `Ctrl`, `Alt`, `Shift` plus one key, for example `Win+Alt+V`. A key without a modifier is accepted only for `F1`–`F24`. Invalid shortcuts fall back to `Ctrl+Shift+V`. If another program already owns the shortcut, Paste still catches it with a keyboard hook for letters, digits and `F1`–`F24`. Some programs use `Ctrl+Shift+V` for "paste as plain text"; while Paste runs, it takes that shortcut, so pick another one if you need it.

`max_items` is the number of items kept, `1` to `5000`. Favorites do not count toward it. When the limit is reached, the oldest item goes first.

`paste_on_select: false` makes `Enter` and click only copy the item.

`capture_sensitive` and `save_sensitive` are described under [Privacy](#privacy).

`width` and `height` set the popup size, at least `380` × `360`. `background_color`, `surface_color`, `accent_color` and `text_color` accept `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`; `text_color: null` keeps the theme default.

Restart Paste after editing the config.

## Data

```text
%USERPROFILE%\.config\aea\.paste\history.json
%USERPROFILE%\.config\aea\.paste\images\
%USERPROFILE%\.config\aea\.paste\paste.log
```

`history.json` stores text, file paths, tags, favorites and times. Copied images are saved as PNG files in `images\`. `paste.log` stores shortcut, clipboard and save errors when they occur. Text larger than 4 MB and images larger than 40 megapixels are skipped.

## Autostart

The installer registers Paste under:

```text
HKCU\Software\Microsoft\Windows\CurrentVersion\Run
```

Value name: `paste`, command `"<path>\paste.exe" --background`. No administrator rights are required.

## Tests

```powershell
cargo test
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

GPL-3.0. See [LICENSE.md](LICENSE.md).

## Repository

https://github.com/akiciemir/paste
