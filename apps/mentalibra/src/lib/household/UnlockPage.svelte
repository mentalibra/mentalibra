<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import UpdateNotice from "#lib/updates/UpdateNotice.svelte";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import PageFrame from "./PageFrame.svelte";
  import SpikeLinks from "./SpikeLinks.svelte";
  import { privateArea } from "./private-area.svelte.ts";
  import { pageAfterUnlock, unlockApp } from "./setup.ts";

  const locale = pickLocale(navigator.language);
  let pin = $state("");
  let problem = $state<string | undefined>();
  let busy = $state(false);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    problem = undefined;
    try {
      const outcome = await unlockApp(pin);
      pin = "";
      if (outcome.kind === "WrongPin") problem = t(locale, "wrongPin");
      if (outcome.kind === "Wait") {
        problem = t(locale, "waitSeconds").replace(
          "{seconds}",
          String(outcome.value),
        );
      }
      // The app PIN opens the private area too.
      if (outcome.kind === "Ready" || outcome.kind === "SheetMissing") {
        privateArea.open = true;
      }
      current.page = pageAfterUnlock(outcome) ?? current.page;
    } catch {
      problem = t(locale, "attemptNotSaved");
    } finally {
      busy = false;
    }
  }
</script>

<PageFrame title={t(locale, "unlockTitle")}>
  <form onsubmit={submit}>
    <Field
      label={t(locale, "pin")}
      {problem}
      bind:value={pin}
      type="password"
      inputmode="numeric"
      autocomplete="off"
    />
    <button disabled={busy || pin === ""}>
      {t(locale, busy ? "unlocking" : "unlock")}
    </button>
  </form>
  <UpdateNotice />
  <SpikeLinks />
</PageFrame>
