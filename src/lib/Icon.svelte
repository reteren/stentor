<script lang="ts" module>
  export type IconName = 'gear' | 'speaker' | 'speaker-off' | 'minimize' | 'maximize' | 'restore' | 'close' | 'chevron'
</script>

<script lang="ts">
  /** Drawn on a 16 px grid with one stroke width, so every icon matches. */
  let { name, size = 16 }: { name: IconName; size?: number } = $props()
</script>

<svg width={size} height={size} viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
  {#if name === 'gear'}
    <circle cx="8" cy="8" r="2.2" />
    <path
      d="M8 1.5v1.6M8 12.9v1.6M14.5 8h-1.6M3.1 8H1.5M12.6 3.4l-1.1 1.1M4.5 11.5l-1.1 1.1M12.6 12.6l-1.1-1.1M4.5 4.5 3.4 3.4"
    />
    <circle cx="8" cy="8" r="4.6" />
  {:else if name === 'speaker'}
    <path d="M2.5 6v4h2.7L8.8 13V3L5.2 6Z" />
    <path d="M11 5.6a3.4 3.4 0 0 1 0 4.8M12.9 3.8a6 6 0 0 1 0 8.4" />
  {:else if name === 'speaker-off'}
    <path d="M2.5 6v4h2.7L8.8 13V3L5.2 6Z" />
    <path d="m11 6 3.5 4m0-4L11 10" />
  {:else if name === 'minimize'}
    <path d="M3.5 8h9" stroke-width="1" />
  {:else if name === 'maximize'}
    <rect x="3.5" y="3.5" width="9" height="9" rx="1" stroke-width="1" />
  {:else if name === 'restore'}
    <rect x="3.5" y="5.5" width="7" height="7" rx="1" stroke-width="1" />
    <path d="M5.5 5.5v-1a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1" stroke-width="1" />
  {:else if name === 'close'}
    <path d="m4 4 8 8m0-8-8 8" stroke-width="1" />
  {:else if name === 'chevron'}
    <path d="m4.5 6.5 3.5 3.5 3.5-3.5" />
  {/if}
</svg>
