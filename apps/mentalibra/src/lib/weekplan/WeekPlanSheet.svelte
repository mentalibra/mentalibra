<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import { weekdayNames } from "#lib/tasks/rhythm.ts";
  import {
    dayParts,
    detailsText,
    fitRows,
    fitSheet,
    partNames,
    pictureOf,
    TALL_BOX,
    weekOf,
    type PlanLook,
    type WeekPlanDay,
  } from "./weekplan.ts";

  type Props = {
    title: string;
    days: WeekPlanDay[];
    look: PlanLook;
    times: boolean;
    names: boolean;
    /** Any day of the week it is for, or null for the usual week. */
    week: string | null;
  };

  let { title, days, look, times, names, week }: Props = $props();

  const locale = pickLocale(navigator.language);
  const dateFormat = new Intl.DateTimeFormat(locale, { dateStyle: "long" });
  const size = $derived(fitSheet(days, look));
  const range = $derived.by(() => {
    if (week === null) return null;
    const { monday, sunday } = weekOf(week);
    return dateFormat.formatRange(monday, sunday);
  });
</script>

<!-- As wide as what is around it, with everything in proportion: on paper one
     unit is a millimetre. -->
<div class="room">
  <div
    class="sheet"
    class:children={look === "Children"}
    style:--box={size.boxHeight}
  >
    <header>
      <strong>{title}</strong>
      {#if range}<span>{range}</span>{/if}
    </header>
    <div class="week">
      {#each weekdayNames(locale, "long") as { day, name } (day)}
        <div class="weekday">{name}</div>
      {/each}
      {#each dayParts as part (part)}
        <div class="part {part}">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            {#if part === "evening"}
              <path d="M19 14.5A8 8 0 0 1 9.5 5a8 8 0 1 0 9.5 9.5z" />
            {:else if part === "morning"}
              <path
                d="M5 17a7 7 0 0 1 14 0zM2 20h20M12 3v4M4 8l2 2M20 8l-2 2"
              />
            {:else}
              <path
                d="M12 7a5 5 0 1 0 0 10a5 5 0 0 0 0-10M12 1v3M12 20v3M1 12h3M20 12h3M4 4l2 2M18 18l2 2M4 20l2-2M18 6l2-2"
              />
            {/if}
          </svg>
          {t(locale, partNames[part])}
        </div>
        {#each days as day, index (index)}
          {@const { shown, more } = fitRows(day[part], size.slots[part])}
          <div class="cell {part}" style:--slots={size.slots[part]}>
            {#each shown as row, place (place)}
              {@const picture = pictureOf(row.symbol)}
              {@const details = detailsText(locale, row, { times, names })}
              <div class="box" class:tall={size.boxHeight >= TALL_BOX}>
                {#if picture}<img src={picture} alt="" />{/if}
                <div class="text">
                  {#if details}<small>{details}</small>{/if}
                  <span>{row.title}</span>
                </div>
              </div>
            {/each}
            {#if more > 0}
              <div class="box">
                <div class="text">
                  {t(locale, "planMore").replace("{count}", () => String(more))}
                </div>
              </div>
            {/if}
          </div>
        {/each}
      {/each}
    </div>
  </div>
</div>

<style>
  .room {
    container-type: inline-size;
  }

  .sheet {
    /* A4 in landscape without its margins is 281 millimetres wide. */
    --mm: calc(100cqw / 281);

    color: #000;
    background: #fff;
    line-height: 1.15;
  }

  header {
    display: flex;
    align-items: baseline;
    gap: calc(4 * var(--mm));
    height: calc(9 * var(--mm));
    overflow: hidden;
    white-space: nowrap;
    font-size: calc(4 * var(--mm));
  }

  header strong {
    font-size: calc(6.5 * var(--mm));
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .week {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    border: calc(0.3 * var(--mm)) solid #000;
  }

  .weekday {
    padding: calc(1 * var(--mm)) 0;
    font-size: calc(3.8 * var(--mm));
    font-weight: 700;
    text-align: center;
    overflow: hidden;
  }

  .part {
    grid-column: 1 / -1;
    padding: calc(0.5 * var(--mm)) calc(1.5 * var(--mm));
    font-size: calc(2.8 * var(--mm));
    font-weight: 700;
    border-top: calc(0.3 * var(--mm)) solid #000;
    border-bottom: calc(0.2 * var(--mm)) solid #888;
  }

  .cell {
    height: calc(var(--slots) * var(--box) * var(--mm));
    overflow: hidden;
  }

  .cell:not(:nth-child(8n)) {
    border-inline-end: calc(0.2 * var(--mm)) solid #888;
  }

  .box {
    --font: calc((var(--box) - 1) / 3.4 * var(--mm));

    display: flex;
    align-items: center;
    gap: calc(1 * var(--mm));
    height: calc(var(--box) * var(--mm));
    box-sizing: border-box;
    padding: 0 calc(1 * var(--mm));
    /* Not larger, or long words would not fit beside a picture. */
    font-size: min(var(--font), var(--largest, calc(3.3 * var(--mm))));
    overflow: hidden;
  }

  .box img {
    flex: none;
    height: calc(var(--box) * 0.75 * var(--mm));
    max-height: calc(9 * var(--mm));
    aspect-ratio: 1;
  }

  .box.tall {
    --font: calc(var(--box) * 0.14 * var(--mm));
    --largest: calc(4.2 * var(--mm));

    flex-direction: column;
    justify-content: center;
    gap: 0;
    text-align: center;
  }

  .box.tall img {
    height: calc(var(--box) * 0.5 * var(--mm));
    max-height: none;
  }

  .text {
    min-width: 0;
    max-width: 100%;
  }

  small {
    display: block;
    font-size: 0.8em;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .text span {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
    font-weight: 600;
    hyphens: auto;
  }

  .part svg {
    display: none;
  }

  /* On the wall of a child's room: colours tell the parts of a day apart, also
     for those who cannot read yet. Everything can still be read in grey. */
  .children {
    color: #33213f;
    print-color-adjust: exact;
  }

  .children .week {
    border: 0;
  }

  .children .weekday {
    font-size: calc(4.4 * var(--mm));
  }

  .children .part {
    display: flex;
    align-items: center;
    gap: calc(1.5 * var(--mm));
    padding: calc(0.6 * var(--mm)) calc(3 * var(--mm));
    border: 0;
    border-radius: calc(4 * var(--mm)) calc(4 * var(--mm)) 0 0;
    font-size: calc(3.4 * var(--mm));
  }

  .children .part svg {
    display: block;
    height: calc(4.4 * var(--mm));
    fill: #fff;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .children .cell:not(:nth-child(8n)) {
    border-inline-end: calc(0.5 * var(--mm)) solid #fff;
  }

  .children .box img {
    box-sizing: border-box;
    padding: calc(1 * var(--mm));
    border-radius: 50%;
    background: #fff;
  }

  .children .part.morning {
    background: #ffc94f;
  }

  .children .cell.morning {
    background: #fff2cc;
  }

  .children .part.afternoon {
    background: #ff9a7d;
  }

  .children .cell.afternoon {
    background: #ffe5da;
  }

  .children .part.evening {
    background: #b9a5f5;
  }

  .children .cell.evening {
    background: #ebe4fc;
  }

  /* Only for this page: the recovery sheet is upright. */
  @page week-plan {
    size: A4 landscape;
    margin: 8mm;
  }

  @media print {
    .sheet {
      page: week-plan;
      break-inside: avoid;
    }
  }
</style>
