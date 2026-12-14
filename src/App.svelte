<script lang="ts">
  // Without lang="ts" svelte-check treats a component as untyped JavaScript.
  const title: string = 'Stentor'
</script>

<main>
  <h1>{title}</h1>
  <p>The mixer is not built yet.</p>
</main>

<style>
  :global(body) {
    margin: 0;
    background: #202020;
    color: #ffffff;
    font-family: 'Segoe UI Variable', 'Segoe UI', sans-serif;
  }

  main {
    padding: 24px;
  }
</style>
