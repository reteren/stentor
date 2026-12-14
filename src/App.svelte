<script lang="ts">
  import { openSettings, selectDevice, watchSettings, watchView, type Settings as AppSettings, type View } from './lib/api'
  import Channel from './lib/Channel.svelte'
  import DeviceSelect from './lib/DeviceSelect.svelte'
  import Settings from './lib/Settings.svelte'

  let view = $state<View | null>(null)
  let settings = $state<AppSettings>(window.startSettings)
  watchView((next) => (view = next))
  watchSettings((next) => (settings = next))

  const mixer = $derived(view?.mixer)
  const problems = $derived(mixer?.programs.filter((p) => p.problem) ?? [])

  $effect.pre(() => {
    const { dark, ...colors } = settings.palette
    const { style } = document.documentElement
    style.colorScheme = dark ? 'dark' : 'light'
    for (const [name, color] of Object.entries(colors)) style.setProperty(`--${name.replace('_', '-')}`, String(color))
  })

  function sideways(event: WheelEvent & { currentTarget: HTMLElement }) {
    // Over a fader the wheel is taken by the fader itself.
    if (!event.defaultPrevented) event.currentTarget.scrollLeft += event.deltaY
  }
</script>

<svelte:window onkeydown={(event) => event.key === 'Escape' && settings.open && openSettings(false)} />

<div class="desk">
  <div class="bar">
    <label for="device">Output</label>
    <div class="device">
      <DeviceSelect
        id="device"
        devices={mixer?.devices ?? []}
        chosen={mixer?.chosen ?? null}
        choose={selectDevice}
      />
    </div>
    <kbd title="Opens and hides the mixer">{settings.hotkey}</kbd>
    <button type="button" aria-expanded={settings.open} onclick={() => openSettings(!settings.open)}>
      {settings.open ? 'Close settings' : 'Settings'}
    </button>
  </div>

  {#if view?.notice}
    <p class="notice" role="status">{view.notice}</p>
  {/if}
  {#if settings.hotkey_problem && !settings.open}
    <p class="notice" role="status">{settings.hotkey_problem}</p>
  {/if}
  {#each problems as program (program.id)}
    <p class="notice" role="status"><b>{program.name}</b> {program.problem}</p>
  {/each}

  <div class="page" class:settings={settings.open}>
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
    {:else}
      <main class="channels" onwheel={sideways}>
        {#each mixer?.programs ?? [] as program (program.id)}
          <Channel {program} />
        {/each}
      </main>
    {/if}
    {#if settings.open}
      <Settings {settings} devices={mixer?.devices ?? []} programs={mixer?.programs ?? []} />
    {/if}
  </div>
</div>

<style>
  :global(:root) {
    --digits: 'Bahnschrift', 'Segoe UI', sans-serif;
  }

  :global(body) {
    margin: 0;
    background: var(--ground);
    color: var(--ground-text);
    accent-color: var(--accent);
    scrollbar-color: var(--cap-edge) transparent;
    font-family: 'Segoe UI Variable Text', 'Segoe UI', sans-serif;
    font-size: 14px;
    user-select: none;
    cursor: default;
  }

  :global(::selection) {
    background: var(--text);
    color: var(--panel);
  }

  :global(button) {
    height: 30px;
    padding: 0 12px;
    font: inherit;
    font-size: 12px;
    color: var(--cap-text);
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 4px;
    white-space: nowrap;
  }

  :global(button:hover) {
    border-color: var(--text);
  }

  :global(:focus-visible) {
    outline: 2px solid var(--text);
    outline-offset: -1px;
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

  .bar label {
    color: var(--ground-soft);
    font-size: 12px;
  }

  .device {
    flex: 0 1 360px;
    min-width: 0;
  }

  kbd {
    margin-left: auto;
    font: 12px var(--digits);
    color: var(--ground-soft);
    white-space: nowrap;
  }

  .notice {
    margin: 0;
    padding: 8px 14px;
    font-size: 13px;
    border-top: 1px solid var(--line);
    color: var(--ground-hot);
  }

  .page {
    flex: 1;
    display: flex;
    min-height: 0;
  }

  /* No room for the faders beside the settings. */
  @media (max-width: 640px) {
    .page.settings > :not(:last-child) {
      display: none;
    }
  }

  .channels {
    flex: 1;
    display: flex;
    min-width: 0;
    overflow-x: auto;
    overflow-y: hidden;
    background: var(--panel);
    color: var(--text);
    border-top: 1px solid var(--line);
  }

  .empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: center;
    padding: 0 14% 8vh;
    background: var(--panel);
    color: var(--text);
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
