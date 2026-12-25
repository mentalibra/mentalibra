<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import PageFrame from "./PageFrame.svelte";
  import { lockPrivate, privateArea } from "./private-area.svelte.ts";
  import PrivatePinForm from "./PrivatePinForm.svelte";

  const locale = pickLocale(navigator.language);
</script>

<PageFrame title={t(locale, "privateTitle")}>
  {#if privateArea.open}
    <p>{t(locale, "privateOpen")}</p>
    <button onclick={lockPrivate}>{t(locale, "lockNow")}</button>
  {:else}
    <p>{t(locale, "privateLocked")}</p>
    <PrivatePinForm />
  {/if}
</PageFrame>
