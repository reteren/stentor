/// <reference types="svelte" />
/// <reference types="vite/client" />

interface Window {
  /** Put here by the program before the page loads, so it starts in its colors. */
  startSettings: import('./lib/api').Settings
}
