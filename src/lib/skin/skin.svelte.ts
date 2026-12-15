import type { Band, Skin } from '../api'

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

/** Bitmaps with red in them, the ones another main color changes. */
const COLORED = [
  ...[1, 2, 3, 4, 5].map((n) => `blood-${n}`),
  ...['button', 'button-hover', 'button-lit', 'button-pressed', 'title-button', 'title-button-hover'],
  ...['title-button-pressed', 'divider', 'divider-cap-l', 'divider-cap-r', 'eq-cap', 'eq-graph-bezel', 'eq-slot'],
  ...['fader-cap', 'fader-slot', 'meter-slot', 'lcd-bezel', 'strip', 'fx-bay', 'knob-ring', 'knob-strip'],
  ...['tl', 'tr', 'bl', 'br'].map((corner) => `frame-corner-${corner}`),
  ...['top', 'bottom', 'left', 'right'].map((side) => `frame-edge-${side}`),
  ...['top', 'mid', 'bottom'].map((part) => `master-bay-${part}`),
  'settings-frame',
  'settings-plate',
]

/** Addresses of the recolored bitmaps; none while the skin is as drawn. */
let recolored = $state.raw<Record<string, string>>({})
let paint = $state.raw<Record<string, string>>({})

export const url = (name: string) => `url(${recolored[name] ?? `${base}/${name}.png`})`
/** A color of the skin for what is drawn by code. In CSS the same is `var(--name)`. */
export const color = (name: string) => paint[name] ?? ''

const originals = new Map<string, Promise<ImageData>>()

function original(name: string): Promise<ImageData> {
  let image = originals.get(name)
  if (!image) {
    image = (async () => {
      const bitmap = await createImageBitmap(await (await fetch(`${base}/${name}.png`)).blob())
      const ctx = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d')!
      ctx.drawImage(bitmap, 0, 0)
      return ctx.getImageData(0, 0, bitmap.width, bitmap.height)
    })()
    originals.set(name, image)
  }
  return image
}

/** `#rrggbb` as a pixel of `ImageData` read in 32-bit steps. */
const pixel = (hex: string) =>
  new Uint32Array(new Uint8Array([...[1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)), 255]).buffer)[0]!

async function swap(name: string, pixels: Map<number, number>): Promise<[string, string]> {
  const from = await original(name)
  const to = new ImageData(new Uint8ClampedArray(from.data), from.width)
  const view = new Uint32Array(to.data.buffer)
  for (let i = 0; i < view.length; i++) view[i] = pixels.get(view[i]!) ?? view[i]!
  const canvas = new OffscreenCanvas(to.width, to.height)
  canvas.getContext('2d')!.putImageData(to, 0, 0)
  const address = URL.createObjectURL(await canvas.convertToBlob())
  // Decoded before it is shown, or the window would blink.
  const image = new Image()
  image.src = address
  await image.decode()
  return [name, address]
}

let wanted: Skin | null = null
let working: Promise<void> | null = null

/** Paints the window in the colors the program chose. While one color is being
 * made, only the newest of the next ones counts. */
export function paintSkin(skin: Skin): Promise<void> {
  wanted = skin
  working ??= work().finally(() => (working = null))
  return working
}

let shown = ''

async function work() {
  while (wanted) {
    const skin = wanted
    wanted = null
    const key = JSON.stringify(skin)
    // Settings come for many reasons, mostly with the same color.
    if (key === shown) continue
    const pixels = new Map(skin.pixels.map(([from, to]) => [pixel(from), pixel(to)]))
    const made = pixels.size ? await Promise.allSettled(COLORED.map((name) => swap(name, pixels))) : []
    // A bitmap that could not be made stays as drawn.
    const next = Object.fromEntries(made.flatMap((one) => (one.status === 'fulfilled' ? [one.value] : [])))
    const old = Object.values(recolored)
    recolored = next
    paint = skin.paint
    for (const [name, value] of Object.entries(skin.paint)) {
      document.documentElement.style.setProperty(`--${name}`, value)
    }
    shown = key
    // Not before the window has let go of them.
    setTimeout(() => old.forEach((address) => URL.revokeObjectURL(address)), 1000)
  }
}
export const px = (skin: number) => `${skin * PIXEL}px`

/** A bitmap stretched by its 9-slice insets: corners stay, the rest repeats. */
/** `repeat` is how the middle fills: `round` repeats it, `stretch` for straight parts that may stretch. */
export function nine(name: string, sliced = name, repeat: 'round' | 'stretch' = 'round'): string {
  const s = slices[sliced] ?? { top: 0, right: 0, bottom: 0, left: 0 }
  return [
    'box-sizing:border-box',
    // Skin pixels are 2×2 on screen: blown up without smoothing, or they blur.
    'image-rendering:pixelated',
    'border-style:solid',
    'border-color:transparent',
    `border-width:${px(s.top)} ${px(s.right)} ${px(s.bottom)} ${px(s.left)}`,
    `border-image:${url(name)} ${s.top} ${s.right} ${s.bottom} ${s.left} fill ${repeat}`,
  ].join(';')
}

export const DEFAULT_BANDS: Band[] = [60, 150, 400, 1000, 2400, 6000, 15000].map((freq) => ({ freq, gain: 0 }))
