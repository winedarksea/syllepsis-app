// Must stay the first import: Excalidraw reads the asset path when its fonts load.
import './excalidrawAssetPath'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
// Shared primitives load after the theme and before App pulls in view CSS, so views can
// specialise them with equal-specificity selectors.
import './styles/form-controls.css'
import './styles/buttons.css'
import './styles/list-row.css'
import './styles/prose.css'
import App from './App.tsx'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
