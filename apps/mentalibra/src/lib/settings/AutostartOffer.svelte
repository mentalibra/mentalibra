<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import {
    closeAutostartOffer,
    isAutostartOfferDue,
    saveAutostart,
  } from "./autostart.ts";

  const locale = pickLocale(navigator.language);
  let isDue = $state(false);
  let failed = $state(false);

  $effect(() => {
    isAutostartOfferDue()
      .then((due) => (isDue = due))
      .catch(() => (isDue = false));
  });

  function close() {
    closeAutostartOffer();
    isDue = false;
  }

  async function accept() {
    failed = false;
    const outcome = await saveAutostart(true).catch(() => "NotAllowed");
    if (outcome === "Saved") close();
    else failed = true;
  }
</script>

{#if isDue}
  <section role="status">
    <p>{t(locale, "autostartOffer")}</p>
    {#if failed}
      <p role="alert">{t(locale, "autostartNotSaved")}</p>
    {/if}
    <button onclick={accept}>{t(locale, "autostartAccept")}</button>
    <button class="quiet" onclick={close}>
      {t(locale, "autostartDecline")}
    </button>
  </section>
{/if}
