# Launchbase

**Open your go-to apps in one click, and close them all just as fast. No more opening and closing a bunch of apps by hand.**

> **Windows 11 only.**

A small Windows 11 tray app that keeps lists of apps. One click opens every app in a
list, one after another; another click closes them all together.

- Multiple named lists, each with its own **Launch all** / **Close all**
- Add apps by pasting an `.exe` path, browsing for one, or picking an installed Microsoft Store app
- Apps launch in order, 1 second apart, just like a double-click
- **Close all** is gentle — the same as clicking each app's X, so unsaved work can still prompt
- Closing the window hides it to the tray; right-click the tray icon to launch, close or exit
- Optional start with Windows (starts hidden in the tray)

Built with Rust + Tauri 2 and Svelte 5. See [SPEC.md](SPEC.md) for details.

## Installation

### Download (recommended)

1. Go to the **[latest release](https://github.com/Dhananjaydev84/Launchbase/releases/latest)**.
2. Under **Assets**, download `Launchbase-vX.Y.Z.exe` (the version number changes with each release).
3. Double-click the downloaded file to start Launchbase. There's nothing to install: it's a single standalone file.

You can move the exe anywhere you like (for example `C:\Apps\Launchbase\`) and pin it to Start or the taskbar. To have it start with Windows, turn on **Start with Windows** in the app.

Your lists are saved to `%APPDATA%\Launchbase\config.json`, so they're kept when you move the exe or replace it with a newer version.

> **"Blocked by Smart App Control" or "Windows protected your PC"?** Launchbase isn't code-signed yet, so Windows may warn about it. On the SmartScreen warning, click **More info → Run anyway**. Smart App Control can block unsigned apps outright; it can be turned off in **Windows Security → App & browser control**.

**Updating:** download the newer exe from the latest release and use it in place of the old one. Your lists carry over.

### Build from source

If you'd rather build Launchbase yourself, it takes a few minutes the first time.

#### Prerequisites

Install these once:

1. **[Git](https://git-scm.com/download/win)**, to clone the repository.
2. **[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)**: in the installer, tick the **Desktop development with C++** workload. Rust needs it to build Windows apps.
3. **[Rust](https://rustup.rs/)**: run the installer and accept the defaults.
4. **[Node.js](https://nodejs.org/) (LTS version)**: accept the defaults.

Restart your terminal after installing these so it picks them up.

#### Build

Open PowerShell or Command Prompt and run:

```bash
git clone https://github.com/Dhananjaydev84/Launchbase.git
cd Launchbase
npm install
npx tauri build --no-bundle
```

The first build downloads and compiles everything, which takes about 5 minutes. Later builds are faster.

#### Run

When the build finishes, the app is at:

```
Launchbase\src-tauri\target\release\launchbase.exe
```

Double-click `launchbase.exe` to start it. It works the same as the downloaded exe, so the notes above about moving it, starting with Windows and the Windows warning apply here too.

## Development

To run Launchbase with live reload while editing the code:

```bash
npx tauri dev
```

## License

[MIT](LICENSE)

## A note from the developer

Launchbase is built and maintained by one college student in their spare time. Classes and exams come first, so new features, bug fixes and replies to issues may take a while. Thanks for your patience!

Bug reports and ideas are welcome: open an [issue](https://github.com/Dhananjaydev84/Launchbase/issues), and I'll get to it when I can. For security problems, please follow [SECURITY.md](SECURITY.md) instead.
