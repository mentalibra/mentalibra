<script lang="ts">
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import {
    answerOffer,
    offerText,
    withdrawOffer,
    type ChangeResponsibilityOutcome,
    type OfferSummary,
    type ResponsibilityRow,
  } from "./responsibilities.ts";

  type Props = {
    row: ResponsibilityRow;
    offer: OfferSummary;
    /** Where the page does not name it anyway. */
    hasTitle?: boolean;
    onchanged: () => void;
  };

  let { row, offer, hasTitle = false, onchanged }: Props = $props();

  const MAX_NOTE_CHARS = 500;

  const locale = pickLocale(navigator.language);
  /** Somebody would rather not and can say why. */
  let declining = $state(false);
  let note = $state("");
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  const isMine = $derived(offer.kind === "WaitingForOther");

  async function change(changing: Promise<ChangeResponsibilityOutcome>) {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      const outcome = await changing;
      if (outcome.kind !== "Saved") problem = "offerOutdated";
      onchanged();
    } catch {
      problem = "responsibilityNotSaved";
    } finally {
      busy = false;
    }
  }

  const answer = (isAccepted: boolean) =>
    change(answerOffer(row.responsibility_id, offer, isAccepted, note));

  function decline(event: SubmitEvent) {
    event.preventDefault();
    void answer(false);
  }
</script>

<div class="offer">
  {#if hasTitle}
    <strong>{row.title}</strong>
  {/if}
  <p>{offerText(locale, offer)}</p>
  {#if offer.refusal || (offer.refusal === null && offer.note)}
    <blockquote>{offer.refusal ?? offer.note}</blockquote>
  {/if}
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  {#if isMine}
    <button
      class="quiet"
      disabled={busy}
      onclick={() => change(withdrawOffer(row.responsibility_id, offer))}
    >
      {t(locale, offer.refusal === null ? "offerWithdraw" : "offerRead")}
    </button>
  {:else if declining}
    <form onsubmit={decline}>
      <Field
        label={t(locale, "offerDeclineNote")}
        bind:value={note}
        maxlength={MAX_NOTE_CHARS}
        autocomplete="off"
      />
      <button disabled={busy}>{t(locale, "offerDecline")}</button>
      <button type="button" class="quiet" onclick={() => (declining = false)}>
        {t(locale, "cancel")}
      </button>
    </form>
  {:else}
    <div class="answers">
      <button disabled={busy} onclick={() => answer(true)}>
        {t(locale, offer.kind === "OfferedToMe" ? "offerAccept" : "offerAgree")}
      </button>
      <button class="quiet" disabled={busy} onclick={() => (declining = true)}>
        {t(locale, "offerDecline")}
      </button>
    </div>
  {/if}
</div>

<style>
  .offer {
    margin: 0.75rem 0;
    padding: 0.25rem 0 0.25rem 0.75rem;
    border-left: 3px solid var(--accent);
    overflow-wrap: anywhere;
  }

  p {
    margin: 0.25rem 0;
  }

  blockquote {
    margin: 0.25rem 0;
    font-style: italic;
  }

  button {
    margin: 0.5rem 0.5rem 0.25rem 0;
  }

  .answers {
    display: flex;
    flex-wrap: wrap;
    gap: 0 0.5rem;
  }

  .answers button {
    margin-right: 0;
    margin-left: 0;
  }
</style>
