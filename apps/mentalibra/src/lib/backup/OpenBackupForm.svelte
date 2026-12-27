<script lang="ts">
  import { SHEET_LINES } from "#lib/household/recovery.ts";
  import SheetLinesFields from "#lib/household/SheetLinesFields.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import {
    MAX_BACKUP_BYTES,
    openBackup,
    problemAfterOpen,
    type BackupPreview,
  } from "./backup.ts";

  type Props = {
    onopened: (preview: BackupPreview) => void;
    oncancel: () => void;
  };

  let { onopened, oncancel }: Props = $props();

  const locale = pickLocale(navigator.language);
  const id = $props.id();
  let files = $state<FileList | null>(null);
  let lines = $state(Array.from({ length: SHEET_LINES }, () => ""));
  let typos = $state<number[]>([]);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  async function open(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    const file = files?.[0];
    problem = null;
    typos = [];
    if (!file) {
      problem = "backupFileMissing";
      return;
    }
    if (file.size > MAX_BACKUP_BYTES) {
      problem = "backupNoBackup";
      return;
    }
    busy = true;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const outcome = await openBackup(bytes, lines);
      typos = outcome.kind === "Typos" ? outcome.value : [];
      problem = problemAfterOpen(outcome);
      if (outcome.kind === "Opened") onopened(outcome.value);
    } catch {
      problem = "backupNotRead";
    } finally {
      busy = false;
    }
  }
</script>

<form onsubmit={open} novalidate>
  <label for={id}>{t(locale, "backupFile")}</label>
  <input {id} type="file" bind:files />
  <p>{t(locale, "backupSheetLines")}</p>
  <SheetLinesFields bind:lines {typos} />
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  <button disabled={busy}>{t(locale, "backupOpen")}</button>
  <button type="button" class="quiet" disabled={busy} onclick={oncancel}>
    {t(locale, "back")}
  </button>
</form>

<style>
  label {
    display: block;
    margin: 1.25rem 0 0.4rem;
    font-weight: 600;
  }

  input {
    max-width: 100%;
    font: inherit;
  }
</style>
