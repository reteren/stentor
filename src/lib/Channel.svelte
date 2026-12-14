<script lang="ts">
  import { programIcon, setMuted, setVolume, type Program } from './api'
  import { drag, MAX, step, Wheel } from './fader'

  let { program }: { program: Program } = $props()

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

  function move(next: number) {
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

<section class="channel" class:idle={!program.active} class:muted={program.muted} class:boosted>
  <header title={program.id}>
    <canvas use:icon={program.id} width="48" height="48" aria-hidden="true"></canvas>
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
        <i class="fill" style:height="{Math.min(percent, 100) / 2}%"></i>
        <i class="fill hot" style:height="{Math.max(percent - 100, 0) / 2}%"></i>
        <i class="unity"></i>
        <i class="cap" style:bottom="{volume * 50}%"></i>
      </div>
    </div>
  </div>

  <output>{percent}<small>%</small></output>
  <button type="button" aria-pressed={program.muted} onclick={() => setMuted(program.id, !program.muted)}>Mute</button>
</section>

<style>
  .channel {
    flex: 0 0 104px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 14px 10px 12px;
    border-right: 1px solid var(--line);
    min-height: 0;
  }

  header {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    width: 100%;
  }

  canvas {
    width: 32px;
    height: 32px;
  }

  h2 {
    margin: 0;
    height: 32px;
    width: 100%;
    font-size: 12px;
    line-height: 16px;
    font-weight: 400;
    text-align: center;
    overflow: hidden;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .idle canvas {
    opacity: 0.5;
  }

  .idle h2 {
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
    width: 30px;
    /* The ends of the travel, half a cap away from the edges. */
    margin: 13px 0;
    font: 11px/1 var(--digits);
    color: var(--soft);
  }

  .scale span {
    position: absolute;
    right: 4px;
    transform: translateY(50%);
  }

  .scale .unity {
    color: var(--text);
  }

  .scale .hot {
    color: var(--hot);
  }

  .throw {
    flex: 1;
    padding: 13px 0;
    margin-right: 10px;
    display: flex;
    justify-content: center;
    cursor: grab;
    touch-action: none;
    border-radius: 4px;
  }

  .throw:active {
    cursor: grabbing;
  }

  .throw:focus-visible,
  button:focus-visible {
    outline: 2px solid var(--text);
    outline-offset: -1px;
  }

  .track {
    position: relative;
    width: 6px;
    background: var(--slot);
  }

  .track i {
    position: absolute;
  }

  .fill {
    left: 0;
    width: 6px;
    bottom: 0;
    background: var(--accent);
  }

  .fill.hot {
    bottom: 50%;
    background: var(--hot);
  }

  .track .unity {
    left: -9px;
    width: 24px;
    height: 1px;
    bottom: 50%;
    background: var(--soft);
  }

  .cap {
    left: -17px;
    width: 40px;
    height: 26px;
    box-sizing: border-box;
    transform: translateY(50%);
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 3px;
  }

  .cap::after {
    content: '';
    position: absolute;
    left: 4px;
    right: 4px;
    top: 11px;
    height: 2px;
    background: var(--accent);
  }

  .boosted .cap::after {
    background: var(--hot);
  }

  .throw:hover .cap {
    border-color: var(--text);
  }

  .muted .fill,
  .muted .cap::after {
    background: var(--soft);
  }

  output {
    font: 600 24px/1 var(--digits);
    font-variant-numeric: tabular-nums;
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
    color: var(--hot);
  }

  .muted output {
    color: var(--soft);
    text-decoration: line-through;
  }

  button {
    width: 100%;
    height: 30px;
    font: inherit;
    font-size: 12px;
    color: var(--text);
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 4px;
  }

  button:hover {
    border-color: var(--text);
  }

  button[aria-pressed='true'] {
    background: var(--text);
    border-color: var(--text);
    color: var(--ground);
    font-weight: 600;
  }
</style>
