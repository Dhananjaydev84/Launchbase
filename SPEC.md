# Launchbase — Spec

A small Windows tray app that keeps lists of apps. One click opens every app in a
list, one after another; another click closes them all together.

## Tech stack

| Layer      | Choice                                       |
|------------|----------------------------------------------|
| Backend    | Rust + Tauri 2                               |
| UI         | Svelte 5 + TypeScript (plain, no SvelteKit)  |
| Build tool | Vite (dev only, not shipped)                 |
| Rendering  | WebView2 (built into Windows 11)             |
| Storage    | JSON at `%APPDATA%\Launchbase\config.json`   |
| Output     | Standalone `.exe` + installer                |

## Features (v1)

### Lists
- Multiple named lists (create, rename, delete). Shown in a left sidebar.
- Each list has its own **Launch all** and **Close all**.
- First run creates a list called "Default".

### Adding apps
- Type/paste an `.exe` path, or **Add .exe** (file picker filtered to `.exe`).
- **Add Store app** — searchable picker of installed Microsoft Store apps.
- Each app shows its icon, can be removed, and has an enable/disable toggle
  (disabled apps are skipped by Launch all / Close all).

### Launch all
- Enabled apps in list order, **1 second apart**.
- Opened like a double-click (`ShellExecuteExW`), working dir = exe's folder;
  apps that need admin show the normal UAC prompt.
- Store apps launched via `IApplicationActivationManager::ActivateApplication`.

### Close all
- **Gentle only** — `WM_CLOSE` to the app's top-level windows, same as clicking X.
- Targets apps in that list that Launchbase started.
- **Launcher fallback:** if the started PID has exited (Discord, Steam, …),
  close processes whose exe lives in the same folder as the listed exe.
- An app present in two lists is closed by either list's Close all.
- Store app windows hosted by `ApplicationFrameHost` are found and closed.

### Tray
- Window X hides to tray. Left-click tray shows window.
- Right-click menu: Launch all / Close all (current list), Exit.
- Single instance: opening again focuses the existing window.
- Start with Windows (setting, off by default), starts hidden in tray.

## Later (not in v1)
`.lnk` shortcuts, launch arguments, run as admin, drag to reorder, custom delay,
auto-launch a list at login, running/stopped status, force close.
