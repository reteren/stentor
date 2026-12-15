<script lang="ts">
  import { programIcon, setMuted, setVolume, type Meter as Level, type Program } from './api'
  import Icon from './Icon.svelte'
  import Meter from './Meter.svelte'
  import { drag, MAX, step, Wheel } from './fader'

  let { program, meter }: { program: Program; meter: Level | undefined } = $props()

  const MARKS = [200, 150, 100, 50, 0]

  let track: HTMLElement
  /** The hand has priority: while it moves, volumes from the engine are old. */
  let held = $state<number | null>(null)
  let dragging = $state(false)
  let grab = { y: 0, volume: 0 }
  let release: ReturnType<typeof setTimeout> | undefined
  let frame = 0
  const spin = new Wheel()

  const volume = $derived(held ?? program.volume)
  const percent = $derived(Math.round(volume * 100))
  const boosted = $derived(percent > 100)
  /** The cap stays where the user put it, the filled part shows what is heard. */
  const heard = $derived(volume * (program.volume > 0 ? program.level / program.volume : 1) * 100)

  /** By the peak, which lingers: a pause between words is not the end. */
  const playing = $derived(meter ? meter.peak > 0.02 : program.active)
  const level = $derived(meter?.level ?? 0)
  /** Turned down because somebody talks. */
  const quieter = $derived(program.level < program.volume * 0.98)

  /** The fader stops at 100 % on the way up; the cap answers with a knock. */
  let knock = $state(false)
  let knocked: ReturnType<typeof setTimeout> | undefined
  /** The boost zone lights up once when the fader enters it. */
  let flash = $state(false)
  let flashed: ReturnType<typeof setTimeout> | undefined

  function move(next: number) {
    if (volume < 1 && next === 1) {
      clearTimeout(knocked)
      knocked = replay((on) => (knock = on), 220)
    }
    if (volume <= 1 && next > 1) {
      clearTimeout(flashed)
      flashed = replay((on) => (flash = on), 620)
    }
    held = next
    clearTimeout(release)
    if (!dragging) letGo()
    // One message per frame is enough.
    if (!frame) {
      frame = requestAnimationFrame(() => {
        frame = 0
        if (held !== null) setVolume(program.id, held)
      })
    }
  }

  /** Restarts a one-shot animation, even one that is still playing. */
  function replay(set: (on: boolean) => void, ms: number): ReturnType<typeof setTimeout> {
    set(false)
    requestAnimationFrame(() => set(true))
    return setTimeout(() => set(false), ms)
  }

  function letGo() {
    clearTimeout(release)
    release = setTimeout(() => (held = null), 400)
  }

  function down(event: PointerEvent) {
    if (event.button !== 0) return
    track.setPointerCapture(event.pointerId)
    dragging = true
    grab = { y: event.clientY, volume }
  }

  function drags(event: PointerEvent) {
    if (!dragging) return
    const next = drag(grab.volume, ((grab.y - event.clientY) / track.clientHeight) * MAX)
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

  function icon(canvas: HTMLCanvasElement, id: string) {
    programIcon(id).then((image) => {
      if (!image) return
      canvas.width = image.width
      canvas.height = image.height
      canvas.getContext('2d')?.putImageData(image, 0, 0)
    })
  }
</script>

<section class="channel" class:quiet={!playing} class:muted={program.muted} class:boosted class:dragging class:held={held !== null}>
  <header title={program.id}>
    <span class="icon">
      <canvas
        use:icon={program.id}
        width="48"
        height="48"
        style:transform="scale({1 + level * 0.14})"
        aria-hidden="true"
      ></canvas>
    </span>
    <h2>{program.name}</h2>
  </header>

  <div class="fader">
    <div class="scale" aria-hidden="true">
      {#each MARKS as mark (mark)}
        <span class:hot={mark > 100} class:unity={mark === 100} style:bottom="{mark / 2}%">{mark}</span>
      {/each}
    </div>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="throw"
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
      <div class="track" bind:this={track}>
        <i class="zone" class:flash></i>
        <i class="fill" style:transform="scaleY({Math.min(heard, 100) / 100})"></i>
        <i class="fill hot" style:transform="scaleY({Math.max(heard - 100, 0) / 100})"></i>
        <i class="unity"></i>
        <span class="rail" style:transform="translateY({(1 - volume / 2) * 100}%)">
          <i class="cap" class:knock></i>
        </span>
      </div>
    </div>
    <div class="level">
      <Meter {level} peak={meter?.peak ?? 0} />
    </div>
  </div>

  <div class="reading">
    <output>{percent}<small>%</small></output>
    <span class="ducked" class:on={quieter}>Quieter</span>
  </div>
  <button
    type="button"
    class="mute"
    aria-pressed={program.muted}
    title={program.muted ? 'Unmute (M)' : 'Mute (M)'}
    onclick={() => setMuted(program.id, !program.muted)}
  >
    <Icon name={program.muted ? 'speaker-off' : 'speaker'} />
    {program.muted ? 'Muted' : 'Mute'}
  </button>
</section>

<style>
  .channel {
    flex: 0 0 116px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    padding: 14px 10px 10px;
    min-height: 0;
    background: var(--panel);
    color: var(--text);
    border-radius: 12px;
    transition: background-color 200ms ease;
  }

  @media (hover: hover) {
    .channel:hover {
      background: var(--hover-panel);
    }
  }

  header {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 7px;
    width: 100%;
  }

  .icon {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
  }

  /* Moves with the sound of the program. */
  canvas {
    width: 32px;
    height: 32px;
    transition:
      transform 70ms linear,
      opacity 400ms ease,
      filter 400ms ease;
  }

  h2 {
    margin: 0;
    height: 32px;
    width: 100%;
    font-size: 12px;
    line-height: 16px;
    font-weight: 600;
    text-align: center;
    overflow: hidden;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    transition: color 400ms ease;
  }

  .quiet canvas {
    opacity: 0.55;
    filter: grayscale(0.6);
  }

  .quiet h2 {
    color: var(--soft);
  }

  .fader {
    flex: 1;
    display: flex;
    min-height: 120px;
    width: 100%;
  }

  .scale {
    position: relative;
    flex: 0 0 26px;
    /* The ends of the travel, half a cap away from the edges. */
    margin: 13px 0;
    font: 10px/1 var(--digits);
    color: var(--soft);
  }

  .scale span {
    position: absolute;
    right: 3px;
    transform: translateY(50%);
  }

  .scale .unity {
    color: var(--text);
    font-weight: 600;
  }

  .scale .hot {
    color: var(--hot-text);
  }

  .throw {
    flex: 1;
    padding: 13px 0;
    display: flex;
    justify-content: center;
    cursor: grab;
    touch-action: none;
    border-radius: 6px;
  }

  .dragging .throw {
    cursor: grabbing;
  }

  .throw:focus-visible {
    outline: 2px solid var(--text);
    outline-offset: -1px;
  }

  .track {
    position: relative;
    width: 8px;
    background: var(--slot);
    border-radius: 4px;
  }

  .track > i {
    position: absolute;
    left: 0;
    right: 0;
  }

  /* Above 100 %: Stentor's own voice. */
  .zone {
    top: 0;
    bottom: 50%;
    border-radius: 4px 4px 0 0;
    background: var(--hot);
    opacity: 0;
    transition: opacity 300ms ease;
  }

  .boosted .zone {
    opacity: 0.2;
  }

  .zone.flash {
    animation: flash 400ms var(--ease-out);
  }

  @keyframes flash {
    from {
      opacity: 0.85;
    }
  }

  .fill {
    top: 50%;
    bottom: 0;
    border-radius: 0 0 4px 4px;
    /* Dim: the meter beside it is what shines. */
    background: color-mix(in srgb, var(--accent) 45%, var(--slot));
    transform-origin: bottom;
    transition: transform 220ms var(--ease-out);
  }

  .fill.hot {
    top: 0;
    bottom: 50%;
    border-radius: 4px 4px 0 0;
    background: color-mix(in srgb, var(--hot) 70%, var(--slot));
  }

  .track .unity {
    left: -10px;
    right: -10px;
    height: 2px;
    bottom: calc(50% - 1px);
    border-radius: 1px;
    background: var(--soft);
  }

  /* Moves the cap by its own height: the height of the track. */
  .rail {
    position: absolute;
    inset: 0;
    pointer-events: none;
    transition: transform 240ms var(--ease-out);
  }

  /* Under the hand nothing lags; only changes from elsewhere glide. */
  .held .rail,
  .held .fill,
  .dragging .rail,
  .dragging .fill {
    transition: none;
  }

  .cap {
    position: absolute;
    top: 0;
    left: 50%;
    width: 44px;
    height: 26px;
    box-sizing: border-box;
    translate: -50% -50%;
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 6px;
    box-shadow:
      0 1px 2px rgb(0 0 0 / 0.18),
      0 4px 10px -2px rgb(0 0 0 / 0.22);
    transition:
      scale 160ms var(--ease-out),
      box-shadow 160ms ease,
      border-color 160ms ease;
  }

  /* Grip lines, and the line that tells where the fader stands. */
  .cap::before,
  .cap::after {
    content: '';
    position: absolute;
    left: 7px;
    right: 7px;
  }

  .cap::before {
    top: 6px;
    bottom: 6px;
    border-top: 1px solid var(--cap-edge);
    border-bottom: 1px solid var(--cap-edge);
  }

  .cap::after {
    top: 11px;
    height: 2px;
    border-radius: 1px;
    background: var(--cap-accent);
    transition: background-color 200ms ease;
  }

  .boosted .cap::after {
    background: var(--cap-hot);
  }

  @media (hover: hover) {
    .throw:hover .cap {
      border-color: var(--text);
      box-shadow:
        0 1px 2px rgb(0 0 0 / 0.2),
        0 8px 16px -4px rgb(0 0 0 / 0.3);
    }
  }

  .dragging .cap {
    scale: 1.06;
    border-color: var(--text);
  }

  .cap.knock {
    animation: knock 200ms var(--ease-out);
  }

  @keyframes knock {
    40% {
      scale: 1.14 0.9;
    }
  }

  .level {
    display: flex;
    padding: 13px 0;
    margin-left: 6px;
  }

  .muted .fill {
    background: color-mix(in srgb, var(--soft) 45%, var(--slot));
  }

  .muted .cap::after {
    background: var(--soft);
  }

  .reading {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
  }

  .ducked {
    font-size: 11px;
    line-height: 13px;
    color: var(--soft);
    opacity: 0;
    transition: opacity 200ms ease;
  }

  .ducked.on {
    opacity: 1;
  }

  output {
    font: 600 26px/1 var(--digits);
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.01em;
    transition: color 200ms ease;
  }

  output small {
    /* Keeps the line through the number off the sign. */
    display: inline-block;
    font-size: 13px;
    font-weight: 400;
    margin-left: 2px;
    color: var(--soft);
  }

  .boosted output {
    color: var(--hot-text);
  }

  .muted output {
    color: var(--soft);
    text-decoration: line-through;
  }

  .mute {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    width: 100%;
  }

  .mute[aria-pressed='true'] {
    background: color-mix(in srgb, var(--hot) 12%, var(--panel));
    border-color: var(--hot);
    color: var(--hot-text);
    font-weight: 600;
  }

  @media (prefers-reduced-motion: reduce) {
    .rail,
    .fill {
      transition: none;
    }

    canvas {
      transform: none !important;
    }

    .cap.knock,
    .zone.flash {
      animation: none;
    }
  }
</style>
