<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { weekdayNames } from "#lib/tasks/rhythm.ts";
  import {
    formatDay,
    labelText,
    titleOf,
    type CalendarRow,
    type CalendarSummary,
  } from "./calendar.ts";

  type Props = {
    calendar: CalendarSummary;
    /** Shows everything about the day. */
    onopen: (date: string) => void;
  };

  let { calendar, onopen }: Props = $props();

  const ROWS = 3;

  const locale = pickLocale(navigator.language);
  const month = $derived(calendar.date.slice(0, 7));

  const nameOf = ({ subject }: CalendarRow) =>
    subject.kind === "Event"
      ? titleOf(locale, subject.value)
      : labelText(locale, subject.value.label);

  /** What there is to do comes first. */
  const inOrder = (rows: CalendarRow[]) => [
    ...rows.filter((row) => !row.is_notice),
    ...rows.filter((row) => row.is_notice),
  ];

  const countText = (count: number) =>
    count === 0
      ? t(locale, "noEvents")
      : t(locale, count === 1 ? "oneEvent" : "countEvents").replace(
          "{count}",
          String(count),
        );
</script>

<div class="weekdays" aria-hidden="true">
  {#each weekdayNames(locale, "short") as { day, name } (day)}
    <span>{name}</span>
  {/each}
</div>
<div class="month">
  {#each calendar.days as { date, rows } (date)}
    <button
      class:other={!date.startsWith(month)}
      aria-current={date === calendar.today ? "date" : undefined}
      aria-label={`${formatDay(locale, date, { day: "numeric", month: "long" })}, ${countText(rows.length)}`}
      onclick={() => onopen(date)}
    >
      <span class="day">{Number(date.slice(8))}</span>
      {#each inOrder(rows).slice(0, rows.length > ROWS ? ROWS - 1 : ROWS) as row, index (index)}
        <span
          class="row"
          class:busy={row.subject.kind === "Busy" || row.is_notice}
        >
          {nameOf(row)}
        </span>
      {/each}
      {#if rows.length > ROWS}
        <span class="more">+{rows.length - ROWS + 1}</span>
      {/if}
    </button>
  {/each}
</div>

<style>
  .weekdays,
  .month {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
  }

  .weekdays {
    margin-top: 1rem;
    font-size: min(0.8rem, 4vw);
    text-align: center;
    opacity: 0.8;
  }

  .month {
    border-top: 1px solid var(--line);
    border-left: 1px solid var(--line);
  }

  .month button {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 2px;
    width: auto;
    min-width: 0;
    max-width: none;
    min-height: 5.25rem;
    margin: 0;
    padding: 2px;
    border: 0;
    border-right: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    color: inherit;
    font-size: 0.7rem;
    font-weight: 400;
    text-align: start;
    background: var(--raised);
  }

  .month button.other {
    background: transparent;
  }

  .month button.other .day {
    opacity: 0.7;
  }

  .day {
    align-self: center;
    min-width: min(1.5rem, 7vw);
    font-size: min(0.85rem, 4vw);
    line-height: 1.5rem;
    text-align: center;
  }

  [aria-current] .day {
    color: var(--on-accent);
    font-weight: 600;
    background: var(--accent);
    border-radius: 1rem;
  }

  .row {
    overflow: hidden;
    padding: 0 2px;
    line-height: 1.35;
    white-space: nowrap;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    border-radius: 2px;
  }

  .row.busy {
    background: color-mix(in srgb, var(--text) 10%, transparent);
  }

  .more {
    padding: 0 2px;
  }
</style>
