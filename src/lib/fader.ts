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
