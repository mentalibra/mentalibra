<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { saveAutostart, showBackgroundSettings } from "./autostart.ts";

  const locale = pickLocale(navigator.language);
  let isAvailable = $state(false);
  let isOn = $state(false);
  let busy = $state(false);
  let failed = $state(false);

  const load = () =>
    showBackgroundSettings()
      .then(({ autostart }) => {
        isAvailable = autostart !== "NotAvailable";
        isOn = autostart === "On";
      })
      .catch(() => (isAvailable = false));

  $effect(() => void load());

  // Somebody may have changed it in the settings of Windows.
  const onvisibilitychange = () => {
    if (document.visibilityState === "visible" && !busy) void load();
  };

  async function save() {
    busy = true;
    failed = false;
    try {
      failed = (await saveAutostart(isOn)) === "NotAllowed";
    } catch {
      failed = true;
    } finally {
      await load();
      busy = false;
    }
  }
</script>

<svelte:document {onvisibilitychange} />

{#if isAvailable}
  <h2>{t(locale, "autostartTitle")}</h2>
  <label>
    <input
      type="checkbox"
      bind:checked={isOn}
      onchange={save}
      disabled={busy}
    />
    <span>
      {t(locale, "autostart")}
      <small>{t(locale, "autostartHint")}</small>
    </span>
  </label>
  {#if failed}
    <p role="alert">{t(locale, "autostartNotSaved")}</p>
  {/if}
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
</style>
