import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'

export interface Device {
  id: string
  name: string
}

export interface Program {
  id: string
  name: string
  /** 0..2 */
  volume: number
  muted: boolean
  /** What is heard now: less than `volume` while somebody talks. */
  level: number
  active: boolean
  problem: string | null
  effects: Effects
}

/** One point of the equalizer. */
export interface Band {
  /** Hz */
  freq: number
  /** dB */
  gain: number
}

export interface Effects {
  /** The switch of the equalizer. */
  on: boolean
  bands: Band[]
  /** -1 left .. 1 right */
  balance: number
  /** Semitones */
  pitch: number
}

export interface View {
  mixer: {
    devices: Device[]
    /** null follows the Windows default */
    chosen: string | null
    /** null when there is no output device */
    device: string | null
    programs: Program[]
  }
  notice: string | null
}

/** One program's level meter, sent about 30 times a second while the mixer is open. */
export interface Meter {
  id: string
  /** 0..1 on a dB scale: what is heard now. */
  level: number
  /** 0..1: the loudest moment of the last second or so. */
  peak: number
}

/** The device's own volume, as the Windows slider shows it. */
export interface Master {
  /** 0..1 */
  volume: number
  muted: boolean
  /** 0..1 on the meters' dB scale */
  peak: number
}

export type Role = 'voice' | 'quieter'

/** Settings of one voice program. */
export interface VoiceTuning {
  /** How much a quiet voice lowers the others, 0..1. */
  quiet: number
  /** The same for a loud voice. */
  loud: number
  /** dB the quiet parts of the voice get louder, 0..18. */
  lift_db: number
}

export interface Ducking {
  on: boolean
  roles: Record<string, Role>
  threshold_db: number
  /** 0.05..1: where voices without their own settings begin. */
  depth: number
  voices: Record<string, VoiceTuning>
  /** 0..1 by quieter program */
  strengths: Record<string, number>
  down_ms: number
  back_ms: number
}

/** The colors of the window in its main color. */
export interface Skin {
  /** Bitmap pixels to swap: from, to. */
  pixels: [string, string][]
  /** Everything that is not a bitmap: CSS names and colors. */
  paint: Record<string, string>
}

export type ThemeColor = 'background' | 'panel' | 'text' | 'accent' | 'boost'
export type ThemeColors = Record<ThemeColor, string>

export interface Settings {
  open: boolean
  /** null follows the Windows default */
  device: string | null
  autostart: boolean
  hotkey: string
  recording: boolean
  hotkey_problem: string | null
  ducking: Ducking
  role_names: Record<string, string>
  /** The main color of the skin, and the one it was drawn in. */
  color: string
  drawn_color: string
  skin: Skin
  themes: { id: string; name: string; colors: ThemeColors }[]
  theme: string
  own_theme: boolean
  colors: ThemeColors
  /** Every color of the window by its CSS name, with `_` for `-`. */
  palette: { dark: boolean } & Record<string, string | boolean>
}

export interface KeyPress {
  ctrl: boolean
  alt: boolean
  shift: boolean
  win: boolean
  code: string
}

export async function watchView(show: (view: View) => void): Promise<void> {
  // Listen first, or a change in between would be lost.
  await listen<View>('view', (event) => show(event.payload))
  show(await invoke<View>('get_view'))
}

export async function watchSettings(show: (settings: Settings) => void): Promise<void> {
  await listen<Settings>('settings', (event) => show(event.payload))
  show(await invoke<Settings>('get_settings'))
}

export async function watchMeters(show: (meters: Meter[]) => void): Promise<void> {
  await listen<Meter[]>('meters', (event) => show(event.payload))
  // Steady sound sends nothing new: start from what was sent before the page loaded.
  show(await invoke<Meter[]>('get_meters'))
}

const win = () => getCurrentWindow()
export const toggleMaximized = () => win().toggleMaximize()
/** Closing only hides the mixer; Stentor stays in the tray. */
export const closeWindow = () => win().close()
export const isMaximized = () => win().isMaximized()
export const watchResize = (then: () => void) => win().onResized(then)

export const openSettings = (open: boolean) => invoke('open_settings', { open })
export const setDefaultDevice = (device: string | null) => invoke('set_default_device', { device })
export const setAutostart = (on: boolean) => invoke('set_autostart', { on })
export const recordHotkey = (on: boolean) => invoke('record_hotkey', { on })
export const setHotkey = (press: KeyPress) => invoke('set_hotkey', { press })
export const setDucking = (ducking: Ducking, last = true) => invoke('set_ducking', { ducking, last })
export const setColor = (color: string, last: boolean) => invoke('set_color', { color, last })
export const chooseTheme = (id: string) => invoke('choose_theme', { id })
export const setThemeColor = (which: ThemeColor, color: string, last: boolean) =>
  invoke('set_theme_color', { which, color, last })
export const renameTheme = (name: string) => invoke('rename_theme', { name })
export const deleteTheme = () => invoke('delete_theme')

export const setVolume = (program: string, volume: number) => invoke('set_volume', { program, volume })
export const setEffects = (program: string, effects: Effects, last: boolean) =>
  invoke('set_effects', { program, effects, last })
/** dB at `points` frequencies from 20 Hz to 20 kHz, evenly spaced on the log scale. */
export const eqCurve = (effects: Effects, points: number) => invoke<number[]>('eq_curve', { effects, points })
export const setMuted = (program: string, muted: boolean) => invoke('set_muted', { program, muted })
export const getMaster = (device: string | null) => invoke<Master | null>('get_master', { device })
export const setMaster = (device: string | null, volume: number, muted: boolean) =>
  invoke('set_master', { device, volume, muted })
export const selectDevice = (device: string | null) => invoke('select_device', { device })

const icons = new Map<string, Promise<ImageData | null>>()

export function programIcon(program: string): Promise<ImageData | null> {
  let icon = icons.get(program)
  if (!icon) {
    icon = invoke<ArrayBuffer>('program_icon', { program }).then((raw) => {
      const size = Math.sqrt(raw.byteLength / 4)
      return size ? new ImageData(new Uint8ClampedArray(raw), size) : null
    })
    icons.set(program, icon)
  }
  return icon
}
