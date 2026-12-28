// Kayıtlı tema bu değilse arayüzü hiç başlatmadan ona geçer (açılışta animasyon yok).
import { savedDesign, designUrl } from './design.js';
if (!import.meta.env.DEV && savedDesign() !== 'ilk') location.replace(designUrl(savedDesign()));
else { document.documentElement.style.visibility = ''; import('./main.js'); }
