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

## Development

Requires Rust (MSVC toolchain), Visual Studio Build Tools with "Desktop development with C++", and Node.js LTS.

```bash
npm install
npx tauri dev      # run with hot reload
npx tauri build    # release exe + installers
```

Lists are saved to `%APPDATA%\Launchbase\config.json`.

## License

[MIT](LICENSE)
