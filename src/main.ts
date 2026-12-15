import { mount } from 'svelte'
import App from './App.svelte'
import { paintSkin, useSkin } from './lib/skin/skin.svelte'

const target = document.getElementById('app')
if (!target) throw new Error('#app is missing from index.html')

// The skin's bitmaps are cut by these insets, so they come before the first paint,
// and so does the main color.
useSkin('/skin', await (await fetch('/skin/slices.json')).json())
await paintSkin(window.startSettings.skin)

export default mount(App, { target })
