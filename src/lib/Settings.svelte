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
    flex: 0 0 320px;
    box-sizing: border-box;
    overflow-y: auto;
    padding: 16px 18px 20px;
    background: var(--panel);
    color: var(--text);
    border-top: 1px solid var(--line);
    border-left: 1px solid var(--line);
  }

  /* No room for the faders beside it. */
  @media (max-width: 640px) {
    aside {
      flex: 1;
      border-left: 0;
    }
  }

  aside :global(section + section) {
    margin-top: 28px;
  }

  aside :global(h2) {
    margin: 0 0 12px;
    font-size: 16px;
    font-weight: 600;
  }

  aside :global(label),
  .label {
    display: block;
    margin-bottom: 5px;
    font-size: 13px;
  }

  aside :global(p) {
    margin: 6px 0 0;
    font-size: 12px;
    line-height: 16px;
    color: var(--soft);
  }

  aside .problem {
    color: var(--hot-text);
  }

  aside .label {
    margin-top: 16px;
  }

  .hotkey {
    width: 100%;
    text-align: left;
    padding: 0 10px;
  }

  .hotkey.recording {
    border-color: var(--cap-accent);
    box-shadow: inset 0 0 0 1px var(--cap-accent);
  }

  aside :global(.check) {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 16px 0 0;
  }

  aside :global(input[type='checkbox']) {
    width: 18px;
    height: 18px;
    margin: 0;
    accent-color: var(--accent);
  }

  .themes {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }

  aside .theme {
    position: relative;
    margin: 0;
    padding: 6px;
    min-width: 0;
    border: 1px solid var(--line);
    border-radius: 4px;
  }

  aside .theme:hover {
    border-color: var(--cap-edge);
  }

  aside .theme.chosen {
    border-color: var(--text);
    box-shadow: inset 0 0 0 1px var(--text);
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
    height: 18px;
    border: 1px solid var(--cap-edge);
  }

  .swatch i {
    flex: 1;
  }

  .name {
    display: block;
    margin-top: 5px;
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .colors {
    margin: 16px 0 10px;
  }

  aside .color {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 0;
    height: 34px;
  }

  input[type='color'] {
    width: 56px;
    height: 26px;
    padding: 2px;
    background: var(--cap);
    border: 1px solid var(--cap-edge);
    border-radius: 4px;
  }

  input[type='color']:hover,
  input[type='text']:hover {
    border-color: var(--text);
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
    border-radius: 4px;
    user-select: text;
  }
</style>
