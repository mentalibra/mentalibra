<script lang="ts">
  import { pickLocale } from "#lib/i18n.ts";
  import OfferPanel from "#lib/offers/OfferPanel.svelte";
  import {
    answerTaskOffer,
    taskOfferText,
    withdrawTaskOffer,
    type ChangeTaskOutcome,
    type TaskOffer,
    type TaskRow,
  } from "./tasks.ts";

  type Props = { row: TaskRow; offer: TaskOffer; onchanged: () => void };

  let { row, offer, onchanged }: Props = $props();

  const locale = pickLocale(navigator.language);

  const isSaved = (outcome: ChangeTaskOutcome) => outcome === "Saved";
</script>

<OfferPanel
  text={taskOfferText(locale, row, offer)}
  kind={offer.kind}
  note={offer.note}
  refusal={offer.refusal}
  onanswer={(isAccepted, note) =>
    answerTaskOffer(row, offer, isAccepted, note).then(isSaved)}
  onwithdraw={() => withdrawTaskOffer(row, offer).then(isSaved)}
  notSaved="taskNotSaved"
  {onchanged}
/>
