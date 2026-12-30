<script lang="ts">
  import { SHEET_LINES } from "#lib/household/recovery.ts";
  import SheetLinesFields from "#lib/household/SheetLinesFields.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { openPrivatePart, problemAfterPrivatePart } from "./backup.ts";

  type Props = {
    memberId: string;
    intro?: MessageKey;
    onopened: () => void;
  };

  /** Brings back the private area of the person who goes on. */
  let { memberId, intro = "privatePartIntro", onopened }: Props = $props();

  const locale = pickLocale(navigator.language);
  let lines = $state(Array.from({ length: SHEET_LINES }, () => ""));
  let typos = $state<number[]>([]);
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  async function open(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    try {
      const outcome = await openPrivatePart(memberId, lines);
      typos = outcome.kind === "Typos" ? outcome.value : [];
      problem = problemAfterPrivatePart(outcome);
      if (outcome.kind === "Opened") onopened();
    } catch {
      problem = "backupNotRead";
    } finally {
      busy = false;
    }
  }
</script>

<form onsubmit={open} novalidate>
  <h2>{t(locale, "privatePartTitle")}</h2>
  <p>{t(locale, intro)}</p>
  <SheetLinesFields bind:lines {typos} />
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  <button class="quiet" disabled={busy}>{t(locale, "privatePartOpen")}</button>
</form>

<style>
  h2 {
    margin: 2rem 0 0;
    font-size: 1.1rem;
  }
</style>
