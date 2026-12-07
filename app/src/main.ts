import Main from './Main.svelte';
import { boot } from './lib/boot';
import { initHub } from './lib/hub.svelte';

boot(Main, initHub);
