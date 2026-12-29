<script lang="ts">
  import { pickLocale, t } from "#lib/i18n.ts";
  import type { PersonName } from "./tasks.ts";

  type Props = {
    persons: PersonName[];
    /** Empty while nobody has taken it on. */
    value: string;
  };

  let { persons, value = $bindable() }: Props = $props();

  const locale = pickLocale(navigator.language);
  const id = $props.id();
</script>

<div>
  <label for={id}>{t(locale, "taskAssignee")}</label>
  <select {id} bind:value>
    {#each persons.filter((person) => person.is_member) as member (member.person_id)}
      <option value={member.person_id}>
        {member.name}{member.is_me ? ` (${t(locale, "me")})` : ""}
      </option>
    {/each}
    <option value="">{t(locale, "nobodyYet")}</option>
  </select>
</div>

<style>
  div {
    margin-top: 1rem;
  }

  label {
    display: block;
    font-weight: 600;
    margin-bottom: 0.4rem;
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
