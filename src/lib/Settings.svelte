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

<aside aria-label="Settings">
  <section>
    <h2>General</h2>

    <label for="default-device">Opens on</label>
    <DeviceSelect id="default-device" {devices} chosen={settings.device} choose={setDefaultDevice} />
    <p>The list above the faders changes the output only until you close the mixer.</p>

    <span class="label" id="hotkey-label">Hotkey</span>
    <button
      type="button"
      class="hotkey"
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
    padding: 18px 18px 22px;
    background: var(--panel);
    color: var(--text);
    border-radius: 12px;
  }

  aside :global(section + section) {
    margin-top: 30px;
  }

  aside :global(h2) {
    margin: 0 0 14px;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  aside :global(label),
  .label {
    display: block;
    margin-bottom: 6px;
    font-size: 13px;
  }

  aside :global(p) {
    margin: 7px 0 0;
    font-size: 12px;
    line-height: 17px;
    color: var(--soft);
  }

  aside .problem {
    color: var(--hot-text);
  }

  aside .label {
    margin-top: 18px;
  }

  .hotkey {
    width: 100%;
    height: 32px;
    text-align: left;
    padding: 0 10px;
    font: 13px var(--digits);
    color: var(--cap-text);
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 6px;
  }

  .hotkey:hover {
    border-color: var(--text);
  }

  .hotkey.recording {
    border-color: var(--cap-accent);
    box-shadow: inset 0 0 0 1px var(--cap-accent);
    animation: listen 1.2s ease-in-out infinite alternate;
  }

  @keyframes listen {
    to {
      border-color: var(--cap-edge);
      box-shadow: inset 0 0 0 1px transparent;
    }
  }

  /* Checkboxes are switches: they act at once, like a switch does. */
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
    position: relative;
    width: 36px;
    height: 20px;
    margin: 0;
    background: var(--slot);
    border-radius: 10px;
    cursor: pointer;
    transition: background-color 200ms ease;
  }

  aside :global(.check input::after) {
    content: '';
    position: absolute;
    top: 3px;
    left: 3px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--cap);
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.3);
    transition: translate 220ms var(--ease-out);
  }

  aside :global(.check input:checked) {
    background: var(--accent);
  }

  aside :global(.check input:checked::after) {
    translate: 16px 0;
  }

  aside :global(.check input:active::after) {
    width: 17px;
  }

  aside :global(.check input:checked:active::after) {
    translate: 13px 0;
  }
</style>
