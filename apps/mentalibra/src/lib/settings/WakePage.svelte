<script lang="ts">
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import {
    chooseWakeMethod,
    offeredApps,
    onWakeEndpointUpdated,
    openWakeAppStore,
    showWakeSettings,
    wakeStateText,
    type WakeMethod,
    type WakeSettings,
  } from "./wake.ts";

  /** With `ondone` it is the last step of the setup, which can be skipped. */
  let { ondone }: { ondone?: () => void } = $props();

  const locale = pickLocale(navigator.language);
  let settings = $state.raw<WakeSettings | null>(null);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);
  const apps = $derived(settings ? offeredApps(settings) : []);
  const isOff = $derived(settings?.state === "PeriodicOnly");

  async function load() {
    try {
      settings = await showWakeSettings();
    } catch {
      problem = "wakeNotShown";
    }
  }

  async function choose(method: WakeMethod) {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      const outcome = await chooseWakeMethod(method);
      if (outcome === "NoDistributor") problem = "wakeAppGone";
    } catch {
      problem = "wakeNotSaved";
    } finally {
      busy = false;
    }
    await load();
  }

  $effect(() => {
    void load();
    const listening = onWakeEndpointUpdated(() => void load());
    // Back from the store, there may be an app now.
    const look = () => {
      if (document.visibilityState === "visible") void load();
    };
    document.addEventListener("visibilitychange", look);
    return () => {
      document.removeEventListener("visibilitychange", look);
      void listening.then((stop) => stop());
    };
  });
</script>

<PageFrame title={t(locale, "wakeTitle")}>
  <p>{t(locale, "wakeIntro")}</p>
  <p>{t(locale, "wakePrivacy")}</p>
  {#if settings && !(ondone && isOff)}
    <p role="status">
      <strong>{t(locale, wakeStateText(settings.state))}</strong>
    </p>
  {/if}
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  {#if settings}
    {#each apps as app (app.distributor_id)}
      <button
        disabled={busy}
        onclick={() =>
          choose({ kind: "Distributor", value: app.distributor_id })}
      >
        {t(locale, "wakeTurnOn").replace("{app}", () => app.name)}
      </button>
    {/each}
    {#if settings.distributors.length === 0}
      <button onclick={() => openWakeAppStore(false)}>
        {t(locale, "ntfyAtFDroid")}
      </button>
      <button onclick={() => openWakeAppStore(true)}>
        {t(locale, "ntfyAtGooglePlay")}
      </button>
    {/if}
    {#if !isOff && !ondone}
      <button
        class="quiet"
        disabled={busy}
        onclick={() => choose({ kind: "PeriodicOnly" })}
      >
        {t(locale, "wakeTurnOff")}
      </button>
    {/if}
  {/if}
  {#if ondone}
    <button class={isOff ? "quiet" : ""} onclick={ondone}>
      {t(locale, isOff || !settings ? "wakeLater" : "wakeContinue")}
    </button>
  {/if}
</PageFrame>
