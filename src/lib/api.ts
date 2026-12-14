import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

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
  active: boolean
  problem: string | null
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
  hotkey: string
  notice: string | null
}

export async function watchView(show: (view: View) => void): Promise<void> {
  // Listen first, or a change in between would be lost.
  await listen<View>('view', (event) => show(event.payload))
  show(await invoke<View>('get_view'))
}

export const setVolume = (program: string, volume: number) => invoke('set_volume', { program, volume })
export const setMuted = (program: string, muted: boolean) => invoke('set_muted', { program, muted })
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
