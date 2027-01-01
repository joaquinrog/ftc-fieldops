'use strict';

const demoBase = new URL('.', location.href);
const demoPath = () => '/' + location.pathname.slice(demoBase.pathname.length);
const demoUrl = path => new URL(path.slice(1), demoBase).pathname + location.search;

{
  const host = window.parent;
  // Shrink the screens that carry the most, so that nothing is cut off and BLUE 2 is in sight.
  const scale = () => {
    const role = window.frameElement?.dataset.role;
    const phone = host.matchMedia('(max-width: 960px)').matches;
    document.documentElement.style.zoom = role === 'FTAA' ? (phone ? '.85' : '.78') : role === 'FTA' && !phone ? '.78' : '';
  };
  scale();
  window.addEventListener('resize', scale);
  const nativeFetch = window.fetch.bind(window);
  const storage = new Map([['fta.lang', host.demoLanguage()], ['fta.sound', 'off']]);

  Object.defineProperty(window, 'localStorage', { value: {
    getItem: key => storage.get(key) ?? null,
    setItem(key, value) {
      storage.set(key, String(value));
      if (key === 'fta.lang') host.demoSetLanguage(value);
    },
    removeItem: key => storage.delete(key),
  } });

  window.demoSetLanguage = lang => {
    storage.set('fta.lang', lang);
    if (typeof setLanguage === 'function' && currentLanguage() !== lang) {
      setLanguage(lang);
      render();
    }
  };

  window.fetch = (input, options = {}) => {
    const url = new URL(input, location.href);
    const marker = '/api/v1/';
    const position = url.pathname.indexOf(marker);
    if (url.origin !== location.origin || position < 0) return nativeFetch(input, options);
    const key = new Headers(options.headers).get('authorization')?.replace(/^Bearer /, '') || '';
    return host.demoRequest({
      route: url.pathname.slice(position + marker.length),
      since: url.searchParams.get('since'),
      wait: Number(url.searchParams.get('wait')),
      key,
      body: typeof options.body === 'string' ? JSON.parse(options.body) : null,
    }, options.signal);
  };
}
