<script lang="ts">
  import { standInTheWay } from "#lib/frame/open-form.svelte.ts";
  import PageFrame from "#lib/household/PageFrame.svelte";
  import type { HouseholdSummary } from "#lib/household/setup.ts";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import { fieldTime } from "#lib/tasks/tasks.ts";
  import {
    currentStep,
    extendStep,
    extensions,
    finishRun,
    goalText,
    MOST_EXTRA_MINUTES,
    nextStep,
    showRun,
    skipRun,
    startStep,
    undoStep,
    type ChangeRunOutcome,
    type RunStepRow,
    type RunSummary,
  } from "./runs.ts";

  type Props = {
    household: HouseholdSummary;
    /** The run as the page before showed it. */
    begin: RunSummary;
    onclose: () => void;
  };

  let { household, begin, onclose }: Props = $props();

  /** The times move on by themselves. */
  const REFRESH_MILLIS = 60_000;

  const locale = pickLocale(navigator.language);
  // svelte-ignore state_referenced_locally
  let run = $state.raw<RunSummary | null>(begin);
  // svelte-ignore state_referenced_locally
  const key = begin.key;
  let problem = $state<MessageKey | null>(null);
  let busy = $state(false);

  const current = $derived(run && currentStep(run));
  const next = $derived(run && nextStep(run));
  /** What gets longer: the current step, or a break that is still ahead. */
  const longer = $derived(
    current ??
      run?.steps.find(({ step, state }) => step.is_break && state === "Ahead"),
  );

  async function load() {
    try {
      run = await showRun(key);
      if (run === null) problem = "routineMissing";
    } catch {
      problem = "runNotShown";
    }
  }

  async function change(changing: () => Promise<ChangeRunOutcome>) {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      const outcome = await changing();
      await load();
      if (outcome === "Missing") problem ??= "routineChanged";
    } catch {
      problem = "routineNotSaved";
    } finally {
      busy = false;
    }
  }

  const labelled = (text: MessageKey, { step }: RunStepRow) =>
    t(locale, text).replace("{title}", () => step.title);

  const onvisibilitychange = () => {
    if (document.visibilityState === "visible") void load();
  };

  $effect(() => {
    // Read again whenever a sync brings another household state.
    void household;
    void load();
  });

  $effect(() => {
    const timer = setInterval(load, REFRESH_MILLIS);
    return () => clearInterval(timer);
  });

  // The back button of Android leads back to today.
  $effect(() => standInTheWay({ hasChanges: () => false, close: onclose }));
</script>

<svelte:document {onvisibilitychange} />

<PageFrame title={begin.title}>
  {#if problem}
    <p role="alert">{t(locale, problem)}</p>
  {/if}
  {#if run}
    {@const shown = run}
    <p class="goal" aria-live="polite">{goalText(locale, shown)}</p>
    {#if shown.other_time_zone}
      {@const zone = shown.other_time_zone}
      <p class="hint">
        {t(locale, "routineTimeZone").replace("{zone}", () => zone)}
      </p>
    {/if}
    <ol>
      {#each shown.steps as row (row.step.step_id)}
        {@const { step, extra_minutes: extra, state } = row}
        <li
          class:current={state === "Current"}
          class:over={state === "Done" || state === "LeftOut"}
          aria-current={state === "Current" ? "step" : undefined}
        >
          <span class="begins">
            {state === "LeftOut" ? "–" : fieldTime(step.begins)}
          </span>
          <span class="step">
            {step.title}
            <small>
              {step.minutes}{extra ? ` + ${extra}` : ""}
              {t(locale, "minutesShort")}{state === "LeftOut"
                ? ` · ${t(locale, "stepLeftOut")}`
                : ""}
            </small>
          </span>
        </li>
      {/each}
    </ol>
    {#if next}
      <button
        class={shown.state === "Finished" ? "quiet" : "next"}
        disabled={busy}
        onclick={() => change(() => startStep(key, next.step.step_id))}
      >
        {labelled(
          shown.state === "Planned" || shown.state === "Skipped"
            ? "runBegin"
            : shown.state === "Finished"
              ? "runReopen"
              : "runNext",
          next,
        )}
      </button>
    {/if}
    {#if current}
      <button
        class={next ? "quiet" : "next"}
        disabled={busy}
        onclick={() => change(() => finishRun(key))}
      >
        {t(locale, "runFinish")}
      </button>
    {/if}
    {#if longer && (shown.state === "Running" || shown.state === "Planned")}
      <fieldset>
        <legend>{labelled("runMoreTime", longer)}</legend>
        {#each extensions as minutes (minutes)}
          {@const total = longer.extra_minutes + minutes}
          <button
            class="quiet"
            disabled={busy || total > MOST_EXTRA_MINUTES}
            onclick={() =>
              change(() => extendStep(key, longer.step.step_id, total))}
          >
            {t(locale, "runMore").replace("{minutes}", () => String(minutes))}
          </button>
        {/each}
      </fieldset>
    {/if}
    {#if current}
      <button
        class="quiet"
        disabled={busy}
        onclick={() => change(() => undoStep(key, current.step.step_id))}
      >
        {labelled("runUndo", current)}
      </button>
    {/if}
    {#if shown.state === "Planned"}
      <button
        class="quiet"
        disabled={busy}
        onclick={() => change(() => skipRun(key))}
      >
        {t(locale, "runSkip")}
      </button>
    {/if}
  {/if}
  <button class="quiet" onclick={onclose}>{t(locale, "back")}</button>
</PageFrame>

<style>
  .goal {
    font-size: 1.4rem;
    font-weight: 600;
  }

  .hint {
    font-size: 0.9em;
    opacity: 0.85;
  }

  ol {
    list-style: none;
    margin: 1rem 0;
    padding: 0;
  }

  li {
    display: flex;
    gap: 0.75rem;
    padding: 0.6rem 0.75rem;
    border-bottom: 1px solid var(--line);
    overflow-wrap: anywhere;
  }

  .begins {
    flex: none;
    width: 3.25rem;
    font-variant-numeric: tabular-nums;
  }

  .step {
    flex: 1;
    min-width: 0;
  }

  small {
    display: block;
    font-size: 0.9em;
    font-weight: 400;
  }

  .over {
    opacity: 0.7;
  }

  .current {
    font-weight: 600;
    background: var(--raised);
    border-left: 4px solid var(--accent);
    padding-left: calc(0.75rem - 4px);
  }

  .next {
    display: block;
    width: 100%;
    font-size: 1.15rem;
    padding: 1rem;
    overflow-wrap: anywhere;
  }

  fieldset {
    margin: 1.25rem 0 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }

  legend {
    font-weight: 600;
    padding: 0;
  }

  fieldset button {
    margin: 0.5rem 0.5rem 0 0;
  }
</style>
