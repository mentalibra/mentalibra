<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { hoursText, type CalendarRow } from "./calendar.ts";

  type Props = {
    row: Pick<CalendarRow, "start" | "end">;
    /** Missing if the person does not belong to the household any more. */
    name: string | null;
    isMe: boolean;
  };

  let { row, name, isMe }: Props = $props();

  const locale = pickLocale(navigator.language);
</script>

<p>
  <strong>
    {isMe
      ? t(locale, "busyMe")
      : t(locale, "busyPerson").replace(
          "{name}",
          () => name ?? t(locale, "somebody"),
        )}
  </strong>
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
