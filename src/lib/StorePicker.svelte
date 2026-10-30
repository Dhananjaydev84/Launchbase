<script lang="ts" module>
  import type { StoreApp } from "./api";
  // Listing Store apps takes a few seconds, so keep the result for the session.
  let cache: StoreApp[] | null = null;
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorText } from "./api";
  import Icon from "./Icon.svelte";

  let {
    added,
    onadd,
    onclose,
  }: {
    /** AUMIDs already in the current list (lowercase) */
    added: Set<string>;
    onadd: (app: StoreApp) => Promise<void>;
    onclose: () => void;
  } = $props();

  let apps = $state<StoreApp[]>(cache ?? []);
  let loading = $state(cache === null);
  let error = $state<string | null>(null);
  let query = $state("");
  let adding = $state<string | null>(null);

  let filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return q ? apps.filter((a) => a.name.toLowerCase().includes(q)) : apps;
  });

  async function load(force = false) {
    if (cache && !force) return;
    loading = true;
    error = null;
    try {
      cache = await api.listStoreApps();
      apps = cache;
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }

  async function add(app: StoreApp) {
    adding = app.aumid;
    try {
      await onadd(app);
    } finally {
      adding = null;
    }
  }

  function focus(node: HTMLInputElement) {
    node.focus();
  }

  onMount(() => {
    load();
  });
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Add a Store app">
    <header>
      <h2>Add a Store app</h2>
      <button class="icon-btn" title="Refresh" onclick={() => load(true)} disabled={loading}>
        <Icon name="refresh" />
      </button>
      <button class="icon-btn" title="Close" onclick={onclose}><Icon name="x" /></button>
    </header>

    <label class="search">
      <Icon name="search" />
      <input placeholder="Search installed Store apps" bind:value={query} use:focus />
    </label>

    <div class="results">
      {#if loading}
        <div class="state"><span class="spinner"></span> Finding your Store apps…</div>
      {:else if error}
        <div class="state error">{error}</div>
      {:else if filtered.length === 0}
        <div class="state">No Store apps match “{query}”.</div>
      {:else}
        {#each filtered as app (app.aumid)}
          {@const isAdded = added.has(app.aumid.toLowerCase())}
          <div class="row">
            {#if app.icon}
              <img src={app.icon} alt="" />
            {:else}
              <span class="placeholder"><Icon name="app" /></span>
            {/if}
            <span class="name" title={app.name}>{app.name}</span>
            {#if isAdded}
              <span class="added"><Icon name="check" size={14} /> Added</span>
            {:else}
              <button class="add" onclick={() => add(app)} disabled={adding !== null}>
                {adding === app.aumid ? "Adding…" : "Add"}
              </button>
            {/if}
          </div>
        {/each}
      {/if}
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgb(10 12 20 / 45%);
    display: grid;
    place-items: center;
    padding: 24px;
    z-index: 10;
  }
  .dialog {
    width: min(520px, 100%);
    height: min(560px, 100%);
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 14px;
    box-shadow: var(--shadow);
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 14px 12px 10px 18px;
  }
  h2 {
    font-size: 16px;
    font-weight: 600;
    margin: 0;
    flex: 1;
  }
  .icon-btn {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--muted);
  }
  .icon-btn:hover:not(:disabled) {
    background: var(--surface-2);
    color: var(--text);
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 16px 10px;
    padding: 0 12px;
    height: 38px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--muted);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--text);
  }
  .results {
    flex: 1;
    overflow-y: auto;
    padding: 0 8px 10px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 7px 10px;
    border-radius: 8px;
  }
  .row:hover {
    background: var(--surface-2);
  }
  img,
  .placeholder {
    width: 28px;
    height: 28px;
    flex: none;
    object-fit: contain;
  }
  .placeholder {
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .add {
    border: 1px solid var(--border);
    background: var(--surface);
    border-radius: 7px;
    padding: 4px 14px;
  }
  .add:hover:not(:disabled) {
    border-color: var(--accent);
    color: var(--accent);
  }
  .added {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--ok);
    font-size: 13px;
    padding-right: 6px;
  }
  .state {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    height: 100%;
    color: var(--muted);
    text-align: center;
    padding: 20px;
  }
  .state.error {
    color: var(--danger);
  }
  .spinner {
    width: 16px;
    height: 16px;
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
</style>
