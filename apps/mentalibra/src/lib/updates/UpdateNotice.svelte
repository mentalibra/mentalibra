<script lang="ts">
  import { pickLocale } from "#lib/i18n.ts";
  import InstallButton from "./InstallButton.svelte";
  import {
    canInstall,
    isWorthMentioning,
    onUpdateReady,
    showUpdateStatus,
    statusText,
    type UpdateProgress,
  } from "./updates.ts";

  // Works without a household: an update may be what repairs it.
  const locale = pickLocale(navigator.language);
  let progress = $state<UpdateProgress | null>(null);

  const load = () =>
    showUpdateStatus()
      .then((status) => (progress = status.progress))
      .catch(() => (progress = null));

  $effect(() => {
    void load();
    const listening = onUpdateReady(load);
    return () => void listening.then((stop) => stop());
  });

  const onvisibilitychange = () => {
    if (document.visibilityState === "visible") void load();
  };
</script>

<svelte:document {onvisibilitychange} />

{#if progress && isWorthMentioning(progress)}
  <section>
    <p role="status">{statusText(locale, progress)}</p>
    {#if canInstall(progress)}
      <InstallButton onfinished={load} />
    {/if}
  </section>
{/if}

<style>
  section {
    margin-top: 1.75rem;
  }
</style>
