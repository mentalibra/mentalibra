<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import UpdateNotice from "#lib/updates/UpdateNotice.svelte";
  import { current } from "./current-page.svelte.ts";
  import PageFrame from "./PageFrame.svelte";
  import type { StoreProblem } from "./setup.ts";

  let { problem }: { problem: StoreProblem } = $props();

  const explanations: Record<StoreProblem["kind"], MessageKey> = {
    KeystoreUnavailable: "keystoreUnavailable",
    KeyringDamaged: "householdDamaged",
    AreaMissing: "householdDamaged",
    DeviceLogMissing: "householdDamaged",
    DeviceLogDamaged: "householdDamaged",
    AreaDamaged: "householdDamaged",
    AreaUnreadable: "householdDamaged",
    UnknownFormat: "unknownFormat",
  };
  const locale = pickLocale(navigator.language);
</script>

<PageFrame title={t(locale, "storageProblemTitle")}>
  <p>{t(locale, explanations[problem.kind])}</p>
  <p>{t(locale, "nothingChanged")}</p>
  <button onclick={() => (current.page = { name: "starting" })}>
    {t(locale, "tryAgain")}
  </button>
  <UpdateNotice />
</PageFrame>
