<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import {
    decideRemovals,
    describeDevice,
    givenAnswers,
    isAnswered,
    type DisputedRemoval,
  } from "./disputes.ts";

  let {
    removals,
    ondecided,
  }: {
    removals: DisputedRemoval[];
    ondecided: (removals: DisputedRemoval[]) => void;
  } = $props();

  const locale = pickLocale(navigator.language);
  const id = $props.id();
  // svelte-ignore state_referenced_locally
  let answers = $state(givenAnswers(removals));
  let busy = $state(false);
  let hasFailed = $state(false);

  async function decide() {
    if (busy) return;
    busy = true;
    hasFailed = false;
    try {
      ondecided(await decideRemovals(removals, answers));
    } catch {
      hasFailed = true;
    } finally {
      busy = false;
    }
  }
</script>

<form
  onsubmit={(event) => {
    event.preventDefault();
    void decide();
  }}
>
  {#each removals as removal (removal.entry_id)}
    <fieldset disabled={busy}>
      <legend>
        <strong>{describeDevice(locale, removal.removed_by)}</strong>
        {t(locale, "hasRemoved")}
      </legend>
      <ul>
        {#each removal.removed_devices as device (device.device_id)}
          <li>{describeDevice(locale, device)}</li>
        {/each}
      </ul>
      {#each [true, false] as counts (counts)}
        <label>
          <input
            type="radio"
            name="{id}-{removal.entry_id}"
            value={counts}
            bind:group={answers[removal.entry_id]}
          />
          {t(locale, counts ? "removalCounts" : "removalDoesNotCount")}
        </label>
      {/each}
    </fieldset>
  {/each}
  {#if hasFailed}
    <p role="alert">{t(locale, "answerNotSaved")}</p>
  {/if}
  <button disabled={busy || !isAnswered(removals, answers)}>
    {t(locale, "saveAnswer")}
  </button>
</form>

<style>
  form {
    margin: 1.5rem 0;
  }

  fieldset {
    margin: 0 0 1rem;
    padding: 0;
    border: 0;
  }

  legend {
    padding: 0;
  }

  ul {
    margin: 0.3rem 0 0.5rem;
    padding-left: 1.2rem;
  }

  label {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    padding: 0.2rem 0;
  }
</style>
