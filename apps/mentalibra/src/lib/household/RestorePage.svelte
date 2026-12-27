<script lang="ts">
  import RestoreBackupForm from "#lib/backup/RestoreBackupForm.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import FinishJoinForm from "./FinishJoinForm.svelte";
  import PageFrame from "./PageFrame.svelte";
  import {
    findAnswer,
    onJoinAnswer,
    type ApprovedJoin,
    type JoinAnswer,
  } from "./pairing.ts";
  import {
    cancelRestoring,
    problemAfterRestore,
    restoreFamilyArea,
    SHEET_LINES,
  } from "./recovery.ts";
  import SheetLinesFields from "./SheetLinesFields.svelte";

  const locale = pickLocale(navigator.language);
  let step = $state<"question" | "backup" | "lines" | "waiting" | "pin">(
    "question",
  );
  let lines = $state(Array.from({ length: SHEET_LINES }, () => ""));
  let typos = $state<number[]>([]);
  let personName = $state("");
  let deviceName = $state("");
  let personMissing = $state(false);
  let deviceMissing = $state(false);
  let approved = $state<ApprovedJoin | null>(null);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);
  let attemptId: string | null = null;
  let answers: JoinAnswer[] = [];

  function showAnswer() {
    if (attemptId === null || step !== "waiting") return;
    const answer = findAnswer(answers, attemptId);
    if (answer?.kind === "Approved") {
      approved = answer.value;
      step = "pin";
    } else if (answer) {
      problem =
        answer.kind === "NotReachable"
          ? "householdNotReachable"
          : "joinRejected";
      step = "lines";
    }
  }

  $effect(() => {
    const listening = onJoinAnswer((answer) => {
      answers.push(answer);
      showAnswer();
    });
    return () => void listening.then((stop) => stop());
  });

  async function restore(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    problem = null;
    personMissing = personName.trim() === "";
    deviceMissing = deviceName.trim() === "";
    if (personMissing || deviceMissing) return;
    busy = true;
    attemptId = null;
    answers = [];
    step = "waiting";
    try {
      const outcome = await restoreFamilyArea(
        lines,
        personName.trim(),
        deviceName.trim(),
      );
      typos = outcome.kind === "Typos" ? outcome.value : [];
      problem = problemAfterRestore(outcome);
      if (outcome.kind === "Waiting") {
        attemptId = outcome.value;
        showAnswer();
      } else {
        step = "lines";
      }
    } finally {
      busy = false;
    }
  }

  async function stop() {
    await cancelRestoring();
    step = "lines";
  }
</script>

<PageFrame title={t(locale, "restoreTitle")}>
  {#if step === "question"}
    <p>{t(locale, "restoreQuestion")}</p>
    <button onclick={() => (step = "lines")}>
      {t(locale, "restoreFromDevice")}
    </button>
    <button onclick={() => (step = "backup")}>
      {t(locale, "restoreFromBackup")}
    </button>
    <button class="quiet" onclick={() => (current.page = { name: "setup" })}>
      {t(locale, "back")}
    </button>
  {:else if step === "backup"}
    <RestoreBackupForm oncancel={() => (step = "question")} />
  {:else if step === "lines"}
    <p>{t(locale, "restoreIntro")}</p>
    <p><strong>{t(locale, "newestSheet")}</strong></p>
    <form onsubmit={restore} novalidate>
      <SheetLinesFields bind:lines {typos} />
      <Field
        label={t(locale, "memberName")}
        problem={personMissing ? t(locale, "nameMissing") : undefined}
        bind:value={personName}
        autocomplete="off"
      />
      <Field
        label={t(locale, "deviceName")}
        problem={deviceMissing ? t(locale, "nameMissing") : undefined}
        bind:value={deviceName}
        autocomplete="off"
      />
      {#if problem}
        <p role="alert">{t(locale, problem)}</p>
      {/if}
      <button disabled={busy}>{t(locale, "restore")}</button>
      <button type="button" class="quiet" onclick={() => (step = "question")}>
        {t(locale, "back")}
      </button>
    </form>
  {:else if step === "waiting"}
    <p role="status">{t(locale, "waitingForHousehold")}</p>
    <button class="quiet" disabled={busy} onclick={stop}>
      {t(locale, "back")}
    </button>
  {:else if approved}
    <FinishJoinForm
      {approved}
      onOutdated={() => {
        approved = null;
        problem = "joinOutdated";
        step = "lines";
      }}
    />
  {/if}
</PageFrame>
