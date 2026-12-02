import { createElement, useEffect, useLayoutEffect, useRef, useState, type ReactElement } from 'react';
import { useCurrentFrame, useVideoConfig } from '../core/context.js';
import { cancelRender, continueRender, delayRender, resolveAsset } from '../core/env.js';
import { webComponent } from '../core/web.js';

export interface LottieProps {
  /** A Lottie JSON file: a path (relative to the entry file), an imported file or a URL. */
  src?: string;
  /** The animation itself, instead of `src`. Prefer `src` for large animations. */
  animationData?: object;
  /** Start over when the animation ends. Default: hold the last frame. */
  loop?: boolean;
  /** `2` plays twice as fast. */
  playbackRate?: number;
  /** How the animation fills the layer. Default `contain`. */
  fit?: 'contain' | 'cover' | 'fill';
  /** Play from the end to the start. */
  reverse?: boolean;
}

interface LottiePlayer {
  totalFrames: number;
  frameRate: number;
  goToAndStop(value: number, isFrame: boolean): void;
  addEventListener(name: string, callback: () => void): void;
  destroy(): void;
}

const ASPECT = { contain: 'xMidYMid meet', cover: 'xMidYMid slice', fill: 'none' } as const;

function LottieInner({ src, animationData, loop, playbackRate = 1, fit = 'contain', reverse }: LottieProps): ReactElement {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const container = useRef<HTMLDivElement>(null);
  const [player, setPlayer] = useState<LottiePlayer | null>(null);

  useEffect(() => {
    if (!src && !animationData) throw new Error('<Lottie> needs `src` or `animationData`');
    const handle = delayRender('loading Lottie animation');
    let disposed = false;
    let instance: LottiePlayer | undefined;
    import('lottie-web')
      .then((module) => {
        if (disposed || !container.current) return;
        const lottie = (module as any).default ?? module;
        instance = lottie.loadAnimation({
          container: container.current,
          renderer: 'svg',
          loop: false,
          autoplay: false,
          rendererSettings: { preserveAspectRatio: ASPECT[fit] },
          ...(animationData ? { animationData } : { path: resolveAsset(src!) }),
        }) as LottiePlayer;
        const loaded = instance;
        loaded.addEventListener('DOMLoaded', () => {
          if (disposed) return;
          setPlayer(loaded);
          continueRender(handle);
        });
        loaded.addEventListener('data_failed', () => {
          if (!disposed) cancelRender(new Error(`<Lottie>: cannot load ${src}`));
        });
      })
      .catch((error) => {
        if (!disposed) cancelRender(error);
      });
    return () => {
      disposed = true;
      continueRender(handle);
      instance?.destroy();
    };
  }, [src, animationData, fit]);

  // The animation is positioned by the video's frame, never by the wall clock.
  useLayoutEffect(() => {
    if (!player) return;
    const last = Math.max(player.totalFrames - 1, 0);
    let position = (frame / fps) * player.frameRate * playbackRate;
    position = loop && last > 0 ? position % player.totalFrames : Math.min(position, last);
    player.goToAndStop(reverse ? last - Math.min(position, last) : position, true);
  });

  return createElement('div', { ref: container, style: { width: '100%', height: '100%' } });
}

/**
 * A Lottie animation, played in sync with the timeline. Needs the `lottie-web` package
 * (`npm install lottie-web`). It is a web component, so it takes a `layer` prop for
 * position and size:
 *
 * ```tsx
 * <Lottie src="confetti.json" loop layer={{ width: 600, height: 600, x: 960, y: 400 }} />
 * ```
 */
export const Lottie = webComponent<LottieProps>('dynamic-motion:Lottie', LottieInner, { silent: true });
