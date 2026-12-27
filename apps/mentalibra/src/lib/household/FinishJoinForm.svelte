<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { pageAfterSetup } from "#lib/settings/wake.ts";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import { finishJoining, type ApprovedJoin } from "./pairing.ts";
  import { privateArea } from "./private-area.svelte.ts";

  /**
   * The last step of joining: this device gets its own app PIN. If the
   * approval shown is outdated, `onOutdated` leads back to the start.
   */
  let {
    approved,
    onOutdated,
  }: { approved: ApprovedJoin; onOutdated: () => void } = $props();
  const household = $derived(approved.household);

  const locale = pickLocale(navigator.language);
  let pin = $state("");
  let repeatedPin = $state("");
  let pinTooShort = $state(false);
  let pinsDiffer = $state(false);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  async function finish(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    problem = null;
    pinsDiffer = pin !== repeatedPin;
    if (pinsDiffer) return;
    busy = true;
    try {
      const outcome = await finishJoining(pin, approved.approval_id);
      pinTooShort = outcome.kind === "Invalid";
      if (outcome.kind === "Outdated") onOutdated();
      if (outcome.kind === "Finished") {
        // The joined household is open, its private area included.
        privateArea.open = true;
        current.page = await pageAfterSetup(outcome.value);
      }
    } catch {
      problem = "householdNotSaved";
    } finally {
      busy = false;
    }
  }
</script>

<p>
  {t(locale, "joinApproved").replace(
    "{household}",
    () => household.household_name,
  )}
</p>
<p>{t(locale, "joinedPeople")} {household.member_names.join(", ")}</p>
<form onsubmit={finish} novalidate>
  <Field
    label={t(locale, "newPin")}
    problem={pinTooShort ? t(locale, "pinTooShort") : undefined}
    bind:value={pin}
    type="password"
    inputmode="numeric"
    autocomplete="off"
  />
  <Field
    label={t(locale, "repeatPin")}
    problem={pinsDiffer ? t(locale, "pinsDiffer") : undefined}
    bind:value={repeatedPin}
    type="password"
    inputmode="numeric"
    autocomplete="off"
  />
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  <button disabled={busy}>
    {t(locale, busy ? "finishingJoin" : "finishJoin")}
  </button>
</form>
