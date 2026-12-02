import { createContext, type ReactNode } from 'react';
import Reconciler from 'react-reconciler';
import { DefaultEventPriority, DiscreteEventPriority, NoEventPriority } from 'react-reconciler/constants.js';
import type { Child, Container, Instance, TextInstance } from './tree.js';

let currentPriority: number = NoEventPriority;
const HOST_CONTEXT = Object.freeze({});

function remove(list: Child[], child: Child): void {
  const i = list.indexOf(child);
  if (i >= 0) list.splice(i, 1);
}

function insert(list: Child[], child: Child, before: Child): void {
  remove(list, child);
  const i = list.indexOf(before);
  if (i >= 0) list.splice(i, 0, child);
  else list.push(child);
}

/**
 * A React renderer whose "DOM" is a plain tree of objects. After every commit the tree
 * is serialized into a scene description; nothing is ever painted on the JavaScript side.
 */
const hostConfig = {
  supportsMutation: true,
  supportsPersistence: false,
  supportsHydration: false,
  isPrimaryRenderer: true,
  warnsIfNotActing: false,
  rendererPackageName: '@dynamic-motion/react',
  rendererVersion: '0.2.0',
  extraDevToolsConfig: null,

  createInstance(type: string, props: Record<string, unknown>): Instance {
    return { type, props, children: [] };
  },
  createTextInstance(text: string): TextInstance {
    return { text };
  },
  appendInitialChild(parent: Instance, child: Child): void {
    parent.children.push(child);
  },
  finalizeInitialChildren: () => false,
  shouldSetTextContent: () => false,
  // React requires a non-null context object even when the renderer has nothing to pass down.
  getRootHostContext: () => HOST_CONTEXT,
  getChildHostContext: (context: unknown) => context,
  getPublicInstance: (instance: unknown) => instance,
  prepareForCommit: () => null,
  resetAfterCommit: () => {},
  preparePortalMount: () => {},

  appendChild(parent: Instance, child: Child): void {
    remove(parent.children, child);
    parent.children.push(child);
  },
  appendChildToContainer(container: Container, child: Child): void {
    remove(container.children, child);
    container.children.push(child);
  },
  insertBefore(parent: Instance, child: Child, before: Child): void {
    insert(parent.children, child, before);
  },
  insertInContainerBefore(container: Container, child: Child, before: Child): void {
    insert(container.children, child, before);
  },
  removeChild(parent: Instance, child: Child): void {
    remove(parent.children, child);
  },
  removeChildFromContainer(container: Container, child: Child): void {
    remove(container.children, child);
  },
  clearContainer(container: Container): void {
    container.children.length = 0;
  },
  commitUpdate(instance: Instance, _type: string, _oldProps: unknown, newProps: Record<string, unknown>): void {
    instance.props = newProps;
  },
  commitTextUpdate(text: TextInstance, _old: string, next: string): void {
    text.text = next;
  },
  commitMount: () => {},
  resetTextContent: () => {},
  hideInstance(instance: Instance): void {
    instance.hidden = true;
  },
  hideTextInstance(text: TextInstance): void {
    text.hidden = true;
  },
  unhideInstance(instance: Instance): void {
    instance.hidden = false;
  },
  unhideTextInstance(text: TextInstance): void {
    text.hidden = false;
  },
  detachDeletedInstance: () => {},

  // Scheduling: everything is synchronous, there is no user input to prioritise.
  scheduleTimeout: setTimeout,
  cancelTimeout: clearTimeout,
  noTimeout: -1,
  supportsMicrotasks: true,
  scheduleMicrotask: queueMicrotask,
  getCurrentUpdatePriority: () => currentPriority,
  setCurrentUpdatePriority(priority: number): void {
    currentPriority = priority;
  },
  // Every update is synchronous, including state set inside effects, so one flush after
  // rendering leaves the tree complete.
  resolveUpdatePriority: () => DiscreteEventPriority,
  shouldAttemptEagerTransition: () => false,
  trackSchedulerEvent: () => {},
  resolveEventType: () => null,
  resolveEventTimeStamp: () => -1.1,
  requestPostPaintCallback: () => {},

  // Suspense on commit, forms, transitions, scopes: not applicable to video frames.
  maySuspendCommit: () => false,
  maySuspendCommitOnUpdate: () => false,
  maySuspendCommitInSyncRender: () => false,
  preloadInstance: () => true,
  startSuspendingCommit: () => {},
  suspendInstance: () => {},
  waitForCommitToBeReady: () => null,
  getSuspendedCommitReason: () => null,
  NotPendingTransition: null,
  HostTransitionContext: createContext(null),
  resetFormInstance: () => {},
  getInstanceFromNode: () => null,
  beforeActiveInstanceBlur: () => {},
  afterActiveInstanceBlur: () => {},
  prepareScopeUpdate: () => {},
  getInstanceFromScope: () => null,
  bindToConsole: (methodName: string, args: unknown[]) =>
    Function.prototype.bind.apply((console as any)[methodName], [console, ...args] as any),
};

const reconciler = Reconciler(hostConfig as any);

/** One mounted React tree and the object tree it renders into. */
export class Root {
  readonly container: Container = { children: [] };
  private error: unknown = undefined;
  private failed = false;
  private readonly fiber: unknown;

  constructor() {
    const capture = (error: unknown) => {
      if (!this.failed) {
        this.failed = true;
        this.error = error;
      }
    };
    this.fiber = reconciler.createContainer(
      this.container,
      1, // concurrent root; updates are still flushed synchronously below
      null,
      false,
      null,
      'dm',
      capture, // uncaught: the frame is broken
      () => {}, // caught by one of the project's own error boundaries
      () => {},
      () => {},
      null,
    );
  }

  /** Render `element` and run its effects. Throws what a component threw. */
  render(element: ReactNode): void {
    this.failed = false;
    this.error = undefined;
    reconciler.updateContainerSync(element, this.fiber, null, null);
    this.flush();
  }

  /** Apply pending state updates (for example after data arrived). */
  flush(): void {
    reconciler.flushSyncWork();
    reconciler.flushPassiveEffects();
    reconciler.flushSyncWork();
    if (this.failed) {
      const error = this.error;
      this.failed = false;
      this.error = undefined;
      throw error;
    }
  }

  unmount(): void {
    try {
      reconciler.updateContainerSync(null, this.fiber, null, null);
      reconciler.flushSyncWork();
    } catch {
      // A tree that failed to render may also fail to unmount; nothing to clean up.
    }
  }
}

export { DefaultEventPriority };
