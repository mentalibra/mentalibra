<script lang="ts">
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { MAX_NOTE_CHARS, type OfferKind } from "./offers.ts";

  type Props = {
    title?: string;
    text: string;
    kind: OfferKind;
    note: string;
    /** What they said to it. Null while it waits. */
    refusal: string | null;
    /** Both reject if nothing could be saved. */
    onanswer: (isAccepted: boolean, note: string) => Promise<boolean>;
    onwithdraw: () => Promise<boolean>;
    /** What to say if it could not be saved. */
    notSaved: MessageKey;
    onchanged: () => void;
  };

  let {
    title,
    text,
    kind,
    note,
    refusal,
    onanswer,
    onwithdraw,
    notSaved,
    onchanged,
  }: Props = $props();

  const locale = pickLocale(navigator.language);
  /** Somebody would rather not and can say why. */
  let declining = $state(false);
  let reply = $state("");
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  async function change(changing: Promise<boolean>) {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      if (!(await changing)) problem = "offerOutdated";
      onchanged();
    } catch {
      problem = notSaved;
    } finally {
      busy = false;
    }
  }

  function decline(event: SubmitEvent) {
    event.preventDefault();
    void change(onanswer(false, reply));
  }
</script>

<div class="offer">
  {#if title}
    <strong>{title}</strong>
  {/if}
  <p>{text}</p>
  {#if refusal || (refusal === null && note)}
    <blockquote>{refusal ?? note}</blockquote>
  {/if}
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  {#if kind === "WaitingForOther"}
    <button class="quiet" disabled={busy} onclick={() => change(onwithdraw())}>
      {t(locale, refusal === null ? "offerWithdraw" : "offerRead")}
    </button>
  {:else if declining}
    <form onsubmit={decline}>
      <Field
        label={t(locale, "offerDeclineNote")}
        bind:value={reply}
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
      <button disabled={busy} onclick={() => change(onanswer(true, ""))}>
        {t(locale, kind === "OfferedToMe" ? "offerAccept" : "offerAgree")}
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
