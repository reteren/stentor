<script lang="ts">
  import { flip } from 'svelte/animate'
  import { quintOut } from 'svelte/easing'
  import { fly } from 'svelte/transition'
  import {
    closeWindow,
    openSettings,
    selectDevice,
    setEffects,
    watchMeters,
    watchSettings,
    watchView,
    type Effects,
    type Meter,
    type Settings as AppSettings,
    type View,
  } from './lib/api'
  import Settings from './lib/Settings.svelte'
  import Equalizer from './lib/skin/Equalizer.svelte'
  import Knob from './lib/skin/Knob.svelte'
  import MasterBay from './lib/skin/MasterBay.svelte'
  import SkinChannel from './lib/skin/SkinChannel.svelte'
  import { DEFAULT_BANDS, nine, paintSkin, url } from './lib/skin/skin.svelte'

  let view = $state<View | null>(null)
  let settings = $state<AppSettings>(window.startSettings)
  let meters = $state<Record<string, Meter>>({})
  watchView((next) => (view = next))
  watchSettings((next) => {
    settings = next
    paintSkin(next.skin)
  })
  watchMeters((next) => (meters = Object.fromEntries(next.map((m) => [m.id, m]))))

  const still = matchMedia('(prefers-reduced-motion: reduce)')
  const travel = (px: number) => (still.matches ? 0 : px)

  const mixer = $derived(view?.mixer)
  const programs = $derived(mixer?.programs ?? [])
  const problems = $derived(programs.filter((p) => p.problem))
  const notice = $derived(
    view?.notice ??
      (settings.hotkey_problem && !settings.open ? settings.hotkey_problem : null) ??
      (problems[0] ? `${problems[0].name} ${problems[0].problem}` : null),
  )

  /** The program the effects below act on. */
  let chosen = $state<string | null>(null)
  const selected = $derived(programs.find((p) => p.id === chosen) ?? programs[0])

  const FLAT: Effects = { on: true, bands: DEFAULT_BANDS, balance: 0, pitch: 0 }
  /** The hand has priority: while it moves, effects from the engine are old. */
  let held = $state<{ id: string; effects: Effects } | null>(null)
  let settle: ReturnType<typeof setTimeout> | undefined
  let frame = 0
  const fx = $derived(held && held.id === selected?.id ? held.effects : (selected?.effects ?? FLAT))

  function change(next: Partial<Effects>) {
    if (!selected) return
    held = { id: selected.id, effects: { ...fx, ...next } }
    clearTimeout(settle)
    settle = setTimeout(keep, 400)
    // One message per frame is enough.
    frame ||= requestAnimationFrame(() => {
      frame = 0
      if (held) setEffects(held.id, held.effects, false)
    })
  }

  /** The hand rests: saved now, and the engine's word counts again. */
  async function keep() {
    const last = held
    if (!last) return
    await setEffects(last.id, last.effects, true)
    setTimeout(() => {
      if (held === last) held = null
    }, 200)
  }

  /** Another program: what was just changed on the last one must not get lost. */
  function choose(id: string) {
    if (held && held.id !== id) {
      clearTimeout(settle)
      setEffects(held.id, held.effects, true)
      held = null
    }
    chosen = id
  }

  /** Blood on the iron: stain, where it sits, its size. Under the panels. */
  const STAINS = [
    [1, 'right: 22px; top: 90px', 112, 178],
    [3, 'right: 30px; top: 46%', 96, 152],
    [2, 'left: 210px; top: calc(100% - 410px)', 80, 128],
    [4, 'left: 46%; bottom: 20px', 60, 96],
    [5, 'left: 24px; bottom: 120px', 128, 204],
  ] as const

  /** Keys of the browser inside the window: reload, print, find, save, zoom and so on. */
  function browserKey({ key, ctrlKey, altKey }: KeyboardEvent): boolean {
    if (['F3', 'F5', 'F7', 'BrowserBack', 'BrowserForward'].includes(key)) return true
    if (altKey && !ctrlKey) return key === 'ArrowLeft' || key === 'ArrowRight'
    return ctrlKey && !altKey && ['f', 'g', 'o', 'p', 'r', 's', 'u', '+', '-', '=', '0'].includes(key.toLowerCase())
  }

  function keys(event: KeyboardEvent) {
    if (browserKey(event)) event.preventDefault()
    if (event.key !== 'Escape' || !settings.open) return
    openSettings(false)
    document.querySelector<HTMLElement>('[aria-controls="settings"]')?.focus()
  }

  /** Dragging the empty parts of the channels scrolls them, like a hand on a long desk. */
  let pan = $state<{ x: number; left: number; moved: boolean } | null>(null)

  function panStart(event: PointerEvent & { currentTarget: HTMLElement }) {
    // Faders, knobs and buttons keep their own drag.
    if (event.button !== 0 || (event.target as HTMLElement).closest('[role="slider"], button, select, canvas')) return
    pan = { x: event.clientX, left: event.currentTarget.scrollLeft, moved: false }
  }

  function panMove(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (!pan) return
    const by = event.clientX - pan.x
    if (!pan.moved && Math.abs(by) < 4) return
    if (!pan.moved) event.currentTarget.setPointerCapture(event.pointerId)
    pan.moved = true
    event.currentTarget.scrollLeft = pan.left - by
  }

  function panEnd() {
    pan = null
  }

  function sideways(event: WheelEvent & { currentTarget: HTMLElement }) {
    // Over a fader the wheel is taken by the fader itself.
    if (!event.defaultPrevented) event.currentTarget.scrollLeft += event.deltaY
  }
</script>

<svelte:window onkeydown={keys} oncontextmenu={(event) => event.preventDefault()} />

<!-- The iron and the frame move the window; the panels and what is on them do not. -->
<div class="win" data-tauri-drag-region="deep">
  <i class="plate" style:background-image={url('plate-iron')}></i>
  {#each STAINS as [n, place, w, h] (n)}
    <i class="blood" style="{place}; width: {w}px; height: {h}px" style:background-image={url(`blood-${n}`)}></i>
  {/each}
  <i class="edge top" style:background-image={url('frame-edge-top')}></i>
  <i class="edge bottom" style:background-image={url('frame-edge-bottom')}></i>
  <i class="edge left" style:background-image={url('frame-edge-left')}></i>
  <i class="edge right" style:background-image={url('frame-edge-right')}></i>
  {#each ['tl', 'tr', 'bl', 'br'] as corner (corner)}
    <i class="corner {corner}" style:background-image={url(`frame-corner-${corner}`)}></i>
  {/each}

  <div class="upper">
    <MasterBay device={mixer?.device ?? null} />

    <header class="title">
      <span class="logo">STENTOR</span>
      <span class="lcd device" style={nine('lcd-bezel')}>
        <select
          aria-label="Output"
          value={mixer?.chosen ?? ''}
          onchange={(event) => selectDevice(event.currentTarget.value || null)}
        >
          <option value="">WINDOWS DEFAULT</option>
          {#each mixer?.devices ?? [] as device (device.id)}
            <option value={device.id}>{device.name.toUpperCase()}</option>
          {/each}
        </select>
      </span>
      <span class="grow"></span>
      <button
        type="button"
        class="title-button"
        class:open={settings.open}
        aria-label="Settings"
        aria-expanded={settings.open}
        aria-controls="settings"
        title="Settings"
        style:background-image={url(settings.open ? 'title-button-pressed' : 'title-button')}
        onclick={() => openSettings(!settings.open)}
      >
<svg viewBox="0 0 12 12" shape-rendering="crispEdges" aria-hidden="true">
          <!-- A gear, pixel by pixel: eight teeth, a ring and a hole. -->
          <path
            fill-rule="evenodd"
            d="M5 0h2v2h-2zM5 10h2v2h-2zM0 5h2v2h-2zM10 5h2v2h-2zM1 1h2v2h-2zM9 1h2v2h-2zM1 9h2v2h-2zM9 9h2v2h-2zM4 2h4v1h1v1h1v4h-1v1h-1v1h-4v-1h-1v-1h-1v-4h1v-1h1zM5 4h2v1h1v2h-1v1h-2v-1h-1v-2h1z"
          />
        </svg>
      </button>
      <button type="button" class="title-button" aria-label="Hide to tray" title="Hide to tray" style:background-image={url('title-button')} onclick={closeWindow}>
        <svg viewBox="0 0 8 8" shape-rendering="crispEdges" aria-hidden="true">
          <path d="M1 1h1v1h1v1h2v-1h1v-1h1v1h-1v1h-1v2h1v1h1v1h-1v-1h-1v-1h-2v1h-1v1h-1v-1h1v-1h1v-2h-1v-1h-1z" />
        </svg>
      </button>
    </header>

    {#if notice}
      <p class="notice" role="status">{notice.toUpperCase()}</p>
    {/if}

    <div class="well" data-tauri-drag-region="false" style={nine('fx-bay', 'fx-bay')}>
    <main
      class="channels"
      class:panning={pan !== null && pan.moved}
      onwheel={sideways}
      onpointerdown={panStart}
      onpointermove={panMove}
      onpointerup={panEnd}
      onpointercancel={panEnd}
    >
      {#if mixer && !mixer.device}
        <p class="empty">NO OUTPUT DEVICE.<br />PLUG IN SPEAKERS OR HEADPHONES.</p>
      {:else if mixer && programs.length === 0}
        <p class="empty">NOTHING IS PLAYING HERE.<br />A PROGRAM SHOWS UP WITH ITS FIRST SOUND.</p>
      {/if}
      {#each programs as program (program.id)}
        <div class="slot" animate:flip={{ duration: still.matches ? 0 : 240, easing: quintOut }} in:fly={{ y: travel(8), duration: 220 }}>
          <SkinChannel
            {program}
            meter={meters[program.id]}
            selected={program.id === selected?.id}
            select={() => choose(program.id)}
          />
        </div>
      {/each}
    </main>
    </div>
  </div>

  <div class="divider">
    <i class="run" style:background-image={url('divider')}></i>
    <i class="cap-l" style:background-image={url('divider-cap-l')}></i>
    <i class="cap-r" style:background-image={url('divider-cap-r')}></i>
  </div>

  <div class="fx">
    <div class="knobs" data-tauri-drag-region="false" style={nine('fx-bay', 'fx-bay')}>
      <Knob
        label="BALANCE"
        value={fx.balance}
        min={-1}
        max={1}
        step={0.05}
        ends={['L', 'R']}
        text={(v) => (v === 0 ? 'C' : `${v < 0 ? 'L' : 'R'}${Math.round(Math.abs(v) * 100)}`)}
        change={(balance) => change({ balance })}
        frames={64}
      />
      <Knob
        label="PITCH"
        value={fx.pitch}
        min={-12}
        max={12}
        step={1}
        ends={['-12', '+12']}
        text={(v) => `${v > 0 ? '+' : ''}${v}`}
        change={(pitch) => change({ pitch })}
        frames={64}
      />
    </div>
    <div class="eq-bay" data-tauri-drag-region="false" style={nine('fx-bay', 'fx-bay')}>
      <Equalizer
        name={(selected?.name ?? 'NO PROGRAM').toUpperCase()}
        effects={fx}
        setOn={(on) => change({ on })}
        setBand={(i, band) => change({ bands: fx.bands.map((b, j) => (j === i ? band : b)) })}
        reset={() => change({ bands: DEFAULT_BANDS.map((b) => ({ ...b })) })}
      />
    </div>
  </div>

  {#if settings.open}
    <div class="drawer" id="settings" style={nine('settings-frame')} data-tauri-drag-region="false" in:fly={{ x: travel(32), duration: 260, easing: quintOut }} out:fly={{ x: travel(32), duration: 160 }}>
      <Settings {settings} devices={mixer?.devices ?? []} programs={programs} />
    </div>
  {/if}
</div>

<style>
  @font-face {
    font-family: Silk;
    src: url('/fonts/Silkscreen-Regular.ttf');
  }

  :global(:root) {
    color-scheme: dark;
    --pixel-font: Silk, monospace;
    --digits: Silk, monospace;
    --ease-out: cubic-bezier(0.23, 1, 0.32, 1);
    /* The colors come from the program (`paintSkin`): they all follow one main color. */
    --skin-text: var(--text);
    --cap-text: var(--text);
    --cap-accent: var(--accent);
  }

  :global(body) {
    margin: 0;
    overflow: hidden;
    /* The window is see-through: the frame's own outline is its shape, like the old skins. */
    background: transparent;
    color: var(--skin-text);
    font-family: var(--pixel-font);
    user-select: none;
    cursor: default;
  }

  :global(::selection) {
    background: var(--accent);
    color: #0e0e10;
  }

  :global(::-webkit-scrollbar) {
    height: 14px;
    width: 14px;
  }

  /* A length of the frame's steel pipe, with a ribbed sleeve in the middle. */
  :global(::-webkit-scrollbar-thumb) {
    --along: to bottom;
    --across: to right;
    background:
      repeating-linear-gradient(var(--across), transparent 0 4px, #1d1615 4px 6px) center / var(--sleeve) no-repeat,
      linear-gradient(
        var(--along),
        #4e4a46 0 2px,
        #87827d 2px 4px,
        #d3cfcb 4px 6px,
        #87827d 6px 8px,
        #605e59 8px 10px,
        #3d3a37 10px 12px,
        #282221 12px
      );
    box-shadow: inset 0 0 0 1px #10110f;
  }

  :global(::-webkit-scrollbar-thumb:horizontal) {
    --sleeve: 34px 100%;
    border-inline: 2px solid #10110f;
  }

  :global(::-webkit-scrollbar-thumb:vertical) {
    --along: to right;
    --across: to bottom;
    --sleeve: 100% 34px;
    border-block: 2px solid #10110f;
  }

  :global(::-webkit-scrollbar-track) {
    background: var(--track);
    box-shadow:
      inset 2px 2px 0 var(--track-dark),
      inset -2px -2px 0 var(--track-light);
  }

  :global(::-webkit-scrollbar-button) {
    display: none;
  }

  :global(.skin-button) {
    height: 26px;
    padding: 0 6px;
    border-style: solid;
    font: 16px/12px var(--pixel-font);
    color: var(--button-text);
    background: none;
    cursor: pointer;
    image-rendering: pixelated;
  }

  :global(.skin-button[aria-pressed='true']) {
    color: #fff;
  }

  :global(.skin-button:active) {
    translate: 0 2px;
  }

  :global(.skin-button:focus-visible),
  :global(.title-button:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }

  .win {
    position: relative;
    height: 100vh;
    display: flex;
    flex-direction: column;
    padding: 0 56px 56px;
    box-sizing: border-box;
  }

  .win > i {
    position: absolute;
    image-rendering: pixelated;
  }

  .plate {
    inset: 40px;
    background-size: 256px 256px;
  }

  .blood {
    background-size: 100% 100%;
  }

  .edge.top,
  .edge.bottom {
    left: 128px;
    right: 128px;
    height: 40px;
    background-size: 256px 40px;
    background-repeat: repeat-x;
  }

  .edge.top {
    top: 0;
  }

  .edge.bottom {
    bottom: 0;
  }

  .edge.left,
  .edge.right {
    top: 128px;
    bottom: 128px;
    width: 40px;
    background-size: 40px 256px;
    background-repeat: repeat-y;
  }

  .edge.left {
    left: 0;
  }

  .edge.right {
    right: 0;
  }

  .corner {
    width: 128px;
    height: 128px;
    background-size: 100% 100%;
  }

  .tl {
    left: 0;
    top: 0;
  }

  .tr {
    right: 0;
    top: 0;
  }

  .bl {
    left: 0;
    bottom: 0;
  }

  .br {
    right: 0;
    bottom: 0;
  }

  /* The mixer: from the top edge down to the divider. */
  .upper {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 52px 0 0 160px;
    margin-left: -56px;
    position: relative;
  }

  .title {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    margin-left: 56px;
  }

  .logo {
    font-size: 24px;
    line-height: 24px;
    letter-spacing: 2px;
    margin-right: 10px;
  }

  .lcd {
    height: 26px;
    padding: 0 6px;
    font-size: 16px;
    line-height: 14px;
    color: var(--lcd-text);
    white-space: nowrap;
  }

  .device {
    min-width: 0;
    max-width: 320px;
  }

  .device select {
    appearance: none;
    width: 100%;
    max-width: 300px;
    height: 14px;
    padding: 0;
    border: 0;
    background: transparent;
    font: 16px/14px var(--pixel-font);
    color: var(--lcd-text);
    cursor: pointer;
    outline: none;
  }

  .device select option {
    background: var(--list);
    color: var(--hot-text);
  }

  .grow {
    flex: 1;
    align-self: stretch;
  }

  .title-button {
    width: 32px;
    height: 28px;
    padding: 0;
    border: 0;
    background-color: transparent;
    background-size: 100% 100%;
    image-rendering: pixelated;
    display: grid;
    place-items: center;
    cursor: pointer;
  }

  .title-button:hover {
    filter: brightness(1.3);
  }

  .title-button:active {
    translate: 0 2px;
  }

  .title-button svg {
    width: 16px;
    height: 16px;
    fill: var(--skin-text);
  }

  .notice {
    flex: none;
    margin: 0 0 0 56px;
    font-size: 8px;
    line-height: 10px;
    color: #ffb03a;
  }

  /* A recessed well: the channels scroll inside it and are cut by its bezel, not by thin air. */
  .well {
    flex: 1;
    min-height: 0;
    display: flex;
    margin-left: 56px;
  }

  .channels {
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 6px;
    /* Room for the selected strip's glow, which a scrolling box would cut. */
    padding: 22px 6px 4px;
    margin: -4px -6px 0;
    overflow-x: auto;
    overflow-y: hidden;
  }

  .channels.panning {
    cursor: grabbing;
  }

  .slot {
    display: flex;
  }

  .empty {
    margin: auto 0;
    padding: 0 20px;
    font-size: 16px;
    line-height: 24px;
    color: var(--skin-soft);
  }

  /* Runs over the side edges of the frame and plugs into them with its end caps. */
  .divider {
    position: relative;
    flex: none;
    height: 56px;
    margin: 8px -56px 0;
    z-index: 2;
  }

  /* The bitmaps' top two rows are the dark outline of the render. It suits the outer frame, but this
     pipe lies inside the window, so they are cut off; the pipe itself stays where it was. */
  .divider i {
    position: absolute;
    top: 4px;
    height: 48px;
    background-size: auto 56px;
    background-position-y: -4px;
    image-rendering: pixelated;
  }

  .divider .run {
    left: 64px;
    right: 64px;
    background-repeat: repeat-x;
    background-size: 256px 56px;
  }

  .divider .cap-l {
    left: 0;
    width: 64px;
  }

  .divider .cap-r {
    right: 0;
    width: 64px;
  }

  .fx {
    flex: none;
    display: flex;
    gap: 10px;
    margin-top: 10px;
    position: relative;
  }

  /* Pulled this low, the window is the mixer alone. The effects keep working. */
  @media (max-height: 799px) {
    .divider,
    .fx {
      display: none;
    }
  }

  .knobs {
    display: flex;
    gap: 10px;
    padding: 4px;
  }

  .eq-bay {
    flex: 1;
    padding: 0 6px;
  }

  .drawer {
    position: absolute;
    top: 96px;
    right: 56px;
    bottom: 56px;
    z-index: 5;
    display: flex;
    width: min(380px, calc(100% - 112px));
    /* A thin length of the frame's pipe around it. */
    filter: drop-shadow(0 10px 16px rgb(0 0 0 / 0.6));
  }

  @media (prefers-reduced-motion: reduce) {
    :global(*) {
      animation-duration: 1ms !important;
      animation-iteration-count: 1 !important;
      transition-duration: 1ms !important;
    }
  }
</style>
