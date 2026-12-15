<script lang="ts">
  import {
    recordHotkey,
    setAutostart,
    setDefaultDevice,
    setHotkey,
    type Device,
    type Program,
    type Settings,
  } from './api'
  import ColorPicker from './ColorPicker.svelte'
  import DeviceSelect from './DeviceSelect.svelte'
  import DuckingSettings from './DuckingSettings.svelte'
  import { url } from './skin/skin.svelte'

  let { settings, devices, programs }: { settings: Settings; devices: Device[]; programs: Program[] } = $props()

  function record(event: KeyboardEvent) {
    if (!settings.recording) return
    event.preventDefault()
    event.stopPropagation()
    if (event.key === 'Escape') recordHotkey(false)
    else if (!event.repeat && !['Control', 'Alt', 'AltGraph', 'Shift', 'Meta'].includes(event.key)) {
      setHotkey({
        ctrl: event.ctrlKey,
        alt: event.altKey,
        shift: event.shiftKey,
        win: event.metaKey,
        code: event.code,
      })
    }
  }
</script>

<!-- The skin's bitmaps reach the CSS below as variables: they change with the main color. -->
<aside
  aria-label="Settings"
  style:--plate={url('settings-plate')}
  style:--lcd={url('lcd-bezel')}
  style:--button={url('button')}
  style:--button-hover={url('button-hover')}
  style:--lit={url('button-lit')}
>
  <section>
    <h2>General</h2>

    <label for="default-device">Opens on</label>
    <DeviceSelect id="default-device" {devices} chosen={settings.device} choose={setDefaultDevice} />
    <p>The list above the faders changes the output only until you close the mixer.</p>

    <span class="label" id="hotkey-label">Hotkey</span>
    <button
      type="button"
      class="hotkey field"
      class:recording={settings.recording}
      aria-labelledby="hotkey-label hotkey"
      id="hotkey"
      onclick={() => recordHotkey(!settings.recording)}
      onkeydown={record}
      onblur={() => settings.recording && recordHotkey(false)}
    >
      {settings.recording ? 'Press the new keys' : settings.hotkey}
    </button>
    {#if settings.hotkey_problem}
      <p class="problem" role="status">{settings.hotkey_problem}</p>
    {:else if settings.recording}
      <p>Esc keeps {settings.hotkey}.</p>
    {/if}

    <label class="check">
      <input
        type="checkbox"
        checked={settings.autostart}
        onchange={(event) => setAutostart(event.currentTarget.checked)}
      />
      Start with Windows
    </label>
  </section>

  <ColorPicker color={settings.color} drawn={settings.drawn_color} />

  <DuckingSettings ducking={settings.ducking} names={settings.role_names} {programs} />

</aside>

<style>
  aside {
    flex: 1;
    box-sizing: border-box;
    overflow-y: auto;
    padding: 16px 16px 22px;
    /* The red plate of the bays, in the main color. */
    background: var(--plate) 0 0 / 256px 208px;
    image-rendering: pixelated;
    color: var(--text);
    font-size: 13px;
  }

  aside :global(section + section) {
    margin-top: 28px;
  }

  aside :global(h2) {
    margin: 0 0 14px;
    padding-bottom: 6px;
    border-bottom: 2px solid #10110f;
    font-size: 16px;
    font-weight: normal;
    line-height: 16px;
    letter-spacing: 2px;
    text-transform: uppercase;
  }

  aside :global(label),
  .label {
    display: block;
    margin-bottom: 6px;
  }

  aside :global(p) {
    margin: 7px 0 0;
    font-size: 12px;
    line-height: 17px;
    color: var(--skin-soft);
  }

  aside .problem {
    color: var(--hot-text);
  }

  aside .label {
    margin-top: 18px;
  }

  /* Lists and text fields are small LCDs, like the device list in the title. */
  aside :global(select),
  aside :global(.field) {
    appearance: none;
    box-sizing: border-box;
    height: 32px;
    padding: 0 4px;
    border-style: solid;
    border-width: 6px 8px;
    border-image: var(--lcd) 3 4 3 4 fill round;
    border-radius: 0;
    background: none;
    outline: none;
    font: 13px/14px var(--pixel-font);
    color: var(--lcd-text);
    text-transform: uppercase;
    cursor: pointer;
  }

  aside :global(option) {
    background: var(--list);
    color: var(--hot-text);
  }

  aside :global(button:not(.field)) {
    box-sizing: border-box;
    height: 30px;
    padding: 0 6px;
    border-style: solid;
    border-width: 8px 10px;
    border-image: var(--button) 4 5 4 5 fill round;
    border-radius: 0;
    background: none;
    font: 13px/10px var(--pixel-font);
    color: var(--button-text);
    text-transform: uppercase;
    cursor: pointer;
  }

  aside :global(button:not(.field):hover:enabled) {
    border-image-source: var(--button-hover);
  }

  aside :global(button:not(.field):active:enabled) {
    translate: 0 2px;
  }

  aside :global(button:disabled) {
    opacity: 0.45;
    cursor: default;
  }

  aside :global(:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .hotkey {
    width: 100%;
    text-align: left;
  }

  .hotkey.recording {
    animation: listen 0.6s steps(2) infinite;
  }

  @keyframes listen {
    to {
      color: transparent;
    }
  }

  /* Switches are lit buttons, like ON over the equalizer. */
  aside :global(.check) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 18px 0 0;
    cursor: pointer;
  }

  aside :global(.check input) {
    appearance: none;
    order: 2;
    flex: none;
    box-sizing: border-box;
    width: 58px;
    height: 26px;
    margin: 0;
    border-style: solid;
    border-width: 8px 10px;
    border-image: var(--button) 4 5 4 5 fill round;
    cursor: pointer;
  }

  aside :global(.check input:checked) {
    border-image-source: var(--lit);
  }

  aside :global(.check input::after) {
    content: 'OFF';
    display: block;
    font: 13px/10px var(--pixel-font);
    text-align: center;
    color: var(--button-text);
  }

  aside :global(.check input:checked::after) {
    content: 'ON';
    color: var(--text);
  }

  /* Sliders: a groove and a steel cap with the light in it, like the faders. */
  aside :global(input[type='range']:not(.hue)) {
    appearance: none;
    height: 20px;
    margin: 4px 0 0;
    background: transparent;
    cursor: pointer;
  }

  aside :global(input[type='range']::-webkit-slider-runnable-track) {
    height: 8px;
    border-radius: 0;
    background: var(--track);
    box-shadow:
      inset 2px 2px 0 var(--track-dark),
      inset -2px -2px 0 var(--track-light);
  }

  aside :global(input[type='range']::-webkit-slider-thumb) {
    appearance: none;
    width: 12px;
    height: 20px;
    margin-top: -6px;
    border: 0;
    border-radius: 0;
    background:
      linear-gradient(var(--accent), var(--accent)) center / 4px 8px no-repeat,
      #87827d;
    box-shadow:
      inset 2px 2px 0 #d3cfcb,
      inset -2px -2px 0 #3d3a37,
      0 0 0 2px #10110f;
  }
</style>
