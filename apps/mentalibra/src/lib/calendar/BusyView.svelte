<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import {
    busyText,
    hoursText,
    type BusySummary,
    type CalendarRow,
  } from "./calendar.ts";

  type Props = {
    row: Pick<CalendarRow, "start" | "end">;
    busy: BusySummary;
  };

  let { row, busy }: Props = $props();

  const locale = pickLocale(navigator.language);
</script>

<p>
  <strong>{busyText(locale, busy)}</strong>
  <span>{hoursText(locale, row) || t(locale, "wholeDay")}</span>
</p>

<style>
  p {
    margin: 0;
    padding: 0.4rem 0;
    overflow-wrap: anywhere;
  }

  strong {
    font-weight: 600;
  }

  span {
    display: block;
    font-size: 0.9em;
    opacity: 0.85;
  }
</style>
