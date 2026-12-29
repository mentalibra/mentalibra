<script lang="ts">
  import { untrack } from "svelte";
  import Field from "#lib/household/Field.svelte";
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import AfterDoneFields from "./AfterDoneFields.svelte";
  import type { PersonName } from "./tasks.ts";
  import {
    daysText,
    mostSteps,
    newTaskFields,
    type Ending,
    type StepFields,
    type TaskFields,
  } from "./nextSteps.ts";

  type Props = {
    value: StepFields;
    persons: PersonName[];
    /** What can end then. */
    endings: Ending[];
    /** How many times something can follow from here on. */
    levels: number;
  };

  let { value = $bindable(), persons, endings, levels }: Props = $props();

  const locale = pickLocale(navigator.language);
  const id = $props.id();
  const endingLabels: Record<Ending, MessageKey> = {
    EndSeries: "nextEndSeries",
    EndGroup: "nextEndGroup",
  };

  /** Only at first, not again with every letter that is typed. */
  const openIfNew = (details: HTMLDetailsElement, task: TaskFields) =>
    untrack(() => {
      details.open = !task.title;
    });
</script>

{#each value.tasks as task, index (task)}
  <details {@attach (details) => openIfNew(details, task)}>
    <summary>
      {task.title.trim() ||
        t(locale, "nextTask").replace("{number}", String(index + 1))}
      <small>{daysText(locale, task)}</small>
    </summary>
    <Field
      label={t(locale, "taskTitle")}
      bind:value={task.title}
      autocomplete="off"
    />
    <Field
      label={t(locale, "nextAfterDays")}
      type="number"
      inputmode="numeric"
      min="0"
      max="999"
      bind:value={task.after_days}
    />
    <Field
      label={t(locale, "nextEveryDays")}
      type="number"
      inputmode="numeric"
      min="1"
      max="999"
      bind:value={task.repeat_every_days}
    />
    {#if task.repeat_every_days}
      <Field
        label={t(locale, "nextEndsAfter")}
        type="number"
        inputmode="numeric"
        min="0"
        max="999"
        bind:value={task.ends_after_days}
      />
    {/if}
    <AfterDoneFields
      bind:value={task.after}
      {persons}
      endings={["EndSeries", "EndGroup"]}
      levels={levels - 1}
    />
    <button
      type="button"
      class="quiet"
      onclick={() => value.tasks.splice(index, 1)}
    >
      {t(locale, "nextRemove").replace("{title}", () => task.title.trim())}
    </button>
  </details>
{/each}
{#if endings.length > 0}
  <div>
    <label for={id}>{t(locale, "nextEnding")}</label>
    <select {id} bind:value={value.ending}>
      <option value="">{t(locale, "nextEndNothing")}</option>
      {#each endings as ending (ending)}
        <option value={ending}>{t(locale, endingLabels[ending])}</option>
      {/each}
    </select>
  </div>
{/if}
{#if levels > 0 && value.tasks.length + (value.ending ? 1 : 0) < mostSteps}
  <button
    type="button"
    class="quiet"
    onclick={() => value.tasks.push(newTaskFields())}
  >
    {t(locale, "nextAdd")}
  </button>
{/if}

<style>
  details {
    margin: 1rem 0 0;
    padding: 0 0 0.5rem 0.9rem;
    border: 0;
    border-left: 3px solid var(--accent);
  }

  summary {
    min-height: var(--touch-size);
    align-content: center;
    font-weight: 600;
    cursor: pointer;
  }

  small {
    display: block;
    font-size: 0.9em;
    font-weight: normal;
    opacity: 0.8;
  }

  label {
    display: block;
    margin: 1rem 0 0.4rem;
    font-weight: 600;
  }

  select {
    width: 100%;
    min-height: var(--touch-size);
    font: inherit;
    padding: 0.5rem 0.7rem;
    border: 1px solid var(--field-line);
    border-radius: var(--radius);
    color: inherit;
    background: var(--ground);
  }
</style>
