import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type AppKind = "exe" | "store";

export interface AppEntry {
  id: string;
  name: string;
  kind: AppKind;
  /** .exe path, or AppUserModelID for Store apps */
  target: string;
  enabled: boolean;
  /** End the app if it's still running after the gentle close. */
  forceStop: boolean;
  icon?: string | null;
}

export interface AppList {
  id: string;
  name: string;
  apps: AppEntry[];
}

export interface Config {
  version: number;
  lists: AppList[];
  selectedListId: string | null;
}

export interface StoreApp {
  name: string;
  aumid: string;
  icon?: string | null;
}

export interface LaunchProgress {
  listId: string;
  appId: string;
  index: number;
  total: number;
  status: "launching" | "ok" | "error";
  message?: string | null;
}

export interface LaunchFinished {
  listId: string;
  launched: number;
  total: number;
  cancelled: boolean;
}

export type CloseStatus = "closed" | "running" | "forced" | "notRunning";

export interface CloseFinished {
  listId: string;
  results: { appId: string; status: CloseStatus }[];
}

export const api = {
  getConfig: () => invoke<Config>("get_config"),
  createList: (name: string) => invoke<Config>("create_list", { name }),
  renameList: (listId: string, name: string) => invoke<Config>("rename_list", { listId, name }),
  deleteList: (listId: string) => invoke<Config>("delete_list", { listId }),
  selectList: (listId: string) => invoke<Config>("select_list", { listId }),

  pickExe: () => invoke<string | null>("pick_exe"),
  addExe: (listId: string, path: string) => invoke<Config>("add_exe", { listId, path }),
  listStoreApps: () => invoke<StoreApp[]>("list_store_apps"),
  addStoreApp: (listId: string, app: StoreApp) =>
    invoke<Config>("add_store_app", { listId, aumid: app.aumid, name: app.name, icon: app.icon ?? null }),
  removeApp: (listId: string, appId: string) => invoke<Config>("remove_app", { listId, appId }),
  setAppEnabled: (listId: string, appId: string, enabled: boolean) =>
    invoke<Config>("set_app_enabled", { listId, appId, enabled }),
  setAppForceStop: (listId: string, appId: string, forceStop: boolean) =>
    invoke<Config>("set_app_force_stop", { listId, appId, forceStop }),

  launchAll: (listId: string) => invoke<void>("launch_all", { listId }),
  closeAll: (listId: string) => invoke<void>("close_all", { listId }),

  getAutostart: () => invoke<boolean>("get_autostart"),
  setAutostart: (enabled: boolean) => invoke<boolean>("set_autostart", { enabled }),
};

export const events = {
  launchProgress: (cb: (p: LaunchProgress) => void): Promise<UnlistenFn> =>
    listen<LaunchProgress>("launch-progress", (e) => cb(e.payload)),
  launchFinished: (cb: (p: LaunchFinished) => void): Promise<UnlistenFn> =>
    listen<LaunchFinished>("launch-finished", (e) => cb(e.payload)),
  closeFinished: (cb: (p: CloseFinished) => void): Promise<UnlistenFn> =>
    listen<CloseFinished>("close-finished", (e) => cb(e.payload)),
  trayError: (cb: (message: string) => void): Promise<UnlistenFn> =>
    listen<string>("tray-error", (e) => cb(e.payload)),
};

/** Tauri rejects commands with the Rust `Err` string; normalise anything else. */
export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong.";
}
