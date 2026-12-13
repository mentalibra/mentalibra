<script lang="ts">
  import { resolve } from "$app/paths";
  import { invoke } from "@tauri-apps/api/core";
  import { pickLocale, t } from "#lib/i18n.ts";

  type Status = {
    distributor: string | null;
    distributors: string[];
    endpoint: string | null;
    error: string | null;
    wakes: { time: number; size: number }[];
  };
  type Sent = { status: number; duration_ms: number };

  const ENDPOINT_KEY = "wake-test-endpoint";
  const locale = pickLocale(navigator.language);
  let status = $state<Status | null>(null);
  let statusError = $state("");
  let target = $state(localStorage.getItem(ENDPOINT_KEY) ?? "");
  let sent = $state<{ at: number; result: Sent }[]>([]);
  let error = $state("");

  const time = (ms: number) =>
    new Date(ms).toLocaleTimeString(locale, {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });

  async function refresh() {
    try {
      status = await invoke<Status>("plugin:unifiedpush|status");
      statusError = "";
    } catch (e) {
      statusError = String(e);
    }
  }

  $effect(() => {
    refresh();
    const timer = setInterval(refresh, 5000);
    return () => clearInterval(timer);
  });

  async function register() {
    try {
      status = await invoke<Status>("plugin:unifiedpush|register");
    } catch (e) {
      statusError = String(e);
    }
  }

  async function unregister() {
    status = await invoke<Status>("plugin:unifiedpush|unregister");
  }

  async function copyEndpoint() {
    if (status?.endpoint) await navigator.clipboard.writeText(status.endpoint);
  }

  async function send() {
    error = "";
    localStorage.setItem(ENDPOINT_KEY, target.trim());
    try {
      const result = await invoke<Sent>("wake_spike_send", {
        endpoint: target,
      });
      sent = [{ at: Date.now(), result }, ...sent];
    } catch (e) {
      error = String(e);
    }
  }
</script>

<main>
  <p><a href={resolve("/")}>← {t(locale, "back")}</a></p>
  <h1>{t(locale, "wakeTest")}</h1>
  <p class="lead">{t(locale, "wakeTestIntro")}</p>

  <section>
    <h2>{t(locale, "receiveOnThisPhone")}</h2>
    {#if statusError}
      <p class="meta">{statusError}</p>
    {/if}
    {#if status}
      <dl>
        <dt>{t(locale, "distributor")}</dt>
        <dd>{status.distributor ?? "–"}</dd>
        <dt>{t(locale, "endpoint")}</dt>
        <dd><code>{status.endpoint ?? "–"}</code></dd>
      </dl>
      {#if status.error}<p class="error">{status.error}</p>{/if}
      <p>
        <button onclick={register}>{t(locale, "registerPush")}</button>
        {#if status.endpoint}
          <button onclick={copyEndpoint}>{t(locale, "copy")}</button>
          <button onclick={unregister}>{t(locale, "unregisterPush")}</button>
        {/if}
        <button onclick={refresh}>{t(locale, "refresh")}</button>
      </p>
      <h3>{t(locale, "receivedSignals")}</h3>
      <ul>
        {#each status.wakes as wake (wake.time)}
          <li>{time(wake.time)} ({wake.size} bytes)</li>
        {/each}
      </ul>
    {/if}
  </section>

  <section>
    <h2>{t(locale, "sendFromThisDevice")}</h2>
    <label for="target">{t(locale, "endpointOfPhone")}</label>
    <input
      id="target"
      bind:value={target}
      autocomplete="off"
      spellcheck="false"
    />
    <button onclick={send} disabled={!target.trim()}>
      {t(locale, "sendSignal")}
    </button>
    <ul>
      {#each sent as entry (entry.at)}
        <li>
          {t(locale, "sentAt")}
          {time(entry.at)} · HTTP {entry.result.status} · {entry.result
            .duration_ms} ms
        </li>
      {/each}
    </ul>
    {#if error}<p class="error">{error}</p>{/if}
  </section>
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
    font-size: 1.1rem;
  }

  h3 {
    font-size: 1rem;
  }

  section {
    margin-top: 1.75rem;
  }

  code {
    word-break: break-all;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.3rem 1rem;
  }

  dd {
    margin: 0;
  }

  label {
    display: block;
    font-weight: 600;
    margin-bottom: 0.4rem;
  }

  input {
    display: block;
    width: 100%;
    box-sizing: border-box;
    font: inherit;
    padding: 0.5rem;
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

  .meta {
    font-size: 0.85rem;
    color: #6b7579;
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
