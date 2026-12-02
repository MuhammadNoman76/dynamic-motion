import { createElement, useEffect, useLayoutEffect, useRef, useState, type ReactElement } from 'react';
import { useCurrentFrame, useVideoConfig } from '../core/context.js';
import { cancelRender, continueRender, delayRender, resolveAsset } from '../core/env.js';
import { webComponent } from '../core/web.js';

export interface RiveProps {
  /** A `.riv` file: a path (relative to the entry file), an imported file or a URL. */
  src: string;
  /** Artboard name. Default: the file's default artboard. */
  artboard?: string;
  /** Animation to play. Default: the artboard's first animation. */
  animation?: string;
  /** How the artboard fills the layer. Default `contain`. */
  fit?: 'contain' | 'cover' | 'fill';
  playbackRate?: number;
}

interface RiveInstance {
  animationNames: string[];
  scrub(names: string | string[], seconds: number): void;
  resizeDrawingSurfaceToCanvas(): void;
  cleanup(): void;
}

function RiveInner({ src, artboard, animation, fit = 'contain', playbackRate = 1 }: RiveProps): ReactElement {
  const frame = useCurrentFrame();
  const { fps, width, height } = useVideoConfig();
  const canvas = useRef<HTMLCanvasElement>(null);
  const [rive, setRive] = useState<RiveInstance | null>(null);

  useEffect(() => {
    const handle = delayRender('loading Rive animation');
    let disposed = false;
    let instance: RiveInstance | undefined;
    import('@rive-app/canvas')
      .then((module: any) => {
        if (disposed || !canvas.current) return;
        const { Rive, Layout, Fit } = module;
        const fits = { contain: Fit.Contain, cover: Fit.Cover, fill: Fit.Fill };
        const created = new Rive({
          src: resolveAsset(src),
          canvas: canvas.current,
          artboard,
          animations: animation,
          autoplay: false,
          layout: new Layout({ fit: fits[fit] }),
          onLoad: () => {
            if (disposed) return;
            created.resizeDrawingSurfaceToCanvas();
            setRive(created);
            continueRender(handle);
          },
          onLoadError: () => {
            if (!disposed) cancelRender(new Error(`<Rive>: cannot load ${src}`));
          },
        }) as RiveInstance;
        instance = created;
      })
      .catch((error) => {
        if (!disposed) cancelRender(error);
      });
    return () => {
      disposed = true;
      continueRender(handle);
      instance?.cleanup();
    };
  }, [src, artboard, animation, fit]);

  // Position the animation by the video's frame instead of letting Rive play it.
  useLayoutEffect(() => {
    if (!rive) return;
    const name = animation ?? rive.animationNames[0];
    if (name) rive.scrub(name, (frame / fps) * playbackRate);
  });

  return createElement('canvas', {
    ref: canvas,
    width,
    height,
    style: { width: '100%', height: '100%', display: 'block' },
  });
}

/**
 * A Rive animation, scrubbed by the timeline. Needs the `@rive-app/canvas` package
 * (`npm install @rive-app/canvas`); its runtime is downloaded on first use. It is a web
 * component, so it takes a `layer` prop for position and size. Linear animations are
 * supported; state machines react to input rather than time and are not.
 */
export const Rive = webComponent<RiveProps>('dynamic-motion:Rive', RiveInner);
