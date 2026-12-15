<script lang="ts">
  import EqBand from './EqBand.svelte'
  import { nine, px } from './skin'

  interface Props {
    /** The program it acts on. */
    name: string
    on: boolean
    /** dB per band, the same order as BANDS. */
    gains: number[]
    setOn: (on: boolean) => void
    setGain: (band: number, gain: number) => void
  }
  let { name, on, gains, setOn, setGain }: Props = $props()

  const BANDS = ['60', '150', '400', '1K', '2.4K', '6K', '15K']
  /** Skin pixels of the curve display. */
  const GRAPH = { w: 170, h: 24 }

  let canvas: HTMLCanvasElement

  /** The curve through the band points, one skin pixel at a time: no smoothing, like the old skins. */
  $effect(() => {
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    const { w, h } = GRAPH
    ctx.clearRect(0, 0, w, h)
    ctx.fillStyle = '#4a0e0e'
    for (let x = 0; x < w; x += 2) ctx.fillRect(x, h / 2, 1, 1)
    const points = gains.map((g, i) => ({ x: (i / (gains.length - 1)) * (w - 1), y: h / 2 - (g / 12) * (h / 2 - 2) }))
    const y = (i: number) => points[Math.min(points.length - 1, Math.max(0, i))]?.y ?? h / 2
    const at = (x: number) => {
      const step = (w - 1) / (points.length - 1)
      const i = Math.min(points.length - 2, Math.floor(x / step))
      const t = (x - i * step) / step
      const [p0, p1, p2, p3] = [y(i - 1), y(i), y(i + 1), y(i + 2)]
      // Catmull-Rom through the band points.
      return 0.5 * (2 * p1 + (p2 - p0) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t + (3 * p1 - p0 - 3 * p2 + p3) * t * t * t)
    }
    ctx.fillStyle = on ? '#ff3a2a' : '#7a2a24'
    let last = Math.round(at(0))
    for (let x = 0; x < w; x++) {
      const y = Math.round(Math.min(h - 1, Math.max(0, at(x))))
      // Fill the gap to the previous column so steep parts stay one line.
      for (let fill = Math.min(y, last); fill <= Math.max(y, last); fill++) ctx.fillRect(x, fill, 1, 1)
      last = y
    }
  })
</script>

<section class="eq">
  <header>
    <span class="lcd" style={nine('lcd-bezel')}>{name}</span>
    <button type="button" class="skin-button" style={nine(on ? 'button-lit' : 'button', 'button')} aria-pressed={on} onclick={() => setOn(!on)}>
      ON
    </button>
    <span class="grow"></span>
    <button type="button" class="skin-button" style={nine('button')}>PRESETS</button>
  </header>
  <div class="graph" style={nine('eq-graph-bezel', 'lcd-bezel')}>
    <canvas bind:this={canvas} width={GRAPH.w} height={GRAPH.h} style:width={px(GRAPH.w)} style:height={px(GRAPH.h)}></canvas>
  </div>
  <div class="bands" style:width={px(GRAPH.w + 8)}>
    {#each BANDS as label, i (label)}
      <EqBand {label} gain={gains[i] ?? 0} change={(gain) => setGain(i, gain)} />
    {/each}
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

  .graph {
    align-self: flex-start;
    line-height: 0;
  }

  canvas {
    image-rendering: pixelated;
  }

  .bands {
    display: flex;
    justify-content: space-between;
  }
</style>
