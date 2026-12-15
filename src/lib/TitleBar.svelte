<script lang="ts">
  import {
    closeWindow,
    isMaximized,
    minimizeWindow,
    openSettings,
    selectDevice,
    toggleMaximized,
    watchResize,
    type Device,
  } from './api'
  import DeviceSelect from './DeviceSelect.svelte'
  import Icon from './Icon.svelte'

  interface Props {
    devices: Device[]
    chosen: string | null
    hotkey: string
    settingsOpen: boolean
  }
  let { devices, chosen, hotkey, settingsOpen }: Props = $props()

  let maximized = $state(false)
  const check = () => isMaximized().then((now) => (maximized = now))
  check()
  watchResize(check)
</script>

<header class="titlebar" data-tauri-drag-region>
  <span class="mark" data-tauri-drag-region aria-hidden="true">
    <i style:height="45%"></i><i style:height="80%"></i><i style:height="100%"></i>
  </span>
  <span class="name" data-tauri-drag-region>Stentor</span>

  <div class="device" data-tauri-drag-region>
    <DeviceSelect id="device" label="Output" quiet {devices} {chosen} choose={selectDevice} />
  </div>

  <span class="grow" data-tauri-drag-region></span>

  <kbd data-tauri-drag-region title="Opens and hides the mixer">{hotkey}</kbd>
  <button
    type="button"
    class="tool settings"
    class:open={settingsOpen}
    aria-label="Settings"
    aria-expanded={settingsOpen}
    aria-controls="settings"
    title="Settings"
    onclick={() => openSettings(!settingsOpen)}
  >
    <Icon name="gear" />
  </button>

  <div class="window">
    <button type="button" aria-label="Minimize" title="Minimize" onclick={minimizeWindow}>
      <Icon name="minimize" />
    </button>
    <button
      type="button"
      aria-label={maximized ? 'Restore' : 'Maximize'}
      title={maximized ? 'Restore' : 'Maximize'}
      onclick={toggleMaximized}
    >
      <Icon name={maximized ? 'restore' : 'maximize'} />
    </button>
    <button type="button" class="close" aria-label="Hide to tray" title="Hide to tray" onclick={closeWindow}>
      <Icon name="close" />
    </button>
  </div>
</header>

<style>
  .titlebar {
    flex: none;
    display: flex;
    align-items: center;
    height: 44px;
    padding-left: 14px;
    background: var(--ground);
    color: var(--ground-text);
  }

  .mark {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    width: 14px;
    height: 14px;
  }

  .mark i {
    flex: 1;
    background: var(--accent);
    border-radius: 1px;
  }

  .mark i:last-child {
    background: var(--hot);
  }

  .name {
    margin: 0 14px 0 9px;
    font: 600 14px/1 var(--digits);
    letter-spacing: 0.01em;
  }

  .device {
    flex: 0 1 300px;
    min-width: 0;
  }

  .grow {
    flex: 1;
    align-self: stretch;
  }

  kbd {
    padding: 4px 7px;
    margin-right: 6px;
    font: 12px/1 var(--digits);
    color: var(--ground-soft);
    background: var(--hover-ground);
    border-radius: 5px;
    white-space: nowrap;
  }

  button {
    display: grid;
    place-items: center;
    padding: 0;
    color: inherit;
    background: transparent;
    border: 0;
    transition:
      background-color 120ms ease,
      color 120ms ease,
      transform 120ms var(--ease-out);
  }

  .tool {
    width: 34px;
    height: 32px;
    border-radius: 6px;
    color: var(--ground-soft);
  }

  .tool:hover {
    color: var(--ground-text);
    background: var(--hover-ground);
  }

  .tool:active {
    transform: scale(0.94);
  }

  .settings :global(svg) {
    transition: transform 240ms var(--ease-out);
  }

  .settings.open {
    color: var(--ground-text);
    background: var(--hover-ground);
  }

  .settings.open :global(svg) {
    transform: rotate(90deg);
  }

  .window {
    display: flex;
    align-self: stretch;
    margin-left: 8px;
  }

  .window button {
    width: 46px;
    height: 100%;
    border-radius: 0;
  }

  .window button:hover {
    background: var(--hover-ground);
  }

  .window .close:hover {
    background: #c42b1c;
    color: #fff;
  }

  .window button:active {
    opacity: 0.8;
  }

  @media (max-width: 520px) {
    kbd,
    .name {
      display: none;
    }

    .mark {
      margin-right: 10px;
    }
  }
</style>
