<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { current } from "./current-page.svelte.ts";
  import Field from "./Field.svelte";
  import PageFrame from "./PageFrame.svelte";
  import {
    canPrint,
    createRecoverySheet,
    inGroups,
    shortSheetId,
    verifyTestLine,
    type RecoverySheet,
  } from "./recovery.ts";
  import type { HouseholdSummary } from "./setup.ts";

  let { household }: { household: HouseholdSummary } = $props();

  const locale = pickLocale(navigator.language);
  let sheet = $state<RecoverySheet | null>(null);
  let copied = $state(false);
  let lineNumber = $state(1);
  let digits = $state("");
  let problem = $state<"lineTypo" | "lineMismatch" | null>(null);
  let notSaved = $state(false);
  let busy = $state(false);

  async function create() {
    if (busy) return;
    busy = true;
    try {
      sheet = await createRecoverySheet();
      // Any line, so that nobody copies just the first one.
      lineNumber = 1 + Math.floor(Math.random() * sheet.lines.length);
    } finally {
      busy = false;
    }
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    notSaved = false;
    problem = null;
    try {
      const outcome = await verifyTestLine({ line_number: lineNumber, digits });
      if (outcome.kind === "Verified") {
        current.page = { name: "today", household };
      } else {
        problem = outcome.kind === "Typo" ? "lineTypo" : "lineMismatch";
      }
    } catch {
      notSaved = true;
    } finally {
      busy = false;
    }
  }
</script>

{#if !sheet}
  <PageFrame title={t(locale, "sheetTitle")}>
    <p>{t(locale, "sheetPurpose")}</p>
    <p>{t(locale, "sheetPaper")}</p>
    <button onclick={create} disabled={busy}>{t(locale, "createSheet")}</button>
  </PageFrame>
{:else if !copied}
  <PageFrame title={t(locale, "sheetTitle")}>
    <dl>
      <dt>{t(locale, "sheetHousehold")}</dt>
      <dd>{sheet.household_name}</dd>
      <dt>{t(locale, "sheetNumber")}</dt>
      <dd>{shortSheetId(sheet.sheet_id)}</dd>
      <dt>{t(locale, "sheetCreated")}</dt>
      <dd>
        {new Date(sheet.created_at.unix_millis).toLocaleDateString(locale)}
      </dd>
    </dl>
    <ol>
      {#each sheet.lines as line (line.line_number)}
        <li>{inGroups(line.digits)}</li>
      {/each}
    </ol>
    <p>{t(locale, "sheetKeepSafe")}</p>

    <div class="screen-only">
      <p>{t(locale, "sheetNotSaved")}</p>
      {#if canPrint(navigator.userAgent)}
        <p>{t(locale, "sheetPrintNote")}</p>
        <button class="quiet" onclick={() => window.print()}>
          {t(locale, "printSheet")}
        </button>
      {/if}
      <button onclick={() => (copied = true)}>
        {t(locale, "sheetCopied")}
      </button>
    </div>
  </PageFrame>
{:else}
  <PageFrame title={t(locale, "testLineTitle")}>
    <p>{t(locale, "testLineIntro")}</p>
    <form onsubmit={submit}>
      <Field
        label={`${t(locale, "testLine")} ${lineNumber}`}
        problem={problem ? t(locale, problem) : undefined}
        bind:value={digits}
        inputmode="numeric"
        autocomplete="off"
      />
      {#if notSaved}
        <p role="alert">{t(locale, "sheetNotConfirmed")}</p>
      {/if}
      <button disabled={busy || digits.trim() === ""}>
        {t(locale, "confirmSheet")}
      </button>
      <button type="button" class="quiet" onclick={() => (copied = false)}>
        {t(locale, "showSheetAgain")}
      </button>
    </form>
  </PageFrame>
{/if}

<style>
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.2rem 1rem;
    margin: 1.25rem 0 0;
  }

  dt {
    font-weight: 600;
  }

  dd {
    margin: 0;
  }

  ol {
    margin: 1.25rem 0;
    padding-left: 1.75rem;
    font-family: ui-monospace, Consolas, monospace;
    font-size: 1.15rem;
    line-height: 2;
  }

  @media print {
    .screen-only {
      display: none;
    }
  }
</style>
