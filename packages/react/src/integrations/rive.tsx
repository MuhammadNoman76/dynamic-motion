import { createElement, useEffect, useLayoutEffect, useRef, useState, type ReactElement } from 'react';
import { useCurrentFrame, useVideoConfig } from '../core/context.js';
import { cancelRender, continueRender, delayRender, resolveAsset } from '../core/env.js';
import { webComponent } from '../core/web.js';

export interface RiveProps {
  /** A `.riv` file: a path (relative to the entry file), an imported file or a URL. */
  src: string;
  /** Artboard name. Default: the file's default artboard. */
  artboard?: string;
  /** A linear animation to play. Default: the artboard's first animation. */
  animation?: string;
  /**
   * A state machine to run instead of a linear animation. It is simulated in steps of
   * one video frame from the start of the layer, so every frame is reproducible.
   */
  stateMachine?: string;
  /** Values for the state machine's number and boolean inputs. */
  inputs?: Record<string, number | boolean>;
  /** Trigger inputs to fire, by name, at these frames of the layer's timeline. */
  triggers?: Record<string, number | readonly number[]>;
  /** How the artboard fills the layer. Default `contain`. */
  fit?: 'contain' | 'cover' | 'fill';
  playbackRate?: number;
}

/** Load a file as bytes. `fetch` cannot read `file:` URLs; XMLHttpRequest can. */
function loadBytes(url: string): Promise<Uint8Array> {
  return new Promise((resolve, reject) => {
    const request = new XMLHttpRequest();
    request.open('GET', url);
    request.responseType = 'arraybuffer';
    request.onload = () => {
      // Local files report status 0.
      if (request.status === 0 || (request.status >= 200 && request.status < 300)) {
        resolve(new Uint8Array(request.response as ArrayBuffer));
      } else {
        reject(new Error(`<Rive>: cannot load ${url} (HTTP ${request.status})`));
      }
    };
    request.onerror = () => reject(new Error(`<Rive>: cannot load ${url}`));
    request.send();
  });
}

type Options = Pick<RiveProps, 'artboard' | 'animation' | 'stateMachine' | 'fit'>;

/**
 * One loaded Rive file driven by hand: no clock, no animation loop. Linear animations
 * are set to a time; state machines are stepped frame by frame from a fresh instance.
 */
class RiveScene {
  private artboard: any;
  private animation: any;
  private machine: any;
  /** Whole frames the state machine has been advanced. */
  private steps = 0;

  constructor(
    private readonly rive: any,
    private readonly file: any,
    private readonly renderer: any,
    private readonly canvas: HTMLCanvasElement,
    private readonly options: Options,
  ) {
    this.reset();
  }

  private release(): void {
    this.animation?.delete();
    this.machine?.delete();
    this.artboard?.delete();
    this.animation = this.machine = this.artboard = undefined;
  }

  private reset(): void {
    this.release();
    const { artboard, animation, stateMachine } = this.options;
    this.artboard = artboard ? this.file.artboardByName(artboard) : this.file.defaultArtboard();
    if (!this.artboard) throw new Error(`<Rive>: no artboard ${JSON.stringify(artboard ?? 'default')}`);
    if (stateMachine) {
      const definition = this.artboard.stateMachineByName(stateMachine);
      if (!definition) throw new Error(`<Rive>: no state machine ${JSON.stringify(stateMachine)}`);
      this.machine = new this.rive.StateMachineInstance(definition, this.artboard);
      this.machine.advanceAndApply(0);
    } else {
      const definition = animation ? this.artboard.animationByName(animation) : this.artboard.animationByIndex(0);
      if (!definition) throw new Error(`<Rive>: no animation ${JSON.stringify(animation ?? 'at index 0')}`);
      this.animation = new this.rive.LinearAnimationInstance(definition, this.artboard);
    }
    this.steps = 0;
  }

  private setInputs(inputs: RiveProps['inputs'], triggers: RiveProps['triggers'], step: number): void {
    const { SMIInput } = this.rive;
    for (let i = 0; i < this.machine.inputCount(); i++) {
      const input = this.machine.input(i);
      if (input.type === SMIInput.trigger) {
        const at = triggers?.[input.name];
        const frames = at === undefined ? [] : typeof at === 'number' ? [at] : at;
        if (frames.some((f) => Math.round(f) === step)) input.asTrigger().fire();
      } else if (inputs && input.name in inputs) {
        const value = inputs[input.name];
        if (input.type === SMIInput.bool) input.asBool().value = Boolean(value);
        else input.asNumber().value = Number(value);
      }
    }
  }

  show(frame: number, fps: number, rate: number, inputs: RiveProps['inputs'], triggers: RiveProps['triggers']): void {
    if (this.animation) {
      const a = this.animation;
      const length = a.duration / a.fps;
      let time = Math.max(0, (frame / fps) * rate);
      if (length > 0) {
        if (a.loopValue === 1) time %= length;
        else if (a.loopValue === 2) {
          const phase = time % (2 * length);
          time = phase <= length ? phase : 2 * length - phase;
        } else time = Math.min(time, length);
      }
      a.time = time;
      a.apply(1);
      this.artboard.advance(0);
    } else {
      // Always the same step size from the same start, so the result does not depend on
      // which frames this browser tab happened to render before.
      const target = Math.floor(Math.max(0, frame * rate));
      if (target < this.steps) this.reset();
      while (this.steps < target) {
        this.setInputs(inputs, triggers, this.steps);
        this.machine.advanceAndApply(1 / fps);
        this.steps++;
      }
      if (target === 0) {
        this.setInputs(inputs, undefined, -1);
        this.machine.advanceAndApply(0);
      }
    }
    const { rive, renderer, canvas } = this;
    const fits = { contain: rive.Fit.contain, cover: rive.Fit.cover, fill: rive.Fit.fill };
    renderer.clear();
    renderer.save();
    renderer.align(
      fits[this.options.fit ?? 'contain'],
      rive.Alignment.center,
      { minX: 0, minY: 0, maxX: canvas.width, maxY: canvas.height },
      this.artboard.bounds,
    );
    this.artboard.draw(renderer);
    renderer.restore();
    renderer.flush();
    rive.resolveAnimationFrame();
  }

  dispose(): void {
    this.release();
    this.renderer.delete();
    this.file.delete?.();
  }
}

function RiveInner(props: RiveProps): ReactElement {
  const { src, artboard, animation, stateMachine, inputs, triggers, fit = 'contain', playbackRate = 1 } = props;
  const frame = useCurrentFrame();
  const { fps, width, height } = useVideoConfig();
  const canvas = useRef<HTMLCanvasElement>(null);
  const [scene, setScene] = useState<RiveScene | null>(null);

  useEffect(() => {
    const handle = delayRender('loading Rive animation');
    let disposed = false;
    let created: RiveScene | undefined;
    (async () => {
      const { RuntimeLoader } = (await import('@rive-app/canvas')) as any;
      // Use the WebAssembly file that ships with the package instead of downloading it
      // from a CDN on every render.
      try {
        const wasm = ((await import('@rive-app/canvas/rive.wasm')) as { default?: unknown }).default;
        if (typeof wasm === 'string') RuntimeLoader.setWasmUrl(wasm);
      } catch {
        // Older package layouts: the runtime falls back to its default location.
      }
      const rive = await RuntimeLoader.awaitInstance();
      const file = await rive.load(await loadBytes(resolveAsset(src)));
      if (disposed || !canvas.current) return;
      created = new RiveScene(rive, file, rive.makeRenderer(canvas.current), canvas.current, {
        artboard,
        animation,
        stateMachine,
        fit,
      });
      setScene(created);
      continueRender(handle);
    })().catch((error) => {
      if (!disposed) cancelRender(error);
    });
    return () => {
      disposed = true;
      continueRender(handle);
      created?.dispose();
    };
  }, [src, artboard, animation, stateMachine, fit]);

  // Position the animation by the video's frame instead of letting Rive play it.
  useLayoutEffect(() => {
    scene?.show(frame, fps, playbackRate, inputs, triggers);
  });

  return createElement('canvas', {
    ref: canvas,
    width,
    height,
    style: { width: '100%', height: '100%', display: 'block' },
  });
}

/**
 * A Rive animation or state machine, driven by the timeline. Needs the
 * `@rive-app/canvas` package (`npm install @rive-app/canvas`); its runtime is downloaded
 * on first use. It is a web component, so it takes a `layer` prop for position and size:
 *
 * ```tsx
 * <Rive src="hero.riv" animation="idle" layer={{ width: 800, height: 600 }} />
 * <Rive src="car.riv" stateMachine="bumpy" triggers={{ bump: [20, 50] }} inputs={{ speed: 2 }} />
 * ```
 *
 * State machines advance one video frame at a time from the start of the layer, with
 * `inputs` held and `triggers` fired at the given frames, so renders are reproducible.
 */
export const Rive = webComponent<RiveProps>('dynamic-motion:Rive', RiveInner, { silent: true });
