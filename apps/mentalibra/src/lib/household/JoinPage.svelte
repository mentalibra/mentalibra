<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import FinishJoinForm from "./FinishJoinForm.svelte";
  import PageFrame from "./PageFrame.svelte";
  import {
    acceptJoinApproval,
    agreeToOffer,
    cancelJoining,
    findAnswer,
    groupDigits,
    joinWithCode,
    offerText,
    onJoinAnswer,
    problemAfterJoin,
    type ApprovedJoin,
    type JoinAnswer,
    type JoiningAs,
  } from "./pairing.ts";

  const locale = pickLocale(navigator.language);
  let step = $state<
    "code" | "searching" | "offer" | "waiting" | "question" | "pin"
  >("code");
  let number = $state<string | null>(null);
  let attemptId: string | null = null;
  let answers: JoinAnswer[] = [];
  let code = $state("");
  let deviceName = $state("");
  let nameMissing = $state(false);
  let joiningAs = $state<JoiningAs>("NewPerson");
  let approved = $state<ApprovedJoin | null>(null);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  $effect(() => {
    const listening = onJoinAnswer((answer) => {
      answers.push(answer);
      showAnswer();
    });
    return () => void listening.then((stop) => stop());
  });

  /** Never before the number was there to compare. */
  function showAnswer() {
    if (attemptId === null || step !== "waiting") return;
    const answer = findAnswer(answers, attemptId);
    if (answer?.kind === "Approved") {
      approved = answer.value;
      step = "question";
    } else if (answer) {
      startOver("joinRejected");
    }
  }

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
    number = null;
    approved = null;
    attemptId = null;
    answers = [];
    step = "waiting";
    try {
      const outcome = await agreeToOffer();
      problem = problemAfterJoin(outcome);
      if (outcome.kind === "Number") {
        number = outcome.value.digits;
        attemptId = outcome.value.approval_id;
        showAnswer();
      } else {
        step = "code";
      }
    } finally {
      busy = false;
    }
  }

  async function accept() {
    if (busy || approved === null) return;
    busy = true;
    try {
      const outcome = await acceptJoinApproval(approved.approval_id);
      if (outcome.kind === "Accepted") step = "pin";
      else startOver("joinOutdated");
    } finally {
      busy = false;
    }
  }

  async function cancel(reason: MessageKey | null) {
    if (busy) return;
    busy = true;
    try {
      await cancelJoining();
      startOver(reason);
    } finally {
      busy = false;
    }
  }

  function startOver(reason: MessageKey | null) {
    approved = null;
    number = null;
    attemptId = null;
    problem = reason;
    step = "code";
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
    <button class="quiet" disabled={busy} onclick={() => cancel(null)}>
      {t(locale, "back")}
    </button>
  {:else if step === "waiting"}
    {#if number === null}
      <p role="status">{t(locale, "askingInviter")}</p>
    {:else}
      <p id="number-hint">{t(locale, "typeNumberThere")}</p>
      <output class="number" aria-describedby="number-hint">
        {groupDigits(number)}
      </output>
      <p>{t(locale, "waitingForConfirmation")}</p>
      <button class="quiet" disabled={busy} onclick={() => cancel(null)}>
        {t(locale, "back")}
      </button>
    {/if}
  {:else if step === "question" && approved && number}
    <p role="status">
      {t(locale, "joiningHousehold")
        .replace("{household}", () => approved!.household.household_name)
        .replace("{people}", () => approved!.household.member_names.join(", "))}
    </p>
    <p>
      <strong>
        {t(locale, "doesOtherDeviceConfirm")
          .replace("{number}", () => groupDigits(number!))
          .replace("{device}", () => deviceName.trim())}
      </strong>
    </p>
    <button disabled={busy} onclick={accept}>
      {t(locale, "otherDeviceConfirms")}
    </button>
    <button
      class="quiet"
      disabled={busy}
      onclick={() => cancel("joinDeclined")}
    >
      {t(locale, "otherDeviceDoesNot")}
    </button>
  {:else if approved}
    <FinishJoinForm {approved} onOutdated={() => startOver("joinOutdated")} />
  {/if}
</PageFrame>

<style>
  .number {
    display: block;
    margin: 1rem 0;
    font-size: 2.6rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
</style>
