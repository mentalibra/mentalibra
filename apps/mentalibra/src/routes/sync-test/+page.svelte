<script lang="ts">
  import { resolve } from "$app/paths";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";

  type Status = { endpoint_id: string; entry: string };
  type Report = {
    connect_ms: number;
    total_ms: number;
    path: "direct" | "relay" | "unknown";
    changed: boolean;
    sent_frames: number;
    entry: string;
  };

  const PEER_KEY = "sync-test-peer";
  const pathKeys: Record<Report["path"], MessageKey> = {
    direct: "pathDirect",
    relay: "pathRelay",
    unknown: "pathUnknown",
  };

  const locale = pickLocale(navigator.language);
  let status = $state<Status | null>(null);
  let entry = $state("");
  let peer = $state(localStorage.getItem(PEER_KEY) ?? "");
  let report = $state<Report | null>(null);
  let error = $state("");
  let busy = $state(false);
  let copied = $state(false);
  let changedByPeer = $state(false);

  $effect(() => {
    invoke<Status>("sync_spike_status")
      .then((result) => {
        status = result;
        entry = result.entry;
      })
      .catch((e) => (error = String(e)));
    const unlisten = listen<string>("sync-spike-changed", (event) => {
      entry = event.payload;
      changedByPeer = true;
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  });

  async function copyId() {
    if (!status) return;
    await navigator.clipboard.writeText(status.endpoint_id);
    copied = true;
  }

  async function save() {
    error = "";
    changedByPeer = false;
    try {
      await invoke("sync_spike_set_entry", { text: entry });
    } catch (e) {
      error = String(e);
    }
  }

  async function syncNow() {
    error = "";
    report = null;
    busy = true;
    localStorage.setItem(PEER_KEY, peer.trim());
    try {
      await invoke("sync_spike_set_entry", { text: entry });
      report = await invoke<Report>("sync_spike_sync", { peer });
      entry = report.entry;
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<main>
  <p><a href={resolve("/")}>← {t(locale, "back")}</a></p>
  <h1>{t(locale, "syncTest")}</h1>
  <p class="lead">{t(locale, "syncTestIntro")}</p>

  <section>
    <h2>{t(locale, "thisDevice")}</h2>
    {#if status}
      <code>{status.endpoint_id}</code>
      <button onclick={copyId}>
        {copied ? t(locale, "copied") : t(locale, "copy")}
      </button>
    {:else}
      <p>…</p>
    {/if}
  </section>

  <section>
    <label for="entry">{t(locale, "entry")}</label>
    <textarea id="entry" rows="3" bind:value={entry}></textarea>
    <button onclick={save}>{t(locale, "save")}</button>
    {#if changedByPeer}
      <p class="hint">{t(locale, "changedByPeer")}</p>
    {/if}
  </section>

  <section>
    <label for="peer">{t(locale, "otherDevice")}</label>
    <input id="peer" bind:value={peer} autocomplete="off" spellcheck="false" />
    <button onclick={syncNow} disabled={busy || peer.trim() === ""}>
      {busy ? t(locale, "syncing") : t(locale, "syncNow")}
    </button>
  </section>

  {#if report}
    <dl>
      <dt>{t(locale, "connectTime")}</dt>
      <dd>{report.connect_ms} ms</dd>
      <dt>{t(locale, "totalTime")}</dt>
      <dd>{report.total_ms} ms</dd>
      <dt>{t(locale, "path")}</dt>
      <dd>{t(locale, pathKeys[report.path])}</dd>
      <dt>{t(locale, "receivedChanges")}</dt>
      <dd>{report.changed ? t(locale, "yes") : t(locale, "no")}</dd>
    </dl>
  {/if}

  {#if error}
    <p class="error">{error}</p>
  {/if}
</main>

<style>
  :root {
    font-family: system-ui, sans-serif;
    color: #1f2a2e;
    background: #f6f5f1;
  }

  main {
    max-width: 36rem;
    margin: 0 auto;
    padding: 2rem 1.25rem;
  }

  a {
    color: inherit;
  }

  h1 {
    font-weight: 600;
    font-size: 1.5rem;
    margin: 0 0 0.5rem;
  }

  h2 {
    font-size: 1rem;
    margin: 0 0 0.5rem;
  }

  section {
    margin-top: 1.75rem;
  }

  code {
    display: block;
    word-break: break-all;
    font-size: 0.85rem;
    margin-bottom: 0.5rem;
  }

  label {
    display: block;
    font-weight: 600;
    margin-bottom: 0.4rem;
  }

  textarea,
  input {
    display: block;
    width: 100%;
    box-sizing: border-box;
    font: inherit;
    padding: 0.6rem;
    margin-bottom: 0.5rem;
    border: 1px solid #b9c0c2;
    border-radius: 0.4rem;
    background: transparent;
    color: inherit;
  }

  button {
    font: inherit;
    padding: 0.5rem 1rem;
    border-radius: 0.4rem;
    border: 1px solid currentColor;
    background: transparent;
    color: inherit;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.3rem 1rem;
    margin-top: 1.75rem;
  }

  dd {
    margin: 0;
  }

  .hint {
    color: #4d6b5c;
  }

  .error {
    color: #a33b2f;
    word-break: break-word;
  }

  @media (prefers-color-scheme: dark) {
    :root {
      color: #e8eaea;
      background: #161a1c;
    }
  }
</style>
