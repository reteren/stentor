<script lang="ts">
  import { nine, px, url } from './skin.svelte'

  interface Props {
    label: string
    /** Read by screen readers. */
    name: string
    color: string
    /** dB, −RANGE..+RANGE */
    gain: number
    change: (gain: number) => void
  }
  let { label, name, color, gain, change }: Props = $props()

  const RANGE = 18
  /** Skin pixels: travel of the cap and its size. */
  const TRACK = 60
  const CAP = { w: 10, h: 8 }

  let slot: HTMLElement
  let grab: { y: number; gain: number } | null = null

  function set(next: number) {
    const clamped = Math.min(RANGE, Math.max(-RANGE, Math.round(next)))
    if (clamped !== gain) change(clamped)
  }

  function down(event: PointerEvent) {
    if (event.button !== 0) return
    slot.setPointerCapture(event.pointerId)
    grab = { y: event.clientY, gain }
  }

  function move(event: PointerEvent) {
    if (grab) set(grab.gain + ((grab.y - event.clientY) / slot.clientHeight) * RANGE * 2)
  }

  function key(event: KeyboardEvent) {
    const by = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: 3, PageDown: -3 }[event.key]
    if (by === undefined) return
    set(gain + by)
    event.preventDefault()
  }
</script>

<div class="band">
  <div
    class="slot"
    bind:this={slot}
    style={nine('eq-slot')}
    style:height={px(TRACK + CAP.h)}
    role="slider"
    tabindex="0"
    aria-label={name}
    aria-orientation="vertical"
    aria-valuemin={-RANGE}
    aria-valuemax={RANGE}
    aria-valuenow={gain}
    aria-valuetext="{gain > 0 ? '+' : ''}{gain} dB"
    onpointerdown={down}
    onpointermove={move}
    onpointerup={() => (grab = null)}
    onpointercancel={() => (grab = null)}
    onwheel={(event) => (event.preventDefault(), set(gain - Math.sign(event.deltaY)))}
    onkeydown={key}
    ondblclick={() => set(0)}
  >
    <i
      class="cap"
      style:background-image={url('eq-cap')}
      style:width={px(CAP.w)}
      style:height={px(CAP.h)}
      style:top={px(Math.round(((RANGE - gain) / (RANGE * 2)) * TRACK))}
    ></i>
  </div>
  <span style:color={color}>{label}</span>
</div>

<style>
  .band {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    font: 16px/16px var(--pixel-font);
    color: var(--skin-soft);
  }

  .slot {
    position: relative;
    width: 16px;
    cursor: ns-resize;
    touch-action: none;
  }

  .slot:focus-visible {
    outline: 2px solid var(--focus);
  }

  .cap {
    position: absolute;
    /* The cap is wider than the slot and ignores its border. */
    left: 50%;
    translate: -50% -4px;
    background-size: 100% 100%;
    image-rendering: pixelated;
  }
</style>
