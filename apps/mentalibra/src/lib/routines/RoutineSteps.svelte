<script lang="ts" module>
  import type { StepInput } from "./routines.ts";

  /** A step on the form. New ones have no identifier yet, so they get a key. */
  export type TypedStep = Omit<StepInput, "minutes"> & {
    key: number;
    /** Null while the field is empty. */
    minutes: number | null;
  };
</script>

<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { moved } from "./routines.ts";

  type Props = {
    steps: TypedStep[];
    /** When each step begins, if that can be said. */
    begins: string[];
  };

  let { steps = $bindable(), begins }: Props = $props();

  const NEW_STEP_MINUTES = 15;

  const locale = pickLocale(navigator.language);

  const labelled = (key: "stepUp" | "stepDown" | "stepRemove", title: string) =>
    t(locale, key).replace("{title}", () => title);

  function add() {
    const key = Math.max(-1, ...steps.map((step) => step.key)) + 1;
    const step = { step_id: null, title: "", is_break: false };
    steps = [...steps, { ...step, key, minutes: NEW_STEP_MINUTES }];
  }
</script>

<fieldset>
  <legend>{t(locale, "routineSteps")}</legend>
  <ol class="card">
    {#each steps as step, index (step.key)}
      <li>
        <div class="title">
          <span class="begins">{begins[index] ?? "–"}</span>
          <input
            type="text"
            aria-label={t(locale, "stepTitle")}
            placeholder={t(locale, "stepTitle")}
            autocomplete="off"
            bind:value={step.title}
          />
        </div>
        <div class="details">
          <label>
            <input
              type="number"
              inputmode="numeric"
              min="1"
              max="240"
              aria-label={t(locale, "stepMinutes")}
              bind:value={step.minutes}
            />
            <span>{t(locale, "minutesShort")}</span>
          </label>
          <label>
            <input type="checkbox" bind:checked={step.is_break} />
            <span>{t(locale, "stepBreak")}</span>
          </label>
          <span class="moves">
            <button
              type="button"
              class="icon"
              aria-label={labelled("stepUp", step.title)}
              disabled={index === 0}
              onclick={() => (steps = moved(steps, index, -1))}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M6 14l6-6 6 6" />
              </svg>
            </button>
            <button
              type="button"
              class="icon"
              aria-label={labelled("stepDown", step.title)}
              disabled={index === steps.length - 1}
              onclick={() => (steps = moved(steps, index, 1))}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M6 10l6 6 6-6" />
              </svg>
            </button>
            <button
              type="button"
              class="icon"
              aria-label={labelled("stepRemove", step.title)}
              onclick={() =>
                (steps = steps.filter((other) => other.key !== step.key))}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M7 7l10 10M17 7L7 17" />
              </svg>
            </button>
          </span>
        </div>
      </li>
    {/each}
  </ol>
  <button type="button" class="quiet" onclick={add}>
    {t(locale, "stepAdd")}
  </button>
</fieldset>

<style>
  fieldset {
    /* Otherwise it is as wide as its fields would like to be. */
    min-width: 0;
    margin: 1.5rem 0 0;
    padding: 0;
    border: 0;
  }

  legend {
    font-weight: 600;
    padding: 0;
  }

  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  li {
    padding: 0.75rem 0 0.25rem;
    border-bottom: 1px solid var(--line);
  }

  .title,
  .details,
  label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .details {
    flex-wrap: wrap;
    gap: 0 0.4rem;
  }

  .begins {
    flex: none;
    width: 3.25rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  label {
    min-height: var(--touch-size);
  }

  input {
    box-sizing: border-box;
    font: inherit;
    color: inherit;
    background: transparent;
    border: 1px solid var(--field-line);
    border-radius: var(--radius);
    padding: 0.5rem;
  }

  input[type="text"] {
    flex: 1;
    min-width: 0;
  }

  .details label {
    gap: 0.35rem;
  }

  /* Without the arrows, everything about a step fits into one line. */
  input[type="number"] {
    width: 3.25rem;
    appearance: textfield;
  }

  input[type="number"]::-webkit-inner-spin-button {
    display: none;
  }

  input[type="checkbox"] {
    flex: none;
    width: 1.35rem;
    height: 1.35rem;
    accent-color: var(--accent);
  }

  .moves {
    display: flex;
    margin-left: auto;
  }

  .icon {
    flex: none;
    width: var(--touch-size);
    margin: 0;
    padding: 0;
    color: inherit;
    background: transparent;
  }

  .icon:disabled {
    opacity: 0.3;
  }

  svg {
    display: block;
    width: 1.4rem;
    height: 1.4rem;
    margin: auto;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
