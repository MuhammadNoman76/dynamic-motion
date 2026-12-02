export declare const REPOSITORY: string;
export declare const SUPPORTED: string[];
export declare function executableName(platform?: string): string;
export declare function assetName(platform?: string, arch?: string): string;
export declare function cacheDir(env?: Record<string, string | undefined>, platform?: string): string;
export declare function parseChecksums(text: string): Record<string, string>;
export declare function download(url: string, redirects?: number): Promise<Buffer>;
export declare function fetchNative(options: {
  version: string;
  platform?: string;
  arch?: string;
  cache?: string;
  base?: string;
  checksums?: Record<string, string>;
  log?: (message: string) => void;
}): Promise<string>;
export declare function localNative(env?: Record<string, string | undefined>): string | null;
export declare function installedNative(env?: Record<string, string | undefined>): string | null;
export declare function findNative(version: string, env?: Record<string, string | undefined>): Promise<string>;
