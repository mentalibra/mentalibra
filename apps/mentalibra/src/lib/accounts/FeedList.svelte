<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import type { FeedSummary } from "./feeds.ts";

  type Props = {
    feeds: FeedSummary[];
    onedit: (feed: FeedSummary) => void;
    onremove: (feed: FeedSummary) => void;
  };

  let { feeds, onedit, onremove }: Props = $props();

  const locale = pickLocale(navigator.language);
  /** Asks first: nothing brings a removed one back but its link. */
  let asked = $state<string | null>(null);

  const detailsOf = ({ host, visibility }: FeedSummary) =>
    [host, visibility === "Private" && t(locale, "feedPrivate")]
      .filter(Boolean)
      .join(" · ");
</script>

<ul>
  {#each feeds as feed (feed.feed_id)}
    <li>
      <strong>{feed.name}</strong>
      <small>{detailsOf(feed)}</small>
      {#if asked === feed.feed_id}
        <p>
          {t(
            locale,
            feed.visibility === "Private"
              ? "feedRemovePrivateQuestion"
              : "feedRemoveQuestion",
          )}
        </p>
        <button onclick={() => onremove(feed)}>
          {t(locale, "feedRemove")}
        </button>
        <button class="quiet" onclick={() => (asked = null)}>
          {t(locale, "cancel")}
        </button>
      {:else}
        <button
          class="quiet"
          aria-label={`${t(locale, "edit")}: ${feed.name}`}
          onclick={() => onedit(feed)}
        >
          {t(locale, "edit")}
        </button>
        <button
          class="quiet"
          aria-label={`${t(locale, "feedRemove")}: ${feed.name}`}
          onclick={() => (asked = feed.feed_id)}
        >
          {t(locale, "feedRemove")}
        </button>
      {/if}
    </li>
  {:else}
    <li>{t(locale, "noFeeds")}</li>
  {/each}
</ul>

<style>
  ul {
    list-style: none;
    margin: 1.25rem 0 0;
    padding: 0;
  }

  li {
    padding: 0.75rem 0;
    border-bottom: 1px solid var(--line);
    overflow-wrap: anywhere;
  }

  li button {
    margin-top: 0.75rem;
  }

  small {
    display: block;
    font-size: 0.9em;
    opacity: 0.85;
  }
</style>
