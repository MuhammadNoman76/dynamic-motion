export declare const SKILL_NAME: string;
export declare function skillSource(base?: string): string | null;
export declare function installSkill(target: string, source?: string | null): string[];
export declare function skillCommand(
  args: string[],
  options?: { cwd?: string; home?: string; log?: (message: string) => void; source?: string | null },
): number;
