<script lang="ts">
  import { flip } from 'svelte/animate'
  import { quintOut } from 'svelte/easing'
  import { fly, slide } from 'svelte/transition'
  import {
    openSettings,
    watchMeters,
    watchSettings,
    watchView,
    type Meter,
    type Settings as AppSettings,
    type View,
  } from './lib/api'
  import Channel from './lib/Channel.svelte'
  import Settings from './lib/Settings.svelte'
  import TitleBar from './lib/TitleBar.svelte'

  let view = $state<View | null>(null)
  let settings = $state<AppSettings>(window.startSettings)
  let meters = $state<Record<string, Meter>>({})
  watchView((next) => (view = next))
  watchSettings((next) => (settings = next))
  watchMeters((next) => (meters = Object.fromEntries(next.map((m) => [m.id, m]))))

  /** With reduced motion things still appear and go, only without travel. */
  const still = matchMedia('(prefers-reduced-motion: reduce)')
  const travel = (px: number) => (still.matches ? 0 : px)

  const mixer = $derived(view?.mixer)
  const problems = $derived(mixer?.programs.filter((p) => p.problem) ?? [])
  const notices = $derived([
    ...(view?.notice ? [{ key: 'notice', text: view.notice }] : []),
    ...(settings.hotkey_problem && !settings.open ? [{ key: 'hotkey', text: settings.hotkey_problem }] : []),
    ...problems.map((p) => ({ key: p.id, text: `${p.name} ${p.problem}` })),
  ])

  $effect.pre(() => {
    const { dark, ...colors } = settings.palette
    const { style } = document.documentElement
    style.colorScheme = dark ? 'dark' : 'light'
    for (const [name, color] of Object.entries(colors)) style.setProperty(`--${name.replace('_', '-')}`, String(color))
  })

  function escape(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !settings.open) return
    openSettings(false)
    // The focus was in the drawer, which is about to go.
    document.querySelector<HTMLElement>('[aria-controls="settings"]')?.focus()
  }

  function sideways(event: WheelEvent & { currentTarget: HTMLElement }) {
    // Over a fader the wheel is taken by the fader itself.
    if (!event.defaultPrevented) event.currentTarget.scrollLeft += event.deltaY
  }
</script>

<svelte:window onkeydown={escape} />

<div class="desk">
  <TitleBar
    devices={mixer?.devices ?? []}
    chosen={mixer?.chosen ?? null}
    hotkey={settings.hotkey}
    settingsOpen={settings.open}
  />

  {#each notices as notice (notice.key)}
    <p class="notice" role="status" transition:slide={{ duration: 220, easing: quintOut }}>{notice.text}</p>
  {/each}

  <div class="page">
    {#if mixer && !mixer.device}
      <div class="empty">
        <span class="silence" aria-hidden="true"><i></i><i></i><i></i></span>
        <h1>No output device</h1>
        <p>Plug in speakers or headphones, and the mixer will show up here.</p>
      </div>
    {:else if mixer && mixer.programs.length === 0}
      <div class="empty">
        <span class="silence" aria-hidden="true"><i></i><i></i><i></i></span>
        <h1>Nothing is playing here</h1>
        <p>A program appears as soon as it makes its first sound on this output.</p>
      </div>
    {:else}
      <main class="channels" onwheel={sideways}>
        {#each mixer?.programs ?? [] as program (program.id)}
          <div
            class="slot"
            animate:flip={{ duration: still.matches ? 0 : 280, easing: quintOut }}
            in:fly={{ y: travel(8), duration: 220, easing: quintOut }}
            out:fly={{ y: travel(8), duration: 180 }}
          >
            <Channel {program} meter={meters[program.id]} />
          </div>
        {/each}
      </main>
    {/if}
    {#if settings.open}
      <div
        class="drawer"
        id="settings"
        in:fly={{ x: travel(32), duration: 300, easing: quintOut }}
        out:fly={{ x: travel(32), duration: 180, easing: quintOut }}
      >
        <Settings {settings} devices={mixer?.devices ?? []} programs={mixer?.programs ?? []} />
      </div>
    {/if}
  </div>
</div>

<style>
  :global(:root) {
    --digits: 'Bahnschrift', 'Segoe UI', sans-serif;
    --ease-out: cubic-bezier(0.23, 1, 0.32, 1);
    --hover-ground: color-mix(in srgb, var(--ground-text) 8%, var(--ground));
    --hover-panel: color-mix(in srgb, var(--text) 4%, var(--panel));
  }

  :global(body) {
    margin: 0;
    overflow: hidden;
    background: var(--ground);
    color: var(--ground-text);
    accent-color: var(--accent);
    font-family: 'Segoe UI Variable Text', 'Segoe UI', sans-serif;
    font-size: 14px;
    user-select: none;
    cursor: default;
    -webkit-font-smoothing: antialiased;
  }

  :global(::selection) {
    background: var(--text);
    color: var(--panel);
  }

  :global(::-webkit-scrollbar) {
    width: 10px;
    height: 10px;
  }

  :global(::-webkit-scrollbar-thumb) {
    background: var(--cap-edge);
    border: 3px solid transparent;
    border-radius: 5px;
    background-clip: padding-box;
  }

  :global(::-webkit-scrollbar-thumb:hover) {
    background-color: var(--soft);
  }

  :global(::-webkit-scrollbar-track),
  :global(::-webkit-scrollbar-corner) {
    background: transparent;
  }

  :global(button) {
    height: 30px;
    padding: 0 12px;
    font: inherit;
    font-size: 12px;
    color: var(--cap-text);
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 6px;
    white-space: nowrap;
    transition:
      transform 140ms var(--ease-out),
      background-color 150ms ease,
      border-color 150ms ease,
      color 150ms ease;
  }

  :global(button:hover) {
    border-color: var(--text);
  }

  :global(button:active) {
    transform: scale(0.97);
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

  .notice {
    flex: none;
    margin: 0 8px 6px;
    padding: 9px 12px;
    font-size: 13px;
    display: flex;
    align-items: baseline;
    gap: 9px;
    color: var(--ground-text);
    background: var(--hover-ground);
    border-radius: 8px;
  }

  .notice::before {
    content: '';
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--hot);
  }

  .page {
    position: relative;
    flex: 1;
    display: flex;
    min-height: 0;
  }

  .channels {
    flex: 1;
    display: flex;
    justify-content: safe center;
    gap: 6px;
    min-width: 0;
    padding: 0 8px 8px;
    overflow-x: auto;
    overflow-y: hidden;
  }

  .slot {
    display: flex;
  }

  .drawer {
    position: absolute;
    top: 0;
    right: 8px;
    bottom: 8px;
    display: flex;
    width: min(340px, calc(100% - 16px));
    border-radius: 12px;
    box-shadow:
      0 2px 6px rgb(0 0 0 / 0.12),
      0 18px 40px -8px rgb(0 0 0 / 0.35);
  }

  .empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: center;
    margin: 0 8px 8px;
    padding: 0 12% 6vh;
    background: var(--panel);
    color: var(--text);
    border-radius: 12px;
  }

  /* A meter with nothing on it. */
  .silence {
    display: flex;
    align-items: flex-end;
    gap: 5px;
    height: 44px;
    margin-bottom: 22px;
  }

  .silence i {
    width: 8px;
    height: 100%;
    background: var(--slot);
    mask: repeating-linear-gradient(to top, #000 0 4px, transparent 4px 7px);
  }

  .silence i:nth-child(2) {
    height: 70%;
  }

  .silence i:nth-child(3) {
    height: 85%;
  }

  .empty h1 {
    margin: 0 0 8px;
    font-size: 26px;
    font-weight: 600;
    letter-spacing: -0.02em;
  }

  .empty p {
    margin: 0;
    max-width: 44ch;
    line-height: 1.5;
    color: var(--soft);
  }

  @media (prefers-reduced-motion: reduce) {
    :global(*),
    :global(*::before),
    :global(*::after) {
      animation-duration: 1ms !important;
      /* An endless animation this short would flicker. */
      animation-iteration-count: 1 !important;
      transition-duration: 1ms !important;
    }
  }
</style>
