<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import InstallButton from "./InstallButton.svelte";
  import {
    canInstall,
    checkForUpdates,
    onUpdateReady,
    saveUpdatePreferences,
    showUpdateStatus,
    statusText,
    type UpdateStatus,
  } from "./updates.ts";

  const locale = pickLocale(navigator.language);
  const dates = new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeStyle: "short",
  });
  let status = $state.raw<UpdateStatus | null>(null);
  let isAutomatic = $state(true);
  let busy = $state(false);
  let isNotSaved = $state(false);

  const isSupported = $derived(status?.progress.kind !== "NotSupported");

  function show(shown: UpdateStatus) {
    status = shown;
    isAutomatic = shown.preferences.is_automatic;
  }

  const load = () =>
    showUpdateStatus()
      .then(show)
      .catch(() => (status = null));

  $effect(() => {
    void load();
    const listening = onUpdateReady(load);
    return () => void listening.then((stop) => stop());
  });

  const onvisibilitychange = () => {
    if (document.visibilityState === "visible" && !busy) void load();
  };

  async function check() {
    if (busy) return;
    busy = true;
    try {
      show(await checkForUpdates());
    } catch {
      await load();
    } finally {
      busy = false;
    }
  }

  async function save() {
    isNotSaved = false;
    try {
      await saveUpdatePreferences({ is_automatic: isAutomatic });
    } catch {
      isAutomatic = !isAutomatic;
      isNotSaved = true;
    }
  }
</script>

<svelte:document {onvisibilitychange} />

{#if status}
  <h2>{t(locale, "updates")}</h2>
  <p role="status">{statusText(locale, status.progress)}</p>
  {#if isSupported}
    {#if canInstall(status.progress)}
      <InstallButton onfinished={load} />
    {/if}
    <label>
      <input type="checkbox" bind:checked={isAutomatic} onchange={save} />
      <span>
        {t(locale, "updateAutomatically")}
        <small>{t(locale, "updateAutomaticallyHint")}</small>
      </span>
    </label>
    {#if isNotSaved}
      <p role="alert">{t(locale, "settingsNotSaved")}</p>
    {/if}
    <button class="quiet" onclick={check} disabled={busy}>
      {t(locale, busy ? "checkingForUpdates" : "checkForUpdates")}
    </button>
  {/if}
  <p class="hint">
    {t(locale, "version")}
    {status.running_version}{#if status.last_success_at},
      {t(locale, "lastUpdateCheck")}
      {dates.format(status.last_success_at.unix_millis)}{/if}
  </p>
{/if}

<style>
  h2 {
    font-size: 1.1rem;
    margin: 2rem 0 0;
  }

  label {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: var(--touch-size);
    margin-top: 1rem;
  }

  input {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }

  small {
    display: block;
    font-size: 0.9em;
    opacity: 0.8;
  }

  .hint {
    font-size: 0.9em;
  }
</style>
