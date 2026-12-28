import { createApp } from 'vue'
import '@10jmellott/ayu-radix/styles.css'
import '@/styles/app.css'
import App from '@/App.vue'

createApp(App).mount('#app')

// Workaround: AyuDialog uses `@click.self` on its backdrop. If a press starts inside the
// panel (e.g. selecting text) and is released over the backdrop, the browser fires `click`
// on the backdrop (the common ancestor), which wrongly dismisses the dialog.
// Swallow such clicks in the capture phase.
let pressStartedInDialogPanel = false
document.addEventListener(
  'mousedown',
  (e) => {
    pressStartedInDialogPanel = !!(e.target as Element | null)?.closest?.('.ayu-dialog-panel')
  },
  true,
)
document.addEventListener(
  'click',
  (e) => {
    const target = e.target as Element | null
    if (pressStartedInDialogPanel && target?.classList?.contains('ayu-dialog-backdrop')) {
      e.stopPropagation()
    }
    pressStartedInDialogPanel = false
  },
  true,
)