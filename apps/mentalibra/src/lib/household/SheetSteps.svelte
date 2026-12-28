<script lang="ts">
  import type { Snippet } from "svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import Field from "./Field.svelte";
  import PageFrame from "./PageFrame.svelte";
  import {
    canPrint,
    inGroups,
    shortSheetId,
    type CodeLine,
    type RecoverySheet,
  } from "./recovery.ts";

  type Texts = Record<
    "title" | "purpose" | "create" | "keepSafe" | "testTitle",
    MessageKey
  >;
  type Props = {
    texts: Texts;
    /** Null if it cannot be drawn right now. */
    create: () => Promise<RecoverySheet | null>;
    /** What is wrong with the line, or null. Rejects if nothing was saved. */
    verify: (line: CodeLine) => Promise<MessageKey | null>;
    /** The sheet is copied and works. */
    onverified: () => void;
    oncancel?: () => void;
    /** Nothing can go on before what is in `children` is done. */
    isBlocked?: boolean;
    children?: Snippet;
  };

  /** A sheet of paper with a code: draw it, copy it, type a line of it. */
  let {
    texts,
    create: draw,
    verify,
    onverified,
    oncancel,
    isBlocked = false,
    children,
  }: Props = $props();

  const locale = pickLocale(navigator.language);
  let sheet = $state<RecoverySheet | null>(null);
  let copied = $state(false);
  let lineNumber = $state(1);
  let digits = $state("");
  let problem = $state<MessageKey | null>(null);
  let notSaved = $state(false);
  let busy = $state(false);

  async function create() {
    if (busy) return;
    busy = true;
    try {
      sheet = await draw();
      if (!sheet) return;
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
      problem = await verify({ line_number: lineNumber, digits });
      if (!problem) onverified();
    } catch {
      notSaved = true;
    } finally {
      busy = false;
    }
  }
</script>

{#if !sheet}
  <PageFrame title={t(locale, texts.title)}>
    <p>{t(locale, texts.purpose)}</p>
    <p>{t(locale, "sheetPaper")}</p>
    {@render children?.()}
    <button onclick={create} disabled={busy || isBlocked}>
      {t(locale, texts.create)}
    </button>
    {#if oncancel}
      <button class="quiet" onclick={oncancel}>{t(locale, "back")}</button>
    {/if}
  </PageFrame>
{:else if !copied}
  <PageFrame title={t(locale, texts.title)}>
    <dl>
      {#if sheet.person_name !== null}
        <dt>{t(locale, "sheetPerson")}</dt>
        <dd>{sheet.person_name}</dd>
      {/if}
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
    <p>{t(locale, texts.keepSafe)}</p>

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
  <PageFrame title={t(locale, texts.testTitle)}>
    <p>{t(locale, "testLineIntro")}</p>
    {@render children?.()}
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
      <button disabled={busy || isBlocked || digits.trim() === ""}>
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
