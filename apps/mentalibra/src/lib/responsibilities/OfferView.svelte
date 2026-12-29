<script lang="ts">
  import { pickLocale } from "#lib/i18n.ts";
  import OfferPanel from "#lib/offers/OfferPanel.svelte";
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

  const locale = pickLocale(navigator.language);

  const isSaved = (outcome: ChangeResponsibilityOutcome) =>
    outcome.kind === "Saved";
</script>

<OfferPanel
  title={hasTitle ? row.title : undefined}
  text={offerText(locale, offer)}
  kind={offer.kind}
  note={offer.note}
  refusal={offer.refusal}
  onanswer={(isAccepted, note) =>
    answerOffer(row.responsibility_id, offer, isAccepted, note).then(isSaved)}
  onwithdraw={() => withdrawOffer(row.responsibility_id, offer).then(isSaved)}
  notSaved="responsibilityNotSaved"
  {onchanged}
/>
