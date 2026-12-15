import { mount } from 'svelte'
import App from './App.svelte'
import { useSkin } from './lib/skin/skin'

const target = document.getElementById('app')
if (!target) throw new Error('#app is missing from index.html')

// The skin's bitmaps are cut by these insets, so they come before the first paint.
useSkin('/skin', await (await fetch('/skin/slices.json')).json())

export default mount(App, { target })
