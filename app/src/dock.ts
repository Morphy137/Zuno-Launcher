import Dock from './Dock.svelte';
import { boot } from './lib/boot';
import { loadInitialView } from './lib/dock';

boot(Dock, loadInitialView);
