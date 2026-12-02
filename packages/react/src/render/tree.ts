/** A host element created by the React renderer. */
export interface Instance {
  type: string;
  props: Record<string, any>;
  children: Child[];
  hidden?: boolean;
}

export interface TextInstance {
  text: string;
  hidden?: boolean;
}

export type Child = Instance | TextInstance;

export interface Container {
  children: Child[];
}

/** A scene node in the JSON format the native renderer reads. */
export type WireNode = { type: string; children?: WireNode[]; [key: string]: unknown };
