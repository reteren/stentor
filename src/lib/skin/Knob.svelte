<script lang="ts">
  import { px, url } from './skin.svelte'

  interface Props {
    label: string
    value: number
    min: number
    max: number
    step: number
    /** Words at the two ends of the scale, like L and R. */
    ends: [string, string]
    text: (value: number) => string
    change: (value: number) => void
    /** Frames of the knob strip; 0 draws a stand-in until the bitmap exists. */
    frames?: number
    /** Skin pixels of one frame. Small ones fit the settings. */
    size?: number
  }
  let { label, value, min, max, step, ends, text, change, frames = 0, size = 80 }: Props = $props()

  const SWEEP = 270

  const part = $derived((value - min) / (max - min))
  const frame = $derived(Math.round(part * (frames - 1)))
  const middle = $derived(min + (max - min) / 2)

  let grab: { y: number; value: number } | null = null

  function set(next: number) {
    const snapped = Math.round(next / step) * step
    const clamped = Math.min(max, Math.max(min, snapped))
    if (clamped !== value) change(clamped)
  }

  function down(event: PointerEvent) {
    if (event.button !== 0) return
    ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
    grab = { y: event.clientY, value }
  }

  function move(event: PointerEvent) {
    // 200 px of travel turn the knob from end to end; Shift is fine control.
    if (grab) set(grab.value + ((grab.y - event.clientY) / (event.shiftKey ? 800 : 200)) * (max - min))
  }

  function wheel(event: WheelEvent) {
    event.preventDefault()
    set(value - Math.sign(event.deltaY) * step)
  }

  function key(event: KeyboardEvent) {
    const by = { ArrowUp: step, ArrowRight: step, ArrowDown: -step, ArrowLeft: -step }[event.key]
    if (by !== undefined) set(value + by)
    else if (event.key === 'Home') set(min)
    else if (event.key === 'End') set(max)
    else return
    event.preventDefault()
  }
</script>

<div class="knob" class:small={size < 60} style:--size={px(size)}>
  <span class="label">{label}</span>
  <div
    class="dial"
    role="slider"
    tabindex="0"
    aria-label={label}
    aria-valuemin={min}
    aria-valuemax={max}
    aria-valuenow={value}
    aria-valuetext={text(value)}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={() => (grab = null)}
    onpointercancel={() => (grab = null)}
    onwheel={wheel}
    onkeydown={key}
    ondblclick={() => set(middle)}
  >
    <i class="ring" style:background-image={url('knob-ring')}></i>
    {#if frames}
      <i
        class="body"
        style:background-image={url('knob-strip')}
        style:background-size="100% {frames * 100}%"
        style:background-position-y="{(frame / (frames - 1)) * 100}%"
      ></i>
    {:else}
      <i class="body stand-in" style:transform="rotate({(part - 0.5) * SWEEP}deg)"></i>
    {/if}
  </div>
  <span class="ends"><span>{ends[0]}</span><b>{text(value)}</b><span>{ends[1]}</span></span>
</div>

<style>
  .knob {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    font-family: var(--pixel-font);
    font-size: 16px;
    line-height: 16px;
    color: var(--skin-text);
  }

  .dial {
    position: relative;
    width: var(--size);
    height: var(--size);
    cursor: ns-resize;
    touch-action: none;
  }

  .dial i {
    position: absolute;
    inset: 0;
    background-size: 100% 100%;
    image-rendering: pixelated;
  }

  .body {
    inset: 12.5%;
  }

  /* Until the rendered strip exists: a flat steel knob with a red line. */
  .stand-in {
    border-radius: 50%;
    background: #4a4646;
    box-shadow:
      inset 0 4px 0 #8c8686,
      inset 0 -4px 0 #1c1a1a,
      0 0 0 2px #120808;
  }

  .stand-in::after {
    content: '';
    position: absolute;
    left: calc(50% - 2px);
    top: 4px;
    width: 4px;
    height: 30%;
    background: var(--accent);
  }

  .dial:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .ends {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    width: var(--size);
    font-size: 16px;
    line-height: 16px;
    color: var(--skin-soft);
  }

  .small,
  .small .ends,
  .small .ends b {
    font-size: 13px;
    line-height: 14px;
  }

  /* Small knobs stand close together: only the value, no scale ends. */
  .small .ends {
    justify-content: center;
  }

  .small .ends span {
    display: none;
  }

  .ends b {
    font-weight: normal;
    color: var(--lcd-text);
    font-size: 16px;
  }
</style>
