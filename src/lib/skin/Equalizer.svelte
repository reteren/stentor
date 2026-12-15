<script lang="ts">
  import EqBand from './EqBand.svelte'
  import { eqCurve, type Band, type Effects } from '../api'
  import { color, nine, PIXEL, px } from './skin.svelte'

  interface Props {
    /** The program it acts on. */
    name: string
    effects: Effects
    setOn: (on: boolean) => void
    setBand: (index: number, band: Band) => void
    /** Every band back to where it started. */
    reset: () => void
  }
  let { name, effects, setOn, setBand, reset: resetAll }: Props = $props()

  const on = $derived(effects.on)
  const bands = $derived(effects.bands)

  /** Skin pixels of the wave area. */
  const W = 150
  const H = 84
  const LOW = 20
  const HIGH = 20000
  const RANGE = 18
  const MARKS = [50, 100, 200, 500, 1000, 2000, 5000, 10000]
  const COLORS = ['#ff4a3a', '#ffb03a', '#e8e040', '#60e060', '#40c8f0', '#8a7aff', '#ff70d0']

  const xOf = (freq: number) => (Math.log(freq / LOW) / Math.log(HIGH / LOW)) * (W - 1)
  const freqOf = (x: number) => LOW * Math.pow(HIGH / LOW, Math.min(W - 1, Math.max(0, x)) / (W - 1))
  const yOf = (gain: number) => (H - 1) / 2 - (gain / RANGE) * ((H - 1) / 2 - 3)
  const gainOf = (y: number) => Math.max(-RANGE, Math.min(RANGE, (((H - 1) / 2 - y) / ((H - 1) / 2 - 3)) * RANGE))
  const hz = (freq: number) => (freq >= 1000 ? `${+(freq / 1000).toFixed(freq >= 10000 ? 0 : 1)}K` : `${Math.round(freq)}`)

  let canvas: HTMLCanvasElement
  let held = $state<number | null>(null)
  let hover = $state<number | null>(null)

  /** What the filters really do, in dB for every column. Shown dimmed while switched off. */
  let curve = $state<number[]>(new Array(W).fill(0))
  let asked = 0
  $effect(() => {
    const mine = ++asked
    eqCurve({ ...effects, on: true }, W).then((next) => {
      // Answers can overtake each other while a point is dragged.
      if (mine === asked) curve = next
    })
  })

  $effect(() => {
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    ctx.clearRect(0, 0, W, H)
    // Grid: dotted lines at the marked frequencies and at 0 dB.
    ctx.fillStyle = color('graph-grid')
    for (const mark of MARKS) for (let y = 0; y < H; y += 2) ctx.fillRect(Math.round(xOf(mark)), y, 1, 1)
    for (const db of [-12, -6, 6, 12]) for (let x = 0; x < W; x += 2) ctx.fillRect(x, Math.round(yOf(db)), 1, 1)
    ctx.fillStyle = color('graph-zero')
    for (let x = 0; x < W; x++) ctx.fillRect(x, Math.round(yOf(0)), 1, 1)
    // The curve, filled down to 0 dB, one skin pixel per column.
    const zero = Math.round(yOf(0))
    let last = Math.round(yOf(curve[0] ?? 0))
    for (let x = 0; x < W; x++) {
      const y = Math.round(Math.min(H - 1, Math.max(0, yOf(curve[x] ?? 0))))
      ctx.fillStyle = color(on ? 'accent' : 'curve-off')
      ctx.globalAlpha = 0.22
      ctx.fillRect(x, Math.min(y, zero), 1, Math.abs(zero - y))
      ctx.globalAlpha = 1
      for (let fill = Math.min(y, last); fill <= Math.max(y, last); fill++) ctx.fillRect(x, fill, 1, 1)
      last = y
    }
  })

  /** Skin pixel under the pointer. */
  function at(event: PointerEvent | MouseEvent) {
    const box = canvas.getBoundingClientRect()
    return { x: (event.clientX - box.left) / PIXEL, y: (event.clientY - box.top) / PIXEL }
  }

  function nearest(event: PointerEvent | MouseEvent): number | null {
    const p = at(event)
    let best: number | null = null
    let bestDistance = 7
    bands.forEach((band, i) => {
      const distance = Math.hypot(xOf(band.freq) - p.x, yOf(band.gain) - p.y)
      if (distance < bestDistance) {
        best = i
        bestDistance = distance
      }
    })
    return best
  }

  function down(event: PointerEvent) {
    if (event.button !== 0) return
    held = nearest(event)
    if (held !== null) canvas.setPointerCapture(event.pointerId)
  }

  function move(event: PointerEvent) {
    if (held === null) {
      hover = nearest(event)
      return
    }
    const p = at(event)
    setBand(held, { freq: Math.round(freqOf(p.x)), gain: Math.round(gainOf(p.y) * 2) / 2 })
  }

  function reset(event: MouseEvent) {
    const i = nearest(event)
    const band = i === null ? undefined : bands[i]
    if (i !== null && band) setBand(i, { ...band, gain: 0 })
  }
</script>

<section class="eq">
  <header>
    <span class="lcd" style={nine('lcd-bezel')}>{name}</span>
    <button type="button" class="skin-button" style={nine(on ? 'button-lit' : 'button', 'button')} aria-pressed={on} onclick={() => setOn(!on)}>
      ON
    </button>
    <span class="grow"></span>
    <button type="button" class="skin-button" style={nine('button')} onclick={resetAll}>RESET</button>
  </header>

  <div class="work">
    <div class="graph" style={nine('eq-graph-bezel')}>
      <div class="area" style:width={px(W)} style:height={px(H)}>
        <canvas
          bind:this={canvas}
          width={W}
          height={H}
          class:grab={hover !== null || held !== null}
          aria-label="Equalizer curve: drag the numbered points"
          onpointerdown={down}
          onpointermove={move}
          onpointerup={() => (held = null)}
          onpointercancel={() => (held = null)}
          onpointerleave={() => held === null && (hover = null)}
          ondblclick={reset}
        ></canvas>
        {#each bands as band, i (i)}
          <span
            class="point"
            class:active={held === i || hover === i}
            style:left={px(Math.round(xOf(band.freq)))}
            style:top={px(Math.round(yOf(band.gain)))}
            style:--color={COLORS[i]}
          >
            <!-- A ring drawn pixel by pixel: no smoothing, like the rest of the skin. -->
            <svg viewBox="0 0 8 8" shape-rendering="crispEdges" aria-hidden="true">
              <path class="fill" d="M2 1h4v1h1v4h-1v1h-4v-1h-1v-4h1z" />
              <path class="ring" d="M2 0h4v1h-4zM1 1h1v1h-1zM6 1h1v1h-1zM0 2h1v4h-1zM7 2h1v4h-1zM1 6h1v1h-1zM6 6h1v1h-1zM2 7h4v1h-4z" />
            </svg>
            <b>{i + 1}</b>
          </span>
        {/each}
        {#each MARKS as mark (mark)}
          <span class="mark" style:left={px(Math.round(xOf(mark)))}>{hz(mark)}</span>
        {/each}
      </div>
    </div>

    <div class="bands">
      {#each bands as band, i (i)}
        <EqBand label={`${i + 1}`} color={COLORS[i] ?? "#ff4a3a"} name="Band {i + 1}, {hz(band.freq)} Hz" gain={band.gain} change={(gain) => setBand(i, { ...band, gain })} />
      {/each}
    </div>
  </div>
</section>

<style>
  .eq {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-family: var(--pixel-font);
  }

  header {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .grow {
    flex: 1;
  }

  .lcd {
    min-width: 120px;
    height: 26px;
    padding: 0 4px;
    font-size: 16px;
    line-height: 14px;
    color: var(--lcd-text);
  }

  .work {
    display: flex;
    gap: 10px;
    align-items: flex-start;
  }

  .graph {
    line-height: 0;
    background: var(--graph);
    background-clip: padding-box;
  }

  .area {
    position: relative;
    overflow: hidden;
  }

  canvas {
    display: block;
    width: 100%;
    height: 100%;
    image-rendering: pixelated;
    cursor: crosshair;
    touch-action: none;
  }

  canvas.grab {
    cursor: move;
  }

  /* A numbered dot on the curve, as in FL's Parametric EQ 2: a pixel circle. */
  .point {
    position: absolute;
    width: 16px;
    height: 16px;
    translate: -50% -50%;
    color: var(--color);
    font: 8px/16px var(--pixel-font);
    text-align: center;
    pointer-events: none;
  }

  .point svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  .point .fill {
    fill: var(--graph);
  }

  .point .ring {
    fill: var(--color);
  }

  .point b {
    position: relative;
    font-weight: normal;
  }

  .point.active .fill {
    fill: var(--color);
  }

  .point.active {
    color: var(--graph);
  }

  .mark {
    position: absolute;
    bottom: 2px;
    translate: -50% 0;
    font: 8px/8px var(--pixel-font);
    color: var(--off-text);
    pointer-events: none;
  }

  .bands {
    display: flex;
    gap: 6px;
  }
</style>
