<script lang="ts">
  /** A level meter: lit segments up to what is heard, and a peak that lingers. */
  let { level, peak }: { level: number; peak: number } = $props()
</script>

<div class="meter" aria-hidden="true">
  <i class="lit" style:clip-path="inset({(1 - level) * 100}% 0 0 0)"></i>
  <span class="peak-rail" class:gone={peak < 0.02} style:transform="translateY({(1 - peak) * 100}%)">
    <i class="peak" class:over={peak > 0.89}></i>
  </span>
</div>

<style>
  .meter {
    --segment: 4px;
    --gap: 2px;
    position: relative;
    width: 7px;
    height: 100%;
  }

  /* The ladder: every segment, dark until the sound reaches it. */
  .meter::before,
  .lit {
    content: '';
    position: absolute;
    inset: 0;
    mask: repeating-linear-gradient(to top, #000 0 var(--segment), transparent var(--segment) calc(var(--segment) + var(--gap)));
    border-radius: 1px;
  }

  .meter::before {
    background: var(--slot);
  }

  /* The top segments, the last 6 dB, go hot. */
  .lit {
    background: linear-gradient(to top, var(--accent) 0 89%, var(--hot) 89%);
    transition: clip-path 33ms linear;
  }

  .peak-rail {
    position: absolute;
    inset: 0;
    transition:
      transform 33ms linear,
      opacity 300ms ease;
  }

  .peak-rail.gone {
    opacity: 0;
  }

  .peak {
    position: absolute;
    top: 0;
    left: -1px;
    right: -1px;
    height: 2px;
    background: var(--accent);
  }

  .peak.over {
    background: var(--hot);
  }

  @media (prefers-reduced-motion: reduce) {
    .lit,
    .peak-rail {
      transition: none;
    }
  }
</style>
