<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import PageFrame from "./PageFrame.svelte";
  import {
    finishJoining,
    joinWithCode,
    onJoinAnswer,
    problemAfterJoin,
  } from "./pairing.ts";
  import { privateArea } from "./private-area.svelte.ts";

  const locale = pickLocale(navigator.language);
  let step = $state<"code" | "waiting" | "pin">("code");
  let code = $state("");
  let deviceName = $state("");
  let nameMissing = $state(false);
  let householdName = $state("");
  let pin = $state("");
  let repeatedPin = $state("");
  let pinTooShort = $state(false);
  let pinsDiffer = $state(false);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  $effect(() => {
    const listening = onJoinAnswer((answer) => {
      if (answer.kind === "Approved") {
        householdName = answer.value.household_name;
        step = "pin";
      } else {
        problem = "joinRejected";
        step = "code";
      }
    });
    return () => void listening.then((stop) => stop());
  });

  async function ask(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    problem = null;
    nameMissing = deviceName.trim() === "";
    if (nameMissing) return;
    busy = true;
    // Before the call: the answer may arrive before it returns.
    step = "waiting";
    try {
      problem = problemAfterJoin(await joinWithCode(code, deviceName.trim()));
      if (problem !== null) step = "code";
    } finally {
      busy = false;
    }
  }

  async function finish(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    problem = null;
    pinsDiffer = pin !== repeatedPin;
    if (pinsDiffer) return;
    busy = true;
    try {
      const outcome = await finishJoining(pin);
      pinTooShort = outcome.kind === "Invalid";
      if (outcome.kind === "Finished") {
        // The joined household is open, its private area included.
        privateArea.open = true;
        current.page = { name: "today", household: outcome.value };
      }
    } catch {
      problem = "householdNotSaved";
    } finally {
      busy = false;
    }
  }
</script>

<PageFrame title={t(locale, "joinTitle")}>
  {#if step === "code"}
    <p>{t(locale, "joinIntro")}</p>
    <form onsubmit={ask} novalidate>
      <Field
        label={t(locale, "invitationCode")}
        bind:value={code}
        autocomplete="off"
        autocapitalize="characters"
        spellcheck="false"
      />
      <Field
        label={t(locale, "deviceName")}
        problem={nameMissing ? t(locale, "nameMissing") : undefined}
        bind:value={deviceName}
        autocomplete="off"
      />
      {#if problem}
        <p role="alert">{t(locale, problem)}</p>
      {/if}
      <button disabled={busy || code.trim() === ""}>
        {t(locale, "askToJoin")}
      </button>
      <button
        type="button"
        class="quiet"
        onclick={() => (current.page = { name: "setup" })}
      >
        {t(locale, "back")}
      </button>
    </form>
  {:else if step === "waiting"}
    <p role="status">
      {t(locale, busy ? "searchingInviter" : "waitingForConfirmation")}
    </p>
    {#if !busy}
      <button class="quiet" onclick={() => (step = "code")}>
        {t(locale, "back")}
      </button>
    {/if}
  {:else}
    <p>
      {t(locale, "joinApproved").replace("{household}", () => householdName)}
    </p>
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
  {/if}
</PageFrame>
