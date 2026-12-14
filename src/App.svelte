<script lang="ts">
  import { selectDevice, watchView, type View } from './lib/api'
  import Channel from './lib/Channel.svelte'

  let view = $state<View | null>(null)
  watchView((next) => (view = next))

  const mixer = $derived(view?.mixer)
  const problems = $derived(mixer?.programs.filter((p) => p.problem) ?? [])
  const missing = $derived(mixer?.chosen && mixer.chosen !== mixer.device)

  function sideways(event: WheelEvent & { currentTarget: HTMLElement }) {
    // Over a fader the wheel is taken by the fader itself.
    if (!event.defaultPrevented) event.currentTarget.scrollLeft += event.deltaY
  }
</script>

<div class="desk">
  <div class="bar">
    <label for="device">Output</label>
    <select
      id="device"
      value={mixer?.chosen ?? ''}
      onchange={(event) => selectDevice(event.currentTarget.value || null)}
    >
      <option value="">Windows default</option>
      {#each mixer?.devices ?? [] as device (device.id)}
        <option value={device.id}>{device.name}</option>
      {/each}
      {#if missing}
        <option value={mixer?.chosen}>Unplugged device</option>
      {/if}
    </select>
    {#if view}<kbd title="Opens and hides the mixer">{view.hotkey}</kbd>{/if}
  </div>

  {#if view?.notice}
    <p class="notice" role="status">{view.notice}</p>
  {/if}
  {#each problems as program (program.id)}
    <p class="notice" role="status"><b>{program.name}</b> {program.problem}</p>
  {/each}

  {#if mixer && !mixer.device}
    <div class="empty">
      <h1>No output device</h1>
      <p>Plug in speakers or headphones, and the mixer will show up here.</p>
    </div>
  {:else if mixer && mixer.programs.length === 0}
    <div class="empty">
      <h1>Nothing is playing here</h1>
      <p>A program appears as soon as it makes its first sound on this output.</p>
    </div>
  {:else if mixer}
    <main class="channels" onwheel={sideways}>
      {#each mixer.programs as program (program.id)}
        <Channel {program} />
      {/each}
    </main>
  {/if}
</div>

<style>
  /* Windows 11 neutrals with its blue; amber is only for sound above 100 %. */
  :global(:root) {
    --ground: #f3f3f3;
    --panel: #fbfbfb;
    --text: #1b1b1b;
    --soft: #5f5f5f;
    --accent: #005fb8;
    --hot: #b25000;
    --line: #dcdcdc;
    --slot: #c9c9c9;
    --cap: #ffffff;
    --cap-edge: #a8a8a8;
    --digits: 'Bahnschrift', 'Segoe UI', sans-serif;
    color-scheme: light dark;
  }

  @media (prefers-color-scheme: dark) {
    :global(:root) {
      --ground: #202020;
      --panel: #272727;
      --text: #ffffff;
      --soft: #a6a6a6;
      --accent: #60cdff;
      --hot: #ffb04a;
      --line: #191919;
      --slot: #141414;
      --cap: #3a3a3a;
      --cap-edge: #5c5c5c;
    }
  }

  :global(body) {
    margin: 0;
    background: var(--ground);
    color: var(--text);
    font-family: 'Segoe UI Variable Text', 'Segoe UI', sans-serif;
    font-size: 14px;
    user-select: none;
    cursor: default;
  }

  .desk {
    display: flex;
    flex-direction: column;
    height: 100vh;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
  }

  label {
    color: var(--soft);
    font-size: 12px;
  }

  select {
    flex: 0 1 360px;
    min-width: 0;
    height: 32px;
    padding: 0 8px;
    font: inherit;
    color: var(--text);
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 4px;
  }

  select:focus-visible {
    outline: 2px solid var(--text);
  }

  kbd {
    margin-left: auto;
    font: 12px var(--digits);
    color: var(--soft);
    white-space: nowrap;
  }

  .notice {
    margin: 0;
    padding: 8px 14px;
    font-size: 13px;
    border-top: 1px solid var(--line);
    color: var(--hot);
  }

  .channels {
    flex: 1;
    display: flex;
    min-height: 0;
    overflow-x: auto;
    overflow-y: hidden;
    background: var(--panel);
    border-top: 1px solid var(--line);
  }

  .empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: center;
    padding: 0 14% 8vh;
    background: var(--panel);
    border-top: 1px solid var(--line);
  }

  .empty h1 {
    margin: 0 0 6px;
    font-size: 24px;
    font-weight: 600;
  }

  .empty p {
    margin: 0;
    max-width: 44ch;
    color: var(--soft);
  }
</style>
