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
  }

  .select :global(svg) {
    position: absolute;
    right: 12px;
    top: 50%;
    translate: 0 -50%;
    pointer-events: none;
    color: var(--lcd-text);
  }

  select {
    width: 100%;
    min-width: 0;
    padding-right: 24px;
    text-overflow: ellipsis;
  }
</style>
