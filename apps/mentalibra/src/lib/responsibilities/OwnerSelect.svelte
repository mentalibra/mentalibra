<script lang="ts">
  import { pickLocale, t, type MessageKey } from "#lib/i18n.ts";
  import type { PersonName } from "#lib/tasks/tasks.ts";
  import type { PartOwnerInput } from "./responsibilities.ts";

  type Props = {
    label: MessageKey;
    /** Those who can have it. */
    members: PersonName[];
    /** Only for remembering: the app does nothing itself. */
    canBeMentalibra: boolean;
    value: PartOwnerInput;
  };

  let {
    label,
    members,
    canBeMentalibra,
    value = $bindable(),
  }: Props = $props();

  const locale = pickLocale(navigator.language);
  const id = $props.id();

  const choices = $derived<{ name: string; owner: PartOwnerInput }[]>([
    ...members.map(({ person_id, name, is_me }) => ({
      name: is_me ? `${name} (${t(locale, "me")})` : name,
      owner: { kind: "Member" as const, value: person_id },
    })),
    ...(canBeMentalibra
      ? [{ name: "Mentalibra", owner: { kind: "Mentalibra" as const } }]
      : []),
    { name: t(locale, "nobodyYet"), owner: { kind: "Nobody" as const } },
  ]);
  const keyOf = (owner: PartOwnerInput) => JSON.stringify(owner);
</script>

<div>
  <label for={id}>{t(locale, label)}</label>
  <select
    {id}
    value={keyOf(value)}
    onchange={(event) => (value = JSON.parse(event.currentTarget.value))}
  >
    {#each choices as { name, owner } (keyOf(owner))}
      <option value={keyOf(owner)}>{name}</option>
    {/each}
  </select>
</div>

<style>
  div {
    margin-top: 1.25rem;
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
