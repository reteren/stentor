<script lang="ts">
  import { programIcon, setMuted, setVolume, type Meter as Level, type Program } from '../api'
  import { drag, MAX, step, Wheel } from '../fader'
  import { nine, url } from './skin.svelte'

  interface Props {
    program: Program
    meter: Level | undefined
    selected: boolean
    select: () => void
  }
  let { program, meter, selected, select }: Props = $props()

  let slot: HTMLElement
  /** The hand has priority: while it moves, volumes from the engine are old. */
  let held = $state<number | null>(null)
  let dragging = $state(false)
  let grab = { y: 0, volume: 0 }
  let release: ReturnType<typeof setTimeout> | undefined
  let frame = 0
  const spin = new Wheel()

  const volume = $derived(held ?? program.volume)
  const percent = $derived(Math.round(volume * 100))
  const playing = $derived(meter ? meter.peak > 0.02 : program.active)
  const quieter = $derived(program.level < program.volume * 0.98)

  function move(next: number) {
    held = next
    clearTimeout(release)
    if (!dragging) letGo()
    if (!frame) {
      frame = requestAnimationFrame(() => {
        frame = 0
        if (held !== null) setVolume(program.id, held)
      })
    }
  }

  function letGo() {
    clearTimeout(release)
    release = setTimeout(() => (held = null), 400)
  }

  function down(event: PointerEvent) {
    if (event.button !== 0) return
    select()
    slot.setPointerCapture(event.pointerId)
    dragging = true
    grab = { y: event.clientY, volume }
  }

  function drags(event: PointerEvent) {
    if (!dragging) return
    const next = drag(grab.volume, ((grab.y - event.clientY) / slot.clientHeight) * MAX)
    if (next !== volume) move(next)
  }

  function up() {
    if (!dragging) return
    dragging = false
    letGo()
  }

  function wheel(event: WheelEvent) {
    if (event.shiftKey || event.deltaY === 0) return
    event.preventDefault()
    const next = spin.turn(volume, event.deltaY, event.timeStamp)
    if (next !== volume) move(next)
  }

  function key(event: KeyboardEvent) {
    const by = { ArrowUp: 0.02, ArrowRight: 0.02, ArrowDown: -0.02, ArrowLeft: -0.02, PageUp: 0.1, PageDown: -0.1 }[
      event.key
    ]
    if (by !== undefined) move(step(volume, by))
    else if (event.key === 'Home') move(0)
    else if (event.key.toLowerCase() === 'm') setMuted(program.id, !program.muted)
    else return
    event.preventDefault()
  }

  /** Only down: an accidental double click must never make it loud. */
  function reset() {
    if (volume > 1) move(1)
  }

  /** The program's icon at skin size: 16 pixels, shown twice as large without smoothing. */
  function icon(canvas: HTMLCanvasElement, id: string) {
    programIcon(id).then((image) => {
      if (!image) return
      const full = document.createElement('canvas')
      full.width = image.width
      full.height = image.height
      full.getContext('2d')?.putImageData(image, 0, 0)
      canvas.getContext('2d')?.drawImage(full, 0, 0, 16, 16)
    })
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<section
  class="strip"
  class:selected
  class:quiet={!playing}
  class:muted={program.muted}
  class:boosted={percent > 100}
  style={nine('strip')}
  onclick={select}
>
  <h2 title={program.id}>{program.name}</h2>
  <span class="icon" style={nine('lcd-bezel')}>
    <canvas use:icon={program.id} width="16" height="16" aria-hidden="true"></canvas>
  </span>

  <div class="fader">
    <span class="scale" aria-hidden="true"><i class="hot"></i><i class="unity"></i></span>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="slot"
      bind:this={slot}
      style={nine('fader-slot')}
      role="slider"
      tabindex="0"
      aria-label="{program.name} volume"
      aria-orientation="vertical"
      aria-valuemin="0"
      aria-valuemax="200"
      aria-valuenow={percent}
      aria-valuetext="{percent} %"
      onpointerdown={down}
      onpointermove={drags}
      onpointerup={up}
      onpointercancel={up}
      onwheel={wheel}
      onkeydown={key}
      ondblclick={reset}
    >
      <i class="cap" style:background-image={url('fader-cap')} style:top="{(1 - volume / 2) * 100}%"></i>
    </div>
    <div class="meter" style={nine('meter-slot')}>
      <i class="led" style:height="{(meter?.level ?? 0) * 100}%"></i>
      {#if meter && meter.peak > 0.02}
        <i class="peak" style:bottom="{meter.peak * 100}%"></i>
      {/if}
    </div>
  </div>

  <output class="lcd" style={nine('lcd-bezel')}>{percent}%</output>
  <span class="ducked" class:on={quieter}>QUIETER</span>
  <button
    type="button"
    class="skin-button"
    style={nine(program.muted ? 'button-lit' : 'button', 'button')}
    aria-pressed={program.muted}
    title={program.muted ? 'Unmute (M)' : 'Mute (M)'}
    onclick={(event) => (event.stopPropagation(), setMuted(program.id, !program.muted))}
  >
    MUTE
  </button>
</section>

<style>
  .strip {
    flex: none;
    width: 120px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    font-family: var(--pixel-font);
  }

  /* The strip the effects below act on. */
  .selected {
    filter: drop-shadow(0 0 2px var(--accent)) drop-shadow(0 0 1px var(--accent));
  }

  h2 {
    margin: -18px 0 0;
    width: 104px;
    height: 16px;
    overflow: hidden;
    font-size: 16px;
    font-weight: normal;
    line-height: 16px;
    text-align: center;
    text-transform: uppercase;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--skin-text);
  }

  /* The bezel's insets are 8 px at the sides and 6 px top and bottom: the box fits a 32 px icon exactly. */
  .icon {
    width: 48px;
    height: 44px;
    display: grid;
    place-items: center;
  }

  canvas {
    width: 32px;
    height: 32px;
    image-rendering: pixelated;
  }

  .quiet canvas {
    opacity: 0.45;
    filter: grayscale(1);
  }

  .quiet h2 {
    color: var(--skin-soft);
  }

  .fader {
    flex: 1;
    display: flex;
    gap: 8px;
    min-height: 0;
  }

  /* 100 % mark and the hot half above it. */
  .scale {
    position: relative;
    width: 4px;
    margin: 8px 0;
  }

  .scale i {
    position: absolute;
    left: 0;
    right: 0;
  }

  .scale .hot {
    top: 0;
    height: 50%;
    background: repeating-linear-gradient(to bottom, #ffb03a 0 2px, transparent 2px 6px);
    opacity: 0.6;
  }

  .scale .unity {
    top: calc(50% - 2px);
    left: -2px;
    right: -2px;
    height: 4px;
    background: var(--text);
  }

  .slot {
    position: relative;
    /* The cap is wider than the slot and must stay above the meter beside it. */
    z-index: 1;
    width: 24px;
    cursor: grab;
    touch-action: none;
  }

  .slot:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .cap {
    position: absolute;
    left: 50%;
    width: 56px;
    height: 32px;
    translate: -50% -50%;
    background-size: 100% 100%;
    image-rendering: pixelated;
  }

  .meter {
    position: relative;
    width: 14px;
  }

  .meter i {
    position: absolute;
    left: 0;
    right: 0;
  }

  .led {
    bottom: 0;
    background: repeating-linear-gradient(to top, var(--led) 0 4px, var(--led-off) 4px 6px);
  }

  .peak {
    height: 4px;
    background: #ffb03a;
  }

  .muted .led {
    background: repeating-linear-gradient(to top, #6a5a58 0 4px, #2a1a1a 4px 6px);
  }

  .lcd {
    width: 86px;
    height: 26px;
    font-size: 16px;
    line-height: 14px;
    text-align: center;
    color: var(--lcd-text);
  }

  .boosted .lcd {
    color: #ffb03a;
  }

  .muted .lcd {
    text-decoration: line-through;
    color: var(--off-text);
  }

  .ducked {
    height: 8px;
    margin: -4px 0 -2px;
    font-size: 8px;
    line-height: 8px;
    color: var(--skin-soft);
    visibility: hidden;
  }

  .ducked.on {
    visibility: visible;
  }
</style>
