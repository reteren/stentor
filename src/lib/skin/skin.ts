/** Where the skin bitmaps live and how they are sliced. One skin pixel is `PIXEL` logical pixels. */
export const PIXEL = 2

export interface Insets {
  top: number
  right: number
  bottom: number
  left: number
}

let base = '/skin'
let slices: Record<string, Insets> = {}

export function useSkin(folder: string, insets: Record<string, Insets>): void {
  base = folder
  slices = insets
}

export const url = (name: string) => `url(${base}/${name}.png)`
export const px = (skin: number) => `${skin * PIXEL}px`

/** A bitmap stretched by its 9-slice insets: corners stay, the rest repeats. */
/** `repeat` is how the middle fills: `round` repeats it, `stretch` for straight parts that may stretch. */
export function nine(name: string, sliced = name, repeat: 'round' | 'stretch' = 'round'): string {
  const s = slices[sliced] ?? { top: 0, right: 0, bottom: 0, left: 0 }
  return [
    'box-sizing:border-box',
    'border-style:solid',
    'border-color:transparent',
    `border-width:${px(s.top)} ${px(s.right)} ${px(s.bottom)} ${px(s.left)}`,
    `border-image:${url(name)} ${s.top} ${s.right} ${s.bottom} ${s.left} fill ${repeat}`,
  ].join(';')
}

/** One equalizer band. */
export interface Band {
  /** Hz */
  freq: number
  /** dB */
  gain: number
}

export const DEFAULT_BANDS: Band[] = [60, 150, 400, 1000, 2400, 6000, 15000].map((freq) => ({ freq, gain: 0 }))
