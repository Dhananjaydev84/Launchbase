<script lang="ts">
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { api, errorText, events, type AppEntry, type CloseStatus, type Config, type StoreApp } from "./lib/api";
  import Icon from "./lib/Icon.svelte";
  import StorePicker from "./lib/StorePicker.svelte";

  let config = $state<Config | null>(null);
  let list = $derived(config?.lists.find((l) => l.id === config?.selectedListId) ?? config?.lists[0]);
  let enabledCount = $derived(list?.apps.filter((a) => a.enabled).length ?? 0);

  let pathInput = $state("");
  let showStore = $state(false);
  let autostart = $state(false);
  let version = $state("");

  let renamingId = $state<string | null>(null);
  let renameValue = $state("");
  let confirmDeleteId = $state<string | null>(null);

  // Launch progress, driven by backend events.
  let launching = $state<{ listId: string; index: number; total: number; appId: string } | null>(null);
  type RowStatus = "launching" | "ok" | "error" | CloseStatus;
  let appStatus = $state<Record<string, { status: RowStatus; message?: string | null }>>({});

  const statusLabel: Record<RowStatus, string> = {
    launching: "Launching…",
    ok: "Launched",
    error: "Failed",
    closed: "Closed",
    running: "Still running",
    forced: "Force stopped",
    notRunning: "Wasn't running",
  };
  let closing = $state<string | null>(null);

  let toast = $state<{ kind: "info" | "error"; text: string } | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;

  function notify(text: string, kind: "info" | "error" = "info") {
    toast = { kind, text };
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), kind === "error" ? 6000 : 3500);
  }

  /** Runs a config-changing command and applies the returned config. */
  async function update(action: () => Promise<Config>): Promise<boolean> {
    try {
      config = await action();
      return true;
    } catch (e) {
      notify(errorText(e), "error");
      return false;
    }
  }

  // ---------------------------------------------------------------- lists

  async function selectList(id: string) {
    if (id === config?.selectedListId) return;
    confirmDeleteId = null;
    await update(() => api.selectList(id));
  }

  async function newList() {
    const names = new Set(config?.lists.map((l) => l.name));
    let name = "New list";
    for (let n = 2; names.has(name); n++) name = `New list ${n}`;
    if (await update(() => api.createList(name))) {
      startRename(config!.selectedListId!, name);
    }
  }

  function startRename(id: string, current: string) {
    confirmDeleteId = null;
    renamingId = id;
    renameValue = current;
  }

  async function commitRename() {
    const id = renamingId;
    renamingId = null;
    if (!id) return;
    const current = config?.lists.find((l) => l.id === id)?.name;
    if (renameValue.trim() && renameValue.trim() !== current) {
      await update(() => api.renameList(id, renameValue));
    }
  }

  let deleteTimer: ReturnType<typeof setTimeout> | undefined;
  async function deleteList(id: string) {
    if (confirmDeleteId !== id) {
      confirmDeleteId = id;
      clearTimeout(deleteTimer);
      deleteTimer = setTimeout(() => (confirmDeleteId = null), 3000);
      return;
    }
    confirmDeleteId = null;
    await update(() => api.deleteList(id));
  }

  // ----------------------------------------------------------------- apps

  async function addPath() {
    if (!list || !pathInput.trim()) return;
    const listId = list.id;
    if (await update(() => api.addExe(listId, pathInput))) pathInput = "";
  }

  async function browse() {
    if (!list) return;
    const listId = list.id;
    try {
      const path = await api.pickExe();
      if (path) await update(() => api.addExe(listId, path));
    } catch (e) {
      notify(errorText(e), "error");
    }
  }

  async function addStore(app: StoreApp) {
    if (!list) return;
    const listId = list.id;
    if (await update(() => api.addStoreApp(listId, app))) notify(`Added ${app.name}`);
  }

  async function toggle(app: AppEntry) {
    if (!list) return;
    const listId = list.id;
    await update(() => api.setAppEnabled(listId, app.id, !app.enabled));
  }

  async function toggleForce(app: AppEntry) {
    if (!list) return;
    const listId = list.id;
    await update(() => api.setAppForceStop(listId, app.id, !app.forceStop));
  }

  async function remove(app: AppEntry) {
    if (!list) return;
    const listId = list.id;
    await update(() => api.removeApp(listId, app.id));
  }

  let storeAdded = $derived(
    new Set(list?.apps.filter((a) => a.kind === "store").map((a) => a.target.toLowerCase()) ?? []),
  );

  // -------------------------------------------------------- launch / close

  async function launchAll() {
    if (!list) return;
    try {
      await api.launchAll(list.id);
    } catch (e) {
      notify(errorText(e), "error");
    }
  }

  async function closeAll() {
    if (!list) return;
    closing = list.id;
    try {
      await api.closeAll(list.id);
    } catch (e) {
      closing = null;
      notify(errorText(e), "error");
    }
  }

  let launchingName = $derived.by(() => {
    if (!launching || !config) return "";
    for (const l of config.lists) {
      const a = l.apps.find((a) => a.id === launching!.appId);
      if (a) return a.name;
    }
    return "";
  });

  async function toggleAutostart() {
    try {
      autostart = await api.setAutostart(!autostart);
    } catch (e) {
      notify(errorText(e), "error");
    }
  }

  function focusSelect(node: HTMLInputElement) {
    node.focus();
    node.select();
  }

  function subtitle(app: AppEntry) {
    return app.kind === "store" ? "Microsoft Store app" : app.target;
  }

  onMount(() => {
    api.getConfig().then((c) => (config = c));
    api.getAutostart().then((v) => (autostart = v));
    getVersion().then((v) => (version = v));

    const unlisten = [
      events.launchProgress((p) => {
        if (p.index === 0 && p.status === "launching") appStatus = {};
        launching = { listId: p.listId, index: p.index, total: p.total, appId: p.appId };
        appStatus[p.appId] = { status: p.status, message: p.message };
      }),
      events.launchFinished((p) => {
        launching = null;
        if (p.cancelled) notify("Launch stopped.");
        else if (p.launched === p.total) notify(`Launched ${p.total} app${p.total === 1 ? "" : "s"}.`);
        else notify(`Launched ${p.launched} of ${p.total} apps — check the ones marked failed.`, "error");
      }),
      events.closeFinished((p) => {
        closing = null;
        appStatus = Object.fromEntries(p.results.map((r) => [r.appId, { status: r.status }]));
        const count = (s: CloseStatus) => p.results.filter((r) => r.status === s).length;
        const parts = [
          count("closed") && `${count("closed")} closed`,
          count("forced") && `${count("forced")} force stopped`,
          count("running") && `${count("running")} still running`,
        ].filter(Boolean);
        if (parts.length === 0) notify("None of these apps were running.");
        else notify(parts.join(" · "), count("running") ? "error" : "info");
      }),
      events.trayError((m) => notify(m, "error")),
    ];
    return () => unlisten.forEach((u) => u.then((f) => f()));
  });
</script>

<div class="shell">
  <!-- ============================================================ sidebar -->
  <aside>
    <div class="brand">
      <span class="logo"><Icon name="play" size={12} /></span>
      <div class="brand-text">
        Launchbase
        {#if version}
          <span class="version" title="Version {version}">v{version}</span>
        {/if}
      </div>
    </div>

    <div class="section-label">Lists</div>
    <nav>
      {#each config?.lists ?? [] as l (l.id)}
        <div class="list-item" class:active={l.id === list?.id}>
          {#if renamingId === l.id}
            <input
              class="rename"
              bind:value={renameValue}
              use:focusSelect
              maxlength="60"
              onblur={commitRename}
              onkeydown={(e) => {
                if (e.key === "Enter") commitRename();
                if (e.key === "Escape") renamingId = null;
              }}
            />
          {:else}
            <button class="list-btn" onclick={() => selectList(l.id)} ondblclick={() => startRename(l.id, l.name)}>
              <Icon name="list" size={15} />
              <span class="list-name">{l.name}</span>
              <span class="count">{l.apps.length}</span>
            </button>
            <div class="list-actions">
              <button title="Rename" onclick={() => startRename(l.id, l.name)}><Icon name="pencil" size={14} /></button>
              {#if (config?.lists.length ?? 0) > 1}
                <button
                  class:confirm={confirmDeleteId === l.id}
                  title={confirmDeleteId === l.id ? "Click again to delete" : "Delete list"}
                  onclick={() => deleteList(l.id)}
                >
                  {#if confirmDeleteId === l.id}Delete?{:else}<Icon name="trash" size={14} />{/if}
                </button>
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    </nav>
    <button class="new-list" onclick={newList}><Icon name="plus" size={15} /> New list</button>

    <div class="spacer"></div>

    <label class="setting">
      <span>Start with Windows</span>
      <button class="switch" role="switch" aria-checked={autostart} aria-label="Start with Windows" onclick={toggleAutostart}></button>
    </label>
  </aside>

  <!-- =============================================================== main -->
  <main>
    {#if list}
      <header>
        <div>
          <h1>{list.name}</h1>
          <p class="muted">
            {list.apps.length} app{list.apps.length === 1 ? "" : "s"}
            {#if list.apps.length && enabledCount !== list.apps.length}· {enabledCount} enabled{/if}
          </p>
        </div>
      </header>

      <div class="add-bar">
        <form class="path" onsubmit={(e) => (e.preventDefault(), addPath())}>
          <input placeholder="Paste a path to an .exe, e.g. C:\Program Files\App\app.exe" bind:value={pathInput} spellcheck="false" />
          <button type="submit" disabled={!pathInput.trim()}>Add</button>
        </form>
        <button class="secondary" onclick={browse}><Icon name="folder" size={15} /> Browse .exe</button>
        <button class="secondary" onclick={() => (showStore = true)}><Icon name="store" size={15} /> Store app</button>
      </div>

      <section class="apps">
        {#each list.apps as app, i (app.id)}
          {@const st = appStatus[app.id]}
          <div class="app" class:disabled={!app.enabled}>
            <span class="order">{i + 1}</span>
            {#if app.icon}
              <img src={app.icon} alt="" />
            {:else}
              <span class="placeholder"><Icon name="app" size={18} /></span>
            {/if}
            <div class="info">
              <div class="name">{app.name}</div>
              <div class="sub" title={subtitle(app)}>{subtitle(app)}</div>
            </div>
            {#if st}
              <span
                class="status {st.status}"
                title={st.status === "running"
                  ? "It didn't close on its own. Tick Force stop to end it next time."
                  : (st.message ?? "")}
              >
                {statusLabel[st.status]}{st.status === "error" && st.message ? `: ${st.message}` : ""}
              </span>
            {/if}
            <label
              class="force"
              class:on={app.forceStop}
              title="If this app is still running after being asked to close, end it. Unsaved work in it is lost."
            >
              <input type="checkbox" checked={app.forceStop} onchange={() => toggleForce(app)} />
              Force stop
            </label>
            <button
              class="switch"
              role="switch"
              aria-checked={app.enabled}
              aria-label={app.enabled ? "Enabled — click to skip this app" : "Skipped — click to enable"}
              title={app.enabled ? "Enabled" : "Skipped by Launch all / Close all"}
              onclick={() => toggle(app)}
            ></button>
            <button class="remove" title="Remove from list" onclick={() => remove(app)}><Icon name="x" size={15} /></button>
          </div>
        {:else}
          <div class="empty">
            <div class="empty-icon"><Icon name="app" size={28} /></div>
            <p><strong>No apps in this list yet</strong></p>
            <p class="muted">Paste a path above, browse for an .exe, or pick a Store app.</p>
          </div>
        {/each}
      </section>

      <footer>
        <button class="danger" onclick={closeAll} disabled={enabledCount === 0 || closing !== null}>
          <Icon name="stop" size={12} /> Close all
        </button>
        <div class="progress">
          {#if launching}
            <span class="spinner"></span>
            Launching {launchingName} ({launching.index + 1} of {launching.total})
          {:else if closing}
            <span class="spinner"></span> Closing…
          {/if}
        </div>
        <button class="primary" onclick={launchAll} disabled={!!launching || enabledCount === 0}>
          <Icon name="play" size={14} /> Launch all
        </button>
      </footer>
    {/if}
  </main>
</div>

{#if toast}
  <div class="toast {toast.kind}" role="status">{toast.text}</div>
{/if}

{#if showStore}
  <StorePicker added={storeAdded} onadd={addStore} onclose={() => (showStore = false)} />
{/if}

<style>
  .shell {
    display: grid;
    grid-template-columns: 220px 1fr;
    height: 100%;
  }

  /* ---------------------------------------------------------- sidebar */
  aside {
    display: flex;
    flex-direction: column;
    background: var(--sidebar);
    border-right: 1px solid var(--border);
    padding: 16px 10px 12px;
    min-height: 0;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 650;
    font-size: 15px;
    padding: 2px 8px 18px;
  }
  .brand-text {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    line-height: 1.1;
  }
  .version {
    font-size: 11px;
    font-weight: 500;
    letter-spacing: 0.02em;
    color: var(--muted);
  }
  .logo {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 8px;
    color: #fff;
    background: linear-gradient(135deg, #6d5dfc, #3b82f6);
  }
  .section-label {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
    padding: 0 10px 6px;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-y: auto;
    min-height: 0;
  }
  .list-item {
    position: relative;
    display: flex;
    align-items: center;
    border-radius: 8px;
  }
  .list-item:hover {
    background: color-mix(in srgb, var(--text) 6%, transparent);
  }
  .list-item.active {
    background: var(--surface);
    box-shadow: var(--shadow);
  }
  .list-btn {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 9px;
    border: 0;
    background: transparent;
    padding: 8px 10px;
    text-align: left;
    color: var(--muted);
  }
  .active .list-btn {
    color: var(--text);
    font-weight: 600;
  }
  .list-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: 12px;
    color: var(--muted);
    font-weight: 400;
  }
  .list-actions {
    position: absolute;
    right: 4px;
    display: none;
    gap: 2px;
    background: inherit;
  }
  .list-item:hover .list-actions,
  .list-actions:has(.confirm) {
    display: flex;
  }
  .list-item:hover .count,
  .list-item:has(.confirm) .count {
    visibility: hidden;
  }
  .list-actions button {
    display: grid;
    place-items: center;
    height: 26px;
    min-width: 26px;
    border: 0;
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--muted);
  }
  .list-actions button:hover {
    color: var(--text);
  }
  .list-actions button.confirm {
    background: var(--danger);
    color: #fff;
    font-size: 12px;
    padding: 0 8px;
  }
  .rename {
    flex: 1;
    min-width: 0;
    margin: 3px;
    padding: 5px 8px;
    border: 1px solid var(--accent);
    border-radius: 6px;
    background: var(--surface);
    outline: 0;
  }
  .new-list {
    display: flex;
    align-items: center;
    gap: 9px;
    margin-top: 4px;
    padding: 8px 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--muted);
  }
  .new-list:hover {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .spacer {
    flex: 1;
  }
  .setting {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 10px;
    border-top: 1px solid var(--border);
    font-size: 13px;
    color: var(--muted);
  }

  /* ---------------------------------------------------------- switch */
  .switch {
    flex: none;
    position: relative;
    width: 36px;
    height: 20px;
    border: 0;
    border-radius: 999px;
    background: var(--border);
    transition: background 0.15s;
  }
  .switch::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 2px rgb(0 0 0 / 25%);
    transition: transform 0.15s;
  }
  .switch[aria-checked="true"] {
    background: var(--accent);
  }
  .switch[aria-checked="true"]::after {
    transform: translateX(16px);
  }

  /* ------------------------------------------------------------- main */
  main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  header {
    padding: 22px 28px 10px;
  }
  h1 {
    margin: 0;
    font-size: 22px;
    font-weight: 650;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .muted {
    color: var(--muted);
  }
  header p {
    margin: 2px 0 0;
    font-size: 13px;
  }

  .add-bar {
    display: flex;
    gap: 8px;
    padding: 10px 28px 14px;
  }
  .path {
    flex: 1;
    min-width: 0;
    display: flex;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
  }
  .path:focus-within {
    border-color: var(--accent);
  }
  .path input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    padding: 0 12px;
    background: transparent;
    user-select: text;
  }
  .path input::placeholder {
    color: var(--muted);
    opacity: 0.8;
  }
  .path button {
    border: 0;
    border-left: 1px solid var(--border);
    background: var(--surface-2);
    padding: 0 16px;
    font-weight: 600;
  }
  .path button:hover:not(:disabled) {
    color: var(--accent);
  }
  .secondary {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 38px;
    padding: 0 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .secondary:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .apps {
    flex: 1;
    overflow-y: auto;
    padding: 0 20px 12px 28px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .app {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .app.disabled img,
  .app.disabled .placeholder,
  .app.disabled .info {
    opacity: 0.45;
  }
  .order {
    width: 16px;
    text-align: right;
    font-size: 12px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .app img,
  .app .placeholder {
    width: 32px;
    height: 32px;
    flex: none;
    object-fit: contain;
  }
  .app .placeholder {
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--muted);
  }
  .info {
    flex: 1;
    min-width: 0;
  }
  .name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sub {
    font-size: 12px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status {
    flex: none;
    max-width: 220px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    padding: 3px 9px;
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--muted);
  }
  .status.ok {
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 12%, transparent);
  }
  .status.error,
  .status.forced {
    color: var(--danger);
    background: var(--danger-soft);
  }
  .status.running {
    color: var(--warn);
    background: color-mix(in srgb, var(--warn) 14%, transparent);
  }
  .force {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--muted);
    cursor: pointer;
    padding: 4px 6px;
    border-radius: 6px;
  }
  .force:hover {
    background: var(--surface-2);
  }
  .force.on {
    color: var(--danger);
  }
  .force input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--danger);
    cursor: pointer;
  }
  .remove {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--muted);
  }
  .remove:hover {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .empty {
    margin: auto;
    text-align: center;
    padding: 40px 20px;
  }
  .empty p {
    margin: 4px 0;
  }
  .empty-icon {
    display: inline-grid;
    place-items: center;
    width: 56px;
    height: 56px;
    margin-bottom: 10px;
    border-radius: 16px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  footer {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 28px;
    border-top: 1px solid var(--border);
    background: var(--surface);
  }
  .progress {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 9px;
    color: var(--muted);
    font-size: 13px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .primary,
  .danger {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 20px;
    border-radius: var(--radius);
    font-weight: 600;
  }
  .primary {
    border: 0;
    background: var(--accent);
    color: var(--accent-text);
    box-shadow: 0 2px 8px color-mix(in srgb, var(--accent) 35%, transparent);
  }
  .primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .danger {
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--danger);
  }
  .danger:hover:not(:disabled) {
    border-color: var(--danger);
    background: var(--danger-soft);
  }

  .spinner {
    flex: none;
    width: 14px;
    height: 14px;
    border: 2px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .toast {
    position: fixed;
    left: 50%;
    bottom: 84px;
    transform: translateX(-50%);
    max-width: min(560px, calc(100% - 48px));
    padding: 10px 16px;
    border-radius: var(--radius);
    background: var(--text);
    color: var(--bg);
    box-shadow: var(--shadow);
    font-size: 13px;
    z-index: 20;
    animation: rise 0.18s ease-out;
  }
  .toast.error {
    background: var(--danger);
    color: #fff;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translate(-50%, 6px);
    }
  }
</style>
