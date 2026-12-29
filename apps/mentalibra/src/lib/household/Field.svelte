<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";

  type Props = HTMLInputAttributes & { label: string; problem?: string };

  let { label, problem, value = $bindable(""), ...input }: Props = $props();
  const id = $props.id();
</script>

<div class="field">
  <label for={id}>{label}</label>
  <input
    {...input}
    {id}
    bind:value
    aria-invalid={problem ? "true" : undefined}
    aria-describedby={problem ? `${id}-problem` : undefined}
  />
  {#if problem}
    <p class="problem" id={`${id}-problem`}>{problem}</p>
  {/if}
</div>

<style>
  .field {
    margin-top: 1.25rem;
  }

  label {
    display: block;
    font-weight: 600;
    margin-bottom: 0.4rem;
  }

  input {
    display: block;
    width: 100%;
    box-sizing: border-box;
    font: inherit;
    padding: 0.7rem;
    border: 1px solid var(--field-line);
    border-radius: var(--radius);
    background: transparent;
    color: inherit;
  }

  input[aria-invalid] {
    border: 2px solid #a3281f;
  }

  .problem {
    margin: 0.4rem 0 0;
    color: #a3281f;
  }

  @media (prefers-color-scheme: dark) {
    input[aria-invalid] {
      border-color: #f0a79f;
    }

    .problem {
      color: #f0a79f;
    }
  }
</style>
