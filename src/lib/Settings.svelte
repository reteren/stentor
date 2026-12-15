<script lang="ts">
  import {
    chooseTheme,
    deleteTheme,
    recordHotkey,
    renameTheme,
    setAutostart,
    setDefaultDevice,
    setHotkey,
    setThemeColor,
    type Device,
    type Program,
    type Settings,
    type ThemeColor,
  } from './api'
  import DeviceSelect from './DeviceSelect.svelte'
  import DuckingSettings from './DuckingSettings.svelte'

  let { settings, devices, programs }: { settings: Settings; devices: Device[]; programs: Program[] } = $props()

  const COLORS: [ThemeColor, string][] = [
    ['background', 'Background'],
    ['panel', 'Panel'],
    ['text', 'Text'],
    ['accent', 'Volume'],
    ['boost', 'Above 100 %'],
  ]

  /** The color under the hand. What comes back meanwhile is already old. */
  let picked = $state<{ which: ThemeColor; color: string } | null>(null)
  let frame = 0
  let deleting = $state(false)

  const name = $derived(settings.themes.find((t) => t.id === settings.theme)?.name ?? '')

  function pick(which: ThemeColor, color: string) {
    picked = { which, color }
    // One message per frame is enough.
    if (!frame) {
      frame = requestAnimationFrame(() => {
        frame = 0
        if (picked) setThemeColor(picked.which, picked.color, false)
      })
    }
  }

  async function keep(which: ThemeColor, color: string) {
    cancelAnimationFrame(frame)
    frame = 0
    await setThemeColor(which, color, true)
    picked = null
  }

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

  <DuckingSettings ducking={settings.ducking} names={settings.role_names} {programs} />

  <section>
    <h2>Theme</h2>
    <div class="themes" role="radiogroup" aria-label="Theme">
      {#each settings.themes as theme (theme.id)}
        <label class="theme" class:chosen={theme.id === settings.theme}>
          <input
            type="radio"
            name="theme"
            checked={theme.id === settings.theme}
            onchange={() => chooseTheme(theme.id)}
          />
          <span class="swatch" aria-hidden="true">
            {#each COLORS as [which] (which)}
              <i style:background={theme.colors[which]}></i>
            {/each}
          </span>
          <span class="name">{theme.name}</span>
        </label>
      {/each}
    </div>

    <div class="colors">
      {#each COLORS as [which, label] (which)}
        <label class="color">
          {label}
          <input
            type="color"
            value={picked?.which === which ? picked.color : settings.colors[which]}
            oninput={(event) => pick(which, event.currentTarget.value)}
            onchange={(event) => keep(which, event.currentTarget.value)}
          />
        </label>
      {/each}
    </div>

    {#if settings.own_theme}
      <label for="theme-name">Name</label>
      <div class="own">
        <input
          id="theme-name"
          type="text"
          maxlength="36"
          value={name}
          onchange={(event) => {
            const typed = event.currentTarget
            renameTheme(typed.value).then(() => (typed.value = name))
          }}
          onkeydown={(event) => event.key === 'Enter' && event.currentTarget.blur()}
        />
        <button
          type="button"
          onclick={() => {
            if (deleting) deleteTheme()
            deleting = !deleting
          }}
          onblur={() => (deleting = false)}
        >
          {deleting ? 'Really delete?' : 'Delete'}
        </button>
      </div>
    {:else}
      <p>Change a color to make your own copy of this theme.</p>
    {/if}
  </section>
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

  .themes {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }

  aside .theme {
    position: relative;
    margin: 0;
    padding: 7px;
    min-width: 0;
    border-radius: 8px;
    background: var(--hover-panel);
    box-shadow: inset 0 0 0 1px transparent;
    cursor: pointer;
    transition:
      box-shadow 160ms ease,
      transform 140ms var(--ease-out);
  }

  aside .theme:hover {
    box-shadow: inset 0 0 0 1px var(--cap-edge);
  }

  aside .theme:active {
    transform: scale(0.97);
  }

  aside .theme.chosen {
    box-shadow: inset 0 0 0 2px var(--text);
  }

  .theme:has(:focus-visible) {
    outline: 2px solid var(--text);
    outline-offset: 2px;
  }

  .theme input {
    position: absolute;
    opacity: 0;
  }

  .swatch {
    display: flex;
    height: 22px;
    overflow: hidden;
    border-radius: 4px;
  }

  .swatch i {
    flex: 1;
  }

  .name {
    display: block;
    margin-top: 6px;
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .colors {
    margin: 18px 0 10px;
  }

  aside .color {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 0;
    height: 36px;
  }

  input[type='color'] {
    width: 56px;
    height: 26px;
    padding: 0;
    background: transparent;
    border: 0;
    border-radius: 6px;
    cursor: pointer;
    transition: transform 140ms var(--ease-out);
  }

  input[type='color']::-webkit-color-swatch-wrapper {
    padding: 0;
  }

  input[type='color']::-webkit-color-swatch {
    border: 1px solid var(--cap-edge);
    border-radius: 6px;
  }

  input[type='color']:hover {
    transform: scale(1.05);
  }

  .own {
    display: flex;
    gap: 6px;
  }

  input[type='text'] {
    flex: 1;
    min-width: 0;
    height: 30px;
    box-sizing: border-box;
    padding: 0 8px;
    font: inherit;
    font-size: 13px;
    color: var(--cap-text);
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 6px;
    user-select: text;
  }

  input[type='text']:hover {
    border-color: var(--text);
  }
</style>
