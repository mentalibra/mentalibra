<script lang="ts">
  import PageFrame from "#lib/household/PageFrame.svelte";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import {
    backupProblemKey,
    backUpNow,
    canBackUp,
    chooseBackupFolder,
    closeBackup,
    privateText,
    recoveredText,
    savedTexts,
    showBackupStatus,
    type BackupPreview,
    type BackupProblem,
    type BackupStatus,
  } from "./backup.ts";
  import BackupPreviewView from "./BackupPreviewView.svelte";
  import OpenBackupForm from "./OpenBackupForm.svelte";
  import PersonalSheetPage from "./PersonalSheetPage.svelte";
  import RecoverPrivateForm from "./RecoverPrivateForm.svelte";

  type Props = { household: HouseholdSummary; onnewsheet: () => void };

  let { household, onnewsheet }: Props = $props();

  const locale = pickLocale(navigator.language);
  const hasFolders = canBackUp(navigator.userAgent);
  let status = $state<BackupStatus | null>(null);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);
  let step = $state<
    "status" | "check" | "checked" | "personalSheet" | "recover"
  >("status");
  let recoveredCount = $state<number | null>(null);
  let preview = $state.raw<BackupPreview | null>(null);

  async function load() {
    try {
      status = await showBackupStatus();
      problem = status.problem && backupProblemKey(status.problem);
    } catch {
      problem = "backupNotShown";
    }
  }

  type Outcome =
    | { kind: "Chosen" | "Saved"; value: BackupStatus }
    | { kind: "Failed"; value: BackupProblem }
    | { kind: "Cancelled" };

  async function save(saving: () => Promise<Outcome>) {
    if (busy) return;
    busy = true;
    try {
      const outcome = await saving();
      // A folder can be chosen although the first backup failed.
      if (outcome.kind !== "Cancelled") await load();
      if (outcome.kind === "Failed") problem = backupProblemKey(outcome.value);
    } catch {
      problem = "backupFolderNotSaved";
    } finally {
      busy = false;
    }
  }

  function showPreview(opened: BackupPreview) {
    preview = opened;
    step = "checked";
    void closeBackup();
  }

  function showRecovered(count: number) {
    recoveredCount = count;
    step = "status";
    void load();
  }

  /** Otherwise the private area would only be in the next backup. */
  async function backUpPrivateArea() {
    step = "status";
    await load();
    if (hasFolders && status?.folder_name && status.has_usable_sheet) {
      await save(backUpNow);
    }
  }

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    void load();
  });
</script>

{#if step === "personalSheet"}
  <PersonalSheetPage
    onverified={backUpPrivateArea}
    oncancel={() => (step = "status")}
  />
{:else}
  <PageFrame title={t(locale, "backupTitle")}>
    {#if step === "check"}
      <p>{t(locale, "backupCheckIntro")}</p>
      <OpenBackupForm
        onopened={showPreview}
        oncancel={() => (step = "status")}
      />
    {:else if step === "recover"}
      <RecoverPrivateForm
        onrecovered={showRecovered}
        oncancel={() => (step = "status")}
      />
    {:else if step === "checked" && preview}
      <p role="status">{t(locale, "backupCheckPassed")}</p>
      <BackupPreviewView {preview} />
      <button onclick={() => (step = "status")}>{t(locale, "back")}</button>
    {:else}
      {#if recoveredCount !== null}
        <p role="status">
          {recoveredText(locale, recoveredCount)}
          {#if status && !status.personal_sheet_id}
            {t(locale, "recoveredNewSheet")}
          {/if}
        </p>
      {/if}
      <p>{t(locale, "backupPurpose")}</p>
      {#if status}
        {#each savedTexts(locale, status) as text (text)}
          <p>{text}</p>
        {/each}
        {#if status.folder_name}
          <p>{t(locale, "backupFolder")} {status.folder_name}</p>
        {/if}
        {#if problem}
          <p role="alert">{t(locale, problem)}</p>
        {/if}
        {#if !hasFolders}
          <p>{t(locale, "backupNotHere")}</p>
        {:else if !status.has_usable_sheet}
          <p>{t(locale, "backupNeedsSheet")}</p>
        {:else if status.folder_name}
          <button disabled={busy} onclick={() => save(backUpNow)}>
            {t(locale, busy ? "backingUp" : "backUpNow")}
          </button>
          <button
            class="quiet"
            disabled={busy}
            onclick={() => save(chooseBackupFolder)}
          >
            {t(locale, "backupOtherFolder")}
          </button>
        {:else}
          <p>{t(locale, "backupFolderAdvice")}</p>
          <button disabled={busy} onclick={() => save(chooseBackupFolder)}>
            {t(locale, "backupChooseFolder")}
          </button>
        {/if}
        {#if !status.has_usable_sheet}
          <button onclick={onnewsheet}>{t(locale, "newSheet")}</button>
        {/if}
        <button class="quiet" onclick={() => (step = "check")}>
          {t(locale, "backupCheck")}
        </button>
        <h2>{t(locale, "privateTitle")}</h2>
        <p>{privateText(locale, status)}</p>
        {#if !status.personal_sheet_id}
          <p>{t(locale, "personalSheetElsewhere")}</p>
        {/if}
        <button class="quiet" onclick={() => (step = "personalSheet")}>
          {t(
            locale,
            status.personal_sheet_id
              ? "newPersonalSheet"
              : "createPersonalSheet",
          )}
        </button>
        <button
          class="quiet"
          onclick={() => {
            recoveredCount = null;
            step = "recover";
          }}
        >
          {t(locale, "recoverPrivate")}
        </button>
      {:else if problem}
        <p role="alert">{t(locale, problem)}</p>
        <button onclick={load}>{t(locale, "tryAgain")}</button>
      {/if}
      <h2>{t(locale, "backupGoodToKnow")}</h2>
      <ul>
        <li>{t(locale, "backupNotIncluded")}</li>
        <li>{t(locale, "backupSecondSheet")}</li>
        <li>{t(locale, "backupOldSheet")}</li>
        <li>{t(locale, "backupOldPersonalSheet")}</li>
        <li>{t(locale, "backupLostDevices")}</li>
      </ul>
    {/if}
  </PageFrame>
{/if}

<style>
  h2 {
    margin: 2rem 0 0;
    font-size: 1.1rem;
  }

  ul {
    margin: 0.5rem 0 0;
    padding-inline-start: 1.25rem;
  }

  li {
    margin-top: 0.4rem;
  }
</style>
