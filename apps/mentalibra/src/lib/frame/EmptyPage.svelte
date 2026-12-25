<script lang="ts">
  import PageFrame from "#lib/household/PageFrame.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";

  // Stands in for the tabs whose own page is not built yet.
  let { title }: { title: MessageKey } = $props();

  const locale = pickLocale(navigator.language);
</script>

<PageFrame title={t(locale, title)}>
  <p>{t(locale, "nothingHereYet")}</p>
</PageFrame>
