<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import PageFrame from "./PageFrame.svelte";
  import { pageAfterUnlock, unlockApp } from "./setup.ts";

  const locale = pickLocale(navigator.language);
  let pin = $state("");
  let wrongPin = $state(false);
  let busy = $state(false);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    try {
      const outcome = await unlockApp(pin);
      wrongPin = outcome.kind === "WrongPin";
      pin = "";
      current.page = pageAfterUnlock(outcome) ?? current.page;
    } finally {
      busy = false;
    }
  }
</script>

<PageFrame title={t(locale, "unlockTitle")}>
  <form onsubmit={submit}>
    <Field
      label={t(locale, "pin")}
      problem={wrongPin ? t(locale, "wrongPin") : undefined}
      bind:value={pin}
      type="password"
      inputmode="numeric"
      autocomplete="off"
    />
    <button disabled={busy || pin === ""}>
      {t(locale, busy ? "unlocking" : "unlock")}
    </button>
  </form>
</PageFrame>
