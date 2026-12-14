export const MAX = 2

/** Extra travel needed to push through 100 %, as a part of the full volume. */
const STOP = 0.15

const clamp = (value: number) => Math.min(MAX, Math.max(0, value))

/**
 * Volume after dragging by `delta` from `start`. On the way up the fader stops
 * at 100 % and has to be pulled further to get into the boost.
 */
export function drag(start: number, delta: number): number {
  const target = start + delta
  if (start <= 1 && target > 1) return clamp(Math.max(1, target - STOP))
  return clamp(target)
}

/** Volume after one step. A step up never jumps over 100 %. */
export function step(volume: number, by: number): number {
  const target = Math.round((volume + by) * 100) / 100
  return clamp(volume < 1 && target > 1 ? 1 : target)
}

/**
 * Mouse wheel: 1 % a notch, and more and more while it keeps spinning.
 */
export class Wheel {
  #rest = 0
  #notches = 0
  #direction = 0
  #last = -Infinity

  /** Volume after a wheel event. `time` is in milliseconds. */
  turn(volume: number, deltaY: number, time: number): number {
    const direction = -Math.sign(deltaY)
    if (direction !== this.#direction || time - this.#last > 200) {
      this.#notches = 0
      this.#rest = 0
    }
    this.#direction = direction
    this.#last = time
    // Touchpads send many small turns instead of notches.
    this.#rest += Math.abs(deltaY)
    if (this.#rest < 50) return volume
    this.#rest = 0

    const percent = Math.min(6, 1 + Math.floor(this.#notches / 3))
    this.#notches++
    const next = step(volume, (direction * percent) / 100)
    // Into the boost only slowly, however fast the wheel came to 100 %.
    if (volume < 1 && next === 1) this.#notches = 0
    return next
  }
}
