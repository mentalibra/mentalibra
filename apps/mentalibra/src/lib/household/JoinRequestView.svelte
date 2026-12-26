<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import Field from "./Field.svelte";
  import { joinRequest } from "./join-request.svelte.ts";
  import {
    confirmJoin,
    isNumberComplete,
    rejectJoin,
    type DeviceSummary,
    type JoinRequestSummary,
  } from "./pairing.ts";
  import PrivatePinForm from "./PrivatePinForm.svelte";

  type Props = {
    request: JoinRequestSummary;
    onconfirm: (devices: DeviceSummary[], deviceName: string) => void;
    onreject: () => void;
    onfail: (
      reason: "deviceNotSaved" | "deviceNotAllowed" | "tooManyTries",
    ) => void;
  };

  let { request, onconfirm, onreject, onfail }: Props = $props();

  const locale = pickLocale(navigator.language);
  let typedNumber = $state("");
  let triesLeft = $state<number | null>(null);
  let pinNeeded = $state(false);
  let busy = $state(false);

  const question = $derived(
    request.person_name === null
      ? t(locale, "ownDeviceAsks").replace(
          "{device}",
          () => request.device_name,
        )
      : t(locale, "personAsks")
          .replace("{device}", () => request.device_name)
          .replace("{person}", () => request.person_name ?? ""),
  );

  async function confirm() {
    if (busy) return;
    busy = true;
    // Gone as soon as nothing waits any more.
    const deviceName = request.device_name;
    try {
      const outcome = await confirmJoin(request.request_id, typedNumber);
      pinNeeded = outcome.kind === "PrivateAreaLocked";
      if (outcome.kind === "Confirmed") {
        joinRequest.waiting = null;
        onconfirm(outcome.value, deviceName);
      } else if (outcome.kind === "WrongNumber") {
        triesLeft = outcome.value;
        typedNumber = "";
      } else if (outcome.kind === "TooManyTries") {
        joinRequest.waiting = null;
        onfail("tooManyTries");
      } else if (outcome.kind === "Unavailable") {
        joinRequest.waiting = null;
        onfail("deviceNotAllowed");
      }
    } catch {
      joinRequest.waiting = null;
      onfail("deviceNotSaved");
    } finally {
      busy = false;
    }
  }

  async function reject() {
    if (busy) return;
    busy = true;
    await rejectJoin(request.request_id);
    joinRequest.waiting = null;
    onreject();
  }
</script>

<section role="alert">
  <p><strong>{question}</strong></p>
  <p>{t(locale, "confirmOnlyKnown")}</p>
  {#if pinNeeded}
    <p>{t(locale, "pinToShareArea")}</p>
    <PrivatePinForm onopen={confirm} />
  {:else}
    <form
      onsubmit={(event) => {
        event.preventDefault();
        void confirm();
      }}
      novalidate
    >
      <Field
        label={t(locale, "numberOnOtherDevice")}
        problem={triesLeft === null
          ? undefined
          : t(locale, triesLeft === 1 ? "wrongNumberLast" : "wrongNumber")}
        bind:value={typedNumber}
        inputmode="numeric"
        autocomplete="off"
      />
      <p>{t(locale, "readNumberYourself")}</p>
      <button disabled={busy || !isNumberComplete(typedNumber)}>
        {t(locale, "letIn")}
      </button>
    </form>
  {/if}
  <button class="quiet" disabled={busy} onclick={reject}>
    {t(locale, "turnAway")}
  </button>
</section>
