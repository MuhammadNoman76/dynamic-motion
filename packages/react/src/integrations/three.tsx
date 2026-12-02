import { createElement, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactElement } from 'react';
import { useCurrentFrame, useVideoConfig } from '../core/context.js';
import { cancelRender, continueRender, delayRender } from '../core/env.js';
import { useIsWeb } from '../core/web.js';

/** What `onCreate` and `onFrame` receive. `THREE` is the three.js module. */
export interface ThreeContext {
  THREE: any;
  scene: any;
  camera: any;
  renderer: any;
  width: number;
  height: number;
}

export interface ThreeFrame extends ThreeContext {
  frame: number;
  fps: number;
  /** Seconds since the layer started. */
  time: number;
}

export interface ThreeCanvasProps {
  /** Perspective camera settings. */
  camera?: { fov?: number; near?: number; far?: number; position?: readonly [number, number, number] };
  /** Clear color. Default: transparent, so the layers below show through. */
  background?: string;
  antialias?: boolean;
  /** Build the scene. May return a function that disposes what it created. */
  onCreate: (context: ThreeContext) => void | (() => void);
  /** Update the scene for the current frame. Use `frame` or `time`, not a clock. */
  onFrame?: (context: ThreeFrame) => void;
  style?: CSSProperties;
}

/**
 * A three.js scene rendered for every frame of the video. Needs the `three` package
 * (`npm install three`) and must be used inside a web component:
 *
 * ```tsx
 * const Cube = webComponent('Cube', () => (
 *   <ThreeCanvas
 *     camera={{ position: [0, 0, 4] }}
 *     onCreate={({ THREE, scene }) => {
 *       const cube = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshNormalMaterial());
 *       cube.name = 'cube';
 *       scene.add(cube);
 *     }}
 *     onFrame={({ scene, time }) => { scene.getObjectByName('cube').rotation.y = time; }}
 *   />
 * ));
 * ```
 *
 * Libraries built on three.js, such as react-three-fiber, also work in web components
 * without this helper.
 */
export function ThreeCanvas(props: ThreeCanvasProps): ReactElement {
  if (!useIsWeb()) {
    throw new Error(
      '<ThreeCanvas> needs a browser. Use it inside a component created with webComponent().',
    );
  }
  const frame = useCurrentFrame();
  const { fps, width, height } = useVideoConfig();
  const canvas = useRef<HTMLCanvasElement>(null);
  const [context, setContext] = useState<ThreeContext | null>(null);
  const latest = useRef(props);
  latest.current = props;

  useEffect(() => {
    const handle = delayRender('loading three.js');
    let disposed = false;
    let cleanup: void | (() => void);
    let renderer: any;
    import('three')
      .then((module) => {
        if (disposed || !canvas.current) return;
        const THREE: any = (module as any).default ?? module;
        const options = latest.current;
        renderer = new THREE.WebGLRenderer({
          canvas: canvas.current,
          antialias: options.antialias ?? true,
          alpha: true,
          preserveDrawingBuffer: true,
        });
        renderer.setPixelRatio(window.devicePixelRatio || 1);
        renderer.setSize(width, height, false);
        if (options.background) renderer.setClearColor(new THREE.Color(options.background), 1);
        else renderer.setClearColor(0x000000, 0);
        const cam = options.camera ?? {};
        const camera = new THREE.PerspectiveCamera(cam.fov ?? 50, width / height, cam.near ?? 0.1, cam.far ?? 1000);
        const [px, py, pz] = cam.position ?? [0, 0, 5];
        camera.position.set(px, py, pz);
        const scene = new THREE.Scene();
        const created: ThreeContext = { THREE, scene, camera, renderer, width, height };
        cleanup = options.onCreate(created);
        setContext(created);
        continueRender(handle);
      })
      .catch((error) => {
        if (!disposed) cancelRender(error);
      });
    return () => {
      disposed = true;
      continueRender(handle);
      if (typeof cleanup === 'function') cleanup();
      renderer?.dispose();
    };
  }, [width, height]);

  useLayoutEffect(() => {
    if (!context) return;
    latest.current.onFrame?.({ ...context, frame, fps, time: frame / fps });
    context.renderer.render(context.scene, context.camera);
  });

  return createElement('canvas', {
    ref: canvas,
    style: { width: '100%', height: '100%', display: 'block', ...props.style },
  });
}
