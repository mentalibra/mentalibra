<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import FinishJoinForm from "./FinishJoinForm.svelte";
  import PageFrame from "./PageFrame.svelte";
  import {
    agreeToOffer,
    joinWithCode,
    offerText,
    onJoinAnswer,
    problemAfterJoin,
    type ApprovedJoin,
    type JoiningAs,
  } from "./pairing.ts";

  const locale = pickLocale(navigator.language);
  let step = $state<"code" | "searching" | "offer" | "waiting" | "pin">("code");
  let code = $state("");
  let deviceName = $state("");
  let nameMissing = $state(false);
  let joiningAs = $state<JoiningAs>("NewPerson");
  let approved = $state<ApprovedJoin | null>(null);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  $effect(() => {
    const listening = onJoinAnswer((answer) => {
      if (answer.kind === "Approved") {
        approved = answer.value;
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
    step = "searching";
    try {
      const outcome = await joinWithCode(code, deviceName.trim());
      problem = problemAfterJoin(outcome);
      if (outcome.kind === "Offered") {
        joiningAs = outcome.value;
        step = "offer";
      } else {
        step = "code";
      }
    } finally {
      busy = false;
    }
  }

  async function agree() {
    if (busy) return;
    busy = true;
    // Before the call: the answer may arrive before it returns.
    step = "waiting";
    try {
      problem = problemAfterJoin(await agreeToOffer());
      if (problem !== null) step = "code";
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
        {t(locale, "findInviter")}
      </button>
      <button
        type="button"
        class="quiet"
        onclick={() => (current.page = { name: "setup" })}
      >
        {t(locale, "back")}
      </button>
    </form>
  {:else if step === "searching"}
    <p role="status">{t(locale, "searchingInviter")}</p>
  {:else if step === "offer"}
    <p role="status">{t(locale, offerText(joiningAs))}</p>
    <p>{t(locale, "agreeOnlyIfExpected")}</p>
    <button disabled={busy} onclick={agree}>{t(locale, "askToJoin")}</button>
    <button class="quiet" disabled={busy} onclick={() => (step = "code")}>
      {t(locale, "back")}
    </button>
  {:else if step === "waiting"}
    <p role="status">{t(locale, "waitingForConfirmation")}</p>
    {#if !busy}
      <button class="quiet" onclick={() => (step = "code")}>
        {t(locale, "back")}
      </button>
    {/if}
  {:else if approved}
    <FinishJoinForm
      {approved}
      onOutdated={() => {
        approved = null;
        problem = "joinOutdated";
        step = "code";
      }}
    />
  {/if}
</PageFrame>
