<script lang="ts">
  import type { Device } from './api'

  interface Props {
    id: string
    devices: Device[]
    /** null follows the Windows default */
    chosen: string | null
    choose: (device: string | null) => void
  }
  let { id, devices, chosen, choose }: Props = $props()

  const missing = $derived(chosen !== null && !devices.some((d) => d.id === chosen))
</script>

<select {id} value={chosen ?? ''} onchange={(event) => choose(event.currentTarget.value || null)}>
  <option value="">Windows default</option>
  {#each devices as device (device.id)}
    <option value={device.id}>{device.name}</option>
  {/each}
  {#if missing}
    <option value={chosen}>Unplugged device</option>
  {/if}
</select>

<style>
  select {
    width: 100%;
    min-width: 0;
    height: 32px;
    padding: 0 8px;
    font: inherit;
    color: var(--cap-text);
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 4px;
  }

  select:hover {
    border-color: var(--text);
  }
</style>
