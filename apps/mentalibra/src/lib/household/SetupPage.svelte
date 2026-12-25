<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import PageFrame from "./PageFrame.svelte";
  import SpikeLinks from "./SpikeLinks.svelte";
  import { privateArea } from "./private-area.svelte.ts";
  import {
    createHousehold,
    pageAfterCreate,
    type InputProblem,
  } from "./setup.ts";

  const locale = pickLocale(navigator.language);
  let draft = $state({ household_name: "", member_name: "", device_name: "" });
  let pin = $state("");
  let repeatedPin = $state("");
  let problems = $state<InputProblem[]>([]);
  let pinsDiffer = $state(false);
  let notSaved = $state(false);
  let busy = $state(false);

  const missing = (problem: InputProblem) =>
    problems.includes(problem) ? t(locale, "nameMissing") : undefined;

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    notSaved = false;
    // A mistyped PIN would lock the household for good.
    pinsDiffer = pin !== repeatedPin;
    if (pinsDiffer) return;
    busy = true;
    try {
      const outcome = await createHousehold(draft, pin);
      problems = outcome.kind === "Invalid" ? outcome.value : [];
      // The new household is open, its private area included.
      privateArea.open = outcome.kind === "Created";
      current.page = pageAfterCreate(outcome) ?? current.page;
    } catch {
      notSaved = true;
    } finally {
      busy = false;
    }
  }
</script>

<PageFrame title={t(locale, "setupTitle")}>
  <p>{t(locale, "setupIntro")}</p>

  <form onsubmit={submit} novalidate>
    <Field
      label={t(locale, "householdName")}
      problem={missing("HouseholdNameMissing")}
      bind:value={draft.household_name}
      autocomplete="off"
    />
    <Field
      label={t(locale, "memberName")}
      problem={missing("MemberNameMissing")}
      bind:value={draft.member_name}
      autocomplete="off"
    />
    <Field
      label={t(locale, "deviceName")}
      problem={missing("DeviceNameMissing")}
      bind:value={draft.device_name}
      autocomplete="off"
    />
    <Field
      label={t(locale, "newPin")}
      problem={problems.includes("PinTooShort")
        ? t(locale, "pinTooShort")
        : undefined}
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

    {#if notSaved}
      <p role="alert">{t(locale, "householdNotSaved")}</p>
    {/if}
    <button disabled={busy}>
      {t(locale, busy ? "creatingHousehold" : "createHousehold")}
    </button>
  </form>

  <p class="other">{t(locale, "joinInstead")}</p>
  <button
    class="quiet"
    disabled={busy}
    onclick={() => (current.page = { name: "join" })}
  >
    {t(locale, "joinTitle")}
  </button>
  <button
    class="quiet"
    disabled={busy}
    onclick={() => (current.page = { name: "restore" })}
  >
    {t(locale, "restoreTitle")}
  </button>

  <SpikeLinks />
</PageFrame>

<style>
  .other {
    margin-top: 2.5rem;
  }
</style>
