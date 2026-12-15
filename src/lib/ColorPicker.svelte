<script lang="ts">
  import { setColor } from './api'

  /** The main color of the skin, and the one it was drawn in. */
  let { color, drawn }: { color: string; drawn: string } = $props()

  interface Hsv {
    /** 0..360 */
    h: number
    /** 0..1 */
    s: number
    v: number
  }

  function toHex({ h, s, v }: Hsv): string {
    const part = (n: number) => {
      const k = (n + h / 60) % 6
      return Math.round((v - v * s * Math.max(0, Math.min(k, 4 - k, 1))) * 255)
        .toString(16)
        .padStart(2, '0')
    }
    return `#${part(5)}${part(3)}${part(1)}`
  }

  function toHsv(hex: string, hue: number): Hsv {
    const [r = 0, g = 0, b = 0] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
    const v = Math.max(r, g, b)
    const range = v - Math.min(r, g, b)
    // Gray has no hue of its own: the strip stays where it was.
    if (range === 0) return { h: hue, s: 0, v }
    const h = v === r ? (g - b) / range : v === g ? (b - r) / range + 2 : (r - g) / range + 4
    return { h: (h * 60 + 360) % 360, s: range / v, v }
  }

  // Kept apart from `color`: black and gray forget the hue the hand is on.
  // svelte-ignore state_referenced_locally
  let at = $state<Hsv>(toHsv(color, 0))
  /** The last color sent. Older ones still come back while the hand moves. */
  let sent: string | null = null
  let typed = $state<string | null>(null)
  let field: HTMLElement
  let dragging = false
  let frame = 0

  const shown = $derived(toHex(at))

  $effect(() => {
    if (color === sent) sent = null
    else if (sent === null && color !== toHex(at)) at = toHsv(color, at.h)
  })

  function move(next: Partial<Hsv>) {
    at = { ...at, ...next }
    typed = null
    frame ||= requestAnimationFrame(() => {
      frame = 0
      send(false)
    })
  }

  function send(last: boolean) {
    sent = toHex(at)
    setColor(sent, last)
  }

  /** The hand rests: saved now. */
  function keep() {
    cancelAnimationFrame(frame)
    frame = 0
    send(true)
  }

  function point(event: PointerEvent) {
    const box = field.getBoundingClientRect()
    const part = (value: number) => Math.min(1, Math.max(0, value))
    move({ s: part((event.clientX - box.left) / box.width), v: 1 - part((event.clientY - box.top) / box.height) })
  }

  function down(event: PointerEvent) {
    if (event.button !== 0) return
    field.setPointerCapture(event.pointerId)
    dragging = true
    point(event)
  }

  function up() {
    if (!dragging) return
    dragging = false
    keep()
  }

  function key(event: KeyboardEvent) {
    const by = { ArrowUp: [0, 0.02], ArrowDown: [0, -0.02], ArrowRight: [0.02, 0], ArrowLeft: [-0.02, 0] }[event.key]
    if (!by) return
    event.preventDefault()
    const part = (value: number) => Math.min(1, Math.max(0, value))
    move({ s: part(at.s + (by[0] ?? 0)), v: part(at.v + (by[1] ?? 0)) })
    keep()
  }

  function set(hex: string) {
    at = toHsv(hex, at.h)
    keep()
  }

  function type(text: string) {
    typed = text
    const hex = text.trim().replace(/^#?/, '#').toLowerCase()
    if (/^#[0-9a-f]{6}$/.test(hex)) set(hex)
  }
</script>

<section>
  <h2>Color</h2>
  <div
    class="field"
    bind:this={field}
    style:--hue={at.h}
    role="slider"
    tabindex="0"
    aria-label="Shade"
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={Math.round(at.v * 100)}
    aria-valuetext={shown}
    onpointerdown={down}
    onpointermove={(event) => dragging && point(event)}
    onpointerup={up}
    onpointercancel={up}
    onkeydown={key}
  >
    <i style:left="{at.s * 100}%" style:top="{(1 - at.v) * 100}%" style:background={shown}></i>
  </div>
  <input
    class="hue"
    type="range"
    min="0"
    max="359"
    aria-label="Hue"
    value={at.h}
    oninput={(event) => move({ h: event.currentTarget.valueAsNumber })}
    onchange={keep}
  />
  <div class="row">
    <i class="sample" style:background={shown}></i>
    <input
      class="hex"
      aria-label="Hex color"
      maxlength="7"
      spellcheck="false"
      autocomplete="off"
      value={typed ?? shown}
      oninput={(event) => type(event.currentTarget.value)}
      onblur={() => (typed = null)}
    />
    <button type="button" disabled={color === drawn} onclick={() => set(drawn)}>Reset</button>
  </div>
  <p>Cables, panels, lights and blood follow this color.</p>
</section>

<style>
  .field {
    position: relative;
    height: 132px;
    background:
      linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, hsl(var(--hue) 100% 50%));
    box-shadow: 0 0 0 2px var(--slot);
    cursor: crosshair;
    touch-action: none;
  }

  .field i {
    position: absolute;
    width: 8px;
    height: 8px;
    translate: -50% -50%;
    box-shadow:
      0 0 0 2px #fff,
      0 0 0 4px #000;
    pointer-events: none;
  }

  .field:focus-visible,
  .hue:focus-visible,
  .hex:focus-visible,
  button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 3px;
  }

  .hue {
    appearance: none;
    display: block;
    width: 100%;
    height: 16px;
    margin: 14px 0;
    background: linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00);
    box-shadow: 0 0 0 2px var(--slot);
    cursor: pointer;
  }

  .hue::-webkit-slider-thumb {
    appearance: none;
    width: 8px;
    height: 20px;
    background: #fff;
    box-shadow: 0 0 0 2px #000;
  }

  .row {
    display: flex;
    gap: 8px;
  }

  .sample {
    flex: none;
    width: 32px;
    box-shadow: inset 0 0 0 2px var(--slot);
  }

  .hex,
  button {
    height: 32px;
    box-sizing: border-box;
    font: 13px var(--digits);
    color: var(--cap-text);
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 6px;
  }

  .hex {
    flex: 1;
    min-width: 0;
    padding: 0 10px;
    text-transform: uppercase;
    user-select: text;
  }

  button {
    padding: 0 12px;
    cursor: pointer;
  }

  .hex:hover,
  button:hover:enabled {
    border-color: var(--text);
  }

  button:disabled {
    color: var(--off-text);
    cursor: default;
  }
</style>
