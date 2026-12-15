<script lang="ts">
  import type { Device } from './api'
  import Icon from './Icon.svelte'

  interface Props {
    id: string
    devices: Device[]
    /** null follows the Windows default */
    chosen: string | null
    choose: (device: string | null) => void
    /** Without a box until the hand comes near, for the title bar. */
    quiet?: boolean
    label?: string
  }
  let { id, devices, chosen, choose, quiet = false, label }: Props = $props()

  const missing = $derived(chosen !== null && !devices.some((d) => d.id === chosen))
</script>

<span class="select" class:quiet>
  <select {id} aria-label={label} value={chosen ?? ''} onchange={(event) => choose(event.currentTarget.value || null)}>
    <option value="">Windows default</option>
    {#each devices as device (device.id)}
      <option value={device.id}>{device.name}</option>
    {/each}
    {#if missing}
      <option value={chosen}>Unplugged device</option>
    {/if}
  </select>
  <Icon name="chevron" size={14} />
</span>

<style>
  .select {
    position: relative;
    display: block;
    min-width: 0;
    color: var(--cap-text);
  }

  .select :global(svg) {
    position: absolute;
    right: 9px;
    top: 50%;
    translate: 0 -50%;
    pointer-events: none;
    color: var(--soft);
  }

  select {
    appearance: none;
    width: 100%;
    min-width: 0;
    height: 32px;
    padding: 0 30px 0 10px;
    font: inherit;
    font-size: 13px;
    color: inherit;
    text-overflow: ellipsis;
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 6px;
    transition:
      background-color 150ms ease,
      border-color 150ms ease;
  }

  select:hover {
    border-color: var(--text);
  }

  option {
    color: var(--cap-text);
    background: var(--cap);
  }

  .quiet {
    width: fit-content;
    max-width: 100%;
    color: var(--ground-text);
  }

  .quiet select {
    field-sizing: content;
    max-width: 100%;
    height: 30px;
    font-weight: 600;
    background: transparent;
    border-color: transparent;
  }

  .quiet select:hover,
  .quiet select:focus-visible {
    background: var(--hover-ground);
    border-color: transparent;
  }

  .quiet :global(svg) {
    color: var(--ground-soft);
  }
</style>
