// Injected into every page before any of its own scripts run. Replaces the page's clock
// with one driven by the video timeline, so animations render frame-accurately no matter
// how long a frame takes to capture.
(() => {
  if (window.__dmotion) return;
  const EPOCH = Date.UTC(2024, 0, 1);
  let now = 0; // virtual milliseconds since the layer started
  let rafId = 0;
  let frameListeners = 0;
  let errors = [];
  const rafs = new Map();
  const info = { frame: 0, fps: 30, time: 0, durationInFrames: 1, width: 0, height: 0, props: {} };

  // The page's real frame clock, kept to know when a change has reached the screen.
  const realRaf = window.requestAnimationFrame.bind(window);
  const realTimeout = window.setTimeout.bind(window);
  const presented = () =>
    new Promise((resolve) => {
      // Two frames: the first one renders the change, the second proves it was submitted.
      realRaf(() => realRaf(resolve));
      // A page that is not being painted must not hold the render up forever.
      realTimeout(resolve, 250);
    });
  let timers = 0;
  for (const name of ['setTimeout', 'setInterval']) {
    const real = window[name].bind(window);
    window[name] = (...args) => {
      timers++;
      return real(...args);
    };
  }

  const RealDate = Date;
  class VirtualDate extends RealDate {
    constructor(...args) {
      if (args.length === 0) super(EPOCH + now);
      else super(...args);
    }
    static now() {
      return EPOCH + now;
    }
  }
  window.Date = VirtualDate;
  performance.now = () => now;
  window.requestAnimationFrame = (cb) => {
    rafs.set(++rafId, cb);
    return rafId;
  };
  window.cancelAnimationFrame = (id) => {
    rafs.delete(id);
  };

  const addEventListener = EventTarget.prototype.addEventListener;
  EventTarget.prototype.addEventListener = function (type, ...rest) {
    if (type === 'dmotion:frame') frameListeners++;
    return addEventListener.call(this, type, ...rest);
  };
  addEventListener.call(window, 'error', (e) => errors.push(String(e.message || e)));
  addEventListener.call(window, 'unhandledrejection', (e) => errors.push(String(e.reason)));

  const settled = (el, events) =>
    new Promise((resolve) => {
      for (const ev of events) addEventListener.call(el, ev, resolve, { once: true });
    });

  // Pages can hold a frame back until asynchronous work is done, and can abort the
  // render instead of producing a wrong picture.
  let waits = [];
  let fatal = null;
  info.waitUntil = (promise) => {
    waits.push(promise);
  };
  info.fail = (message) => {
    if (fatal === null) fatal = String(message);
  };

  window.dmotion = info;
  window.__dmotion = {
    setBody(html) {
      const root = document.getElementById('dmotion-root');
      if (root) root.innerHTML = html;
    },
    async seek(state) {
      Object.assign(info, state);
      now = state.time * 1000;
      // Sounds the page declares for this frame; filled in by the page's own scripts.
      info.sounds = [];

      // requestAnimationFrame loops advance exactly one step per captured frame.
      const callbacks = [...rafs.values()];
      rafs.clear();
      for (const cb of callbacks) {
        try {
          cb(now);
        } catch (e) {
          errors.push(String(e));
        }
      }
      window.dispatchEvent(new CustomEvent('dmotion:frame', { detail: info }));
      for (let round = 0; waits.length > 0 && round < 100; round++) {
        const pending = waits;
        waits = [];
        await Promise.all(pending.map((p) => Promise.resolve(p).catch((e) => info.fail(e))));
      }

      // CSS animations, transitions and the Web Animations API are paused and scrubbed.
      const animations = document.getAnimations ? document.getAnimations() : [];
      for (const a of animations) {
        try {
          a.pause();
          a.currentTime = now;
        } catch (_) {
          /* an animation without a timeline cannot be scrubbed */
        }
      }

      if (document.fonts && document.fonts.status !== 'loaded') await document.fonts.ready;
      const pending = [...document.images].filter((img) => !img.complete);
      if (pending.length) await Promise.all(pending.map((img) => settled(img, ['load', 'error'])));

      // Without this the screenshot can show the frame from before the seek. When only
      // the page's state is wanted (its sounds), nothing has to reach the screen.
      if (state.present !== false) await presented();

      const reported = errors;
      errors = [];
      const failure = fatal;
      fatal = null;
      return {
        fatal: failure,
        sounds: Array.isArray(info.sounds) ? info.sounds : [],
        // A page counts as animated when something in it can change with time: running
        // animations, frame callbacks or listeners, timers, or self-painting elements.
        animated:
          animations.length > 0 ||
          callbacks.length > 0 ||
          rafs.size > 0 ||
          frameListeners > 0 ||
          timers > 0 ||
          document.querySelector('video, canvas, iframe') !== null,
        errors: reported,
      };
    },
  };
})();
