<script lang="ts">
  import { getMaster, setMaster, type Master } from '../api'
  import { nine, url } from './skin.svelte'

  /** The device whose volume this is; `null` is the Windows default. */
  let { device }: { device: string | null } = $props()

  let master = $state<Master | null>(null)
  let held = $state<number | null>(null)
  let slot: HTMLElement
  let grab = { y: 0, volume: 0 }
  let frame = 0

  // Windows may change it too (keyboard keys, the tray flyout): read it while the bay is shown.
  $effect(() => {
    const id = device
    let stop = false
    const read = () =>
      getMaster(id).then((next) => {
        if (!stop) master = next
      })
    read()
    const timer = setInterval(read, 66)
    return () => {
      stop = true
      clearInterval(timer)
    }
  })

  const volume = $derived(held ?? master?.volume ?? 0)
  const muted = $derived(master?.muted ?? false)

  function set(next: number) {
    held = Math.min(1, Math.max(0, Math.round(next * 100) / 100))
    if (!frame) {
      frame = requestAnimationFrame(() => {
        frame = 0
        if (held !== null) setMaster(device, held, muted)
      })
    }
  }

  function down(event: PointerEvent) {
    if (event.button !== 0) return
    slot.setPointerCapture(event.pointerId)
    grab = { y: event.clientY, volume }
  }

  function drags(event: PointerEvent) {
    if (slot.hasPointerCapture(event.pointerId)) set(grab.volume + (grab.y - event.clientY) / slot.clientHeight)
  }

  function up() {
    setTimeout(() => (held = null), 300)
  }

  function key(event: KeyboardEvent) {
    const by = { ArrowUp: 0.02, ArrowRight: 0.02, ArrowDown: -0.02, ArrowLeft: -0.02, PageUp: 0.1, PageDown: -0.1 }[
      event.key
    ]
    if (by === undefined) return
    set(volume + by)
    up()
    event.preventDefault()
  }
</script>

<!-- The frame branches down from its top edge, walls off this bay and runs into the divider. -->
<div class="bay">
  <i class="top" style:background-image={url('master-bay-top')}></i>
  <i class="mid" style:background-image={url('master-bay-mid')}></i>
  <i class="bottom" style:background-image={url('master-bay-bottom')}></i>
  <div class="lane" class:muted data-tauri-drag-region="false">
    <span class="name">MASTER</span>
    <div class="fader">
      <div
        class="slot"
        bind:this={slot}
        style={nine('fader-slot')}
        role="slider"
        tabindex="0"
        aria-label="Device volume"
        aria-orientation="vertical"
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={Math.round(volume * 100)}
        onpointerdown={down}
        onpointermove={drags}
        onpointerup={up}
        onpointercancel={up}
        onwheel={(event) => (event.preventDefault(), set(volume - Math.sign(event.deltaY) * 0.02), up())}
        onkeydown={key}
      >
        <i class="cap" style:background-image={url('fader-cap')} style:top="{(1 - volume) * 100}%"></i>
      </div>
      <div class="meter" style={nine('meter-slot')}>
        <i class="led" style:height="{(muted ? 0 : (master?.peak ?? 0)) * 100}%"></i>
      </div>
    </div>
    <output class="lcd" style={nine('lcd-bezel')}>{Math.round(volume * 100)}%</output>
    <button
      type="button"
      class="skin-button"
      style={nine(muted ? 'button-lit' : 'button', 'button')}
      aria-pressed={muted}
      onclick={() => setMaster(device, volume, !muted)}
    >
      MUTE
    </button>
  </div>
</div>

<style>
  .bay {
    position: absolute;
    left: 56px;
    top: 0;
    /* Down into the divider, which lies over the bay's last hoses. */
    bottom: -56px;
    width: 152px;
    /* Its last hoses bend over the divider, so it lies above it. */
    z-index: 3;
    display: flex;
    flex-direction: column;
    font-family: var(--pixel-font);
  }

  .bay > i {
    flex: none;
    background-size: 152px auto;
    image-rendering: pixelated;
  }

  .top {
    height: 100px;
  }

  .mid {
    flex: 1 !important;
    background-size: 152px 64px !important;
    background-repeat: repeat-y;
  }

  .bottom {
    height: 80px;
  }

  /* The free lane between the two hose walls. */
  .lane {
    position: absolute;
    left: 32px;
    width: 88px;
    top: 52px;
    bottom: 120px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }

  .name {
    height: 20px;
    font-size: 16px;
    line-height: 20px;
    color: var(--skin-text);
  }

  .fader {
    flex: 1;
    display: flex;
    gap: 12px;
    margin-top: 6px;
    min-height: 0;
  }

  .slot {
    position: relative;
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

  .led {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    background: repeating-linear-gradient(to top, var(--led) 0 4px, var(--led-off) 4px 6px);
  }

  .lcd {
    width: 86px;
    height: 26px;
    font-size: 16px;
    line-height: 14px;
    text-align: center;
    color: var(--lcd-text);
  }

  .muted .lcd {
    text-decoration: line-through;
    color: var(--off-text);
  }
</style>
