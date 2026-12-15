<script lang="ts">
  import { setDucking, type Ducking, type Program, type Role, type VoiceTuning } from './api'
  import Knob from './skin/Knob.svelte'

  interface Props {
    ducking: Ducking
    /** Names of the programs with a role, which may not run now. */
    names: Record<string, string>
    programs: Program[]
  }
  let { ducking, names, programs }: Props = $props()

  type Value = 'threshold_db' | 'down_ms' | 'back_ms'

  const seconds = (ms: number) => `${(ms / 1000).toFixed(1)} s`
  const SLIDERS: [Value, string, number, number, number, (value: number) => string][] = [
    ['threshold_db', 'Counts as talking from', -60, -10, 1, (value) => `${value} dB`],
    ['down_ms', 'Gets quieter in', 100, 2000, 100, seconds],
    ['back_ms', 'Comes back in', 100, 5000, 100, seconds],
  ]

  const listed = $derived([
    ...programs.map(({ id, name }) => ({ id, name })),
    ...Object.entries(names)
      .filter(([id]) => !programs.some((p) => p.id === id))
      .map(([id, name]) => ({ id, name })),
  ])

  /** The value under the hand. What comes back meanwhile is already old. */
  let held = $state<{ which: Value; value: number } | null>(null)

  function drag(which: Value, value: number) {
    held = { which, value }
    setDucking({ ...ducking, [which]: value }, false)
  }

  async function drop(which: Value, value: number) {
    await setDucking({ ...ducking, [which]: value })
    held = null
  }

  const percent = (value: number) => `${Math.round(value * 100)}%`
  const FLAT: VoiceTuning = { quiet: 0.7, loud: 0.7, lift_db: 0 }

  /** Knobs turn many times a second: kept here, saved when the hand rests. */
  let tuned = $state<Ducking | null>(null)
  let rest: ReturnType<typeof setTimeout> | undefined
  const shown = $derived(tuned ?? ducking)

  function tune(next: Ducking) {
    tuned = next
    setDucking(next, false)
    clearTimeout(rest)
    rest = setTimeout(async () => {
      await setDucking(next)
      if (tuned === next) tuned = null
    }, 400)
  }

  function setVoice(id: string, change: Partial<VoiceTuning>) {
    const voice = { ...FLAT, ...shown.voices[id], ...change }
    tune({ ...shown, voices: { ...shown.voices, [id]: voice } })
  }

  function setStrength(id: string, strength: number) {
    tune({ ...shown, strengths: { ...shown.strengths, [id]: strength } })
  }

  function setRole(id: string, role: string) {
    const { [id]: _, ...roles } = ducking.roles
    setDucking({ ...ducking, roles: role ? { ...roles, [id]: role as Role } : roles })
  }
</script>

<section>
  <h2>Quieter while talking</h2>
  <label class="check">
    <input
      type="checkbox"
      checked={ducking.on}
      onchange={(event) => setDucking({ ...ducking, on: event.currentTarget.checked })}
    />
    Lower programs while somebody talks
  </label>

  {#if ducking.on}
    <p>Set the program you hear people in to Voice, like Discord, and music or games to Quieter.</p>
    <ul>
      {#each listed as program (program.id)}
        <li>
          <label for="role-{program.id}" title={program.id}>{program.name}</label>
          <select
            id="role-{program.id}"
            class:set={ducking.roles[program.id]}
            value={ducking.roles[program.id] ?? ''}
            onchange={(event) => setRole(program.id, event.currentTarget.value)}
          >
            <option value="">No change</option>
            <option value="voice">Voice</option>
            <option value="quieter">Quieter</option>
          </select>
        </li>
        {#if ducking.roles[program.id] === 'voice'}
          {@const voice = { ...FLAT, ...shown.voices[program.id] }}
          <li class="knobs">
            <Knob label="QUIET" size={32} frames={64} value={voice.quiet} min={0} max={1} step={0.05} ends={['0', '100']} text={percent} change={(quiet) => setVoice(program.id, { quiet })} />
            <Knob label="LOUD" size={32} frames={64} value={voice.loud} min={0} max={1} step={0.05} ends={['0', '100']} text={percent} change={(loud) => setVoice(program.id, { loud })} />
            <Knob label="LIFT DB" size={32} frames={64} value={voice.lift_db} min={0} max={18} step={1} ends={['0', '18']} text={(v) => (v ? `+${v}` : 'OFF')} change={(lift_db) => setVoice(program.id, { lift_db })} />
          </li>
          <li class="hint">Quiet and loud: how much this voice lowers the others. Lift: its own quiet words get louder.</li>
        {:else if ducking.roles[program.id] === 'quieter'}
          <li class="knobs one">
            <Knob label="STRENGTH" size={32} frames={64} value={shown.strengths[program.id] ?? 1} min={0} max={1} step={0.05} ends={['0', '100']} text={percent} change={(strength) => setStrength(program.id, strength)} />
          </li>
        {/if}
      {:else}
        <li>No program has played a sound yet.</li>
      {/each}
    </ul>

    {#each SLIDERS as [which, label, min, max, by, text] (which)}
      {@const value = held?.which === which ? held.value : ducking[which]}
      <label class="slider">
        <span>{label}</span>
        <span class="value">{text(value)}</span>
        <input
          type="range"
          {min}
          {max}
          step={by}
          {value}
          aria-valuetext={text(value)}
          oninput={(event) => drag(which, event.currentTarget.valueAsNumber)}
          onchange={(event) => drop(which, event.currentTarget.valueAsNumber)}
        />
      </label>
    {/each}
  {/if}
</section>

<style>
  section > label.check {
    margin-top: 0;
  }

  ul {
    margin: 14px 0 18px;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
  }

  ul li > label {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  select {
    flex: none;
    width: 116px;
  }

  select:not(.set) {
    color: var(--skin-soft);
  }

  /* The knobs of one program, under its name. */
  li.knobs {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    justify-items: center;
    padding: 6px 0 8px;
  }

  li.knobs.one {
    grid-template-columns: 1fr;
  }

  li.hint {
    margin: -2px 0 12px;
    font-size: 12px;
    line-height: 17px;
    color: var(--skin-soft);
  }

  .slider {
    display: grid;
    grid-template-columns: 1fr auto;
    margin-bottom: 12px;
  }

  .value {
    color: var(--lcd-text);
  }

  input[type='range'] {
    grid-column: 1 / -1;
    width: 100%;
  }
</style>
