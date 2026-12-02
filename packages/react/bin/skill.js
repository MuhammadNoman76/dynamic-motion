// `dmotion skill ...`: the agent skill that ships with this package. A skill is a folder
// with a SKILL.md that tells a coding agent how to use Dynamic Motion; installing it
// means copying that folder to where the agent looks for skills.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const SKILL_NAME = 'dynamic-motion';

const here = (() => {
  try {
    return path.dirname(fileURLToPath(import.meta.url));
  } catch {
    return process.cwd();
  }
})();

/** The skill folder: inside the installed package, or in a checkout of the repository. */
export function skillSource(base = here) {
  const candidates = [
    path.join(base, '..', 'skills', SKILL_NAME),
    path.join(base, '..', '..', '..', 'skills', SKILL_NAME),
  ];
  return candidates.find((dir) => fs.existsSync(path.join(dir, 'SKILL.md'))) ?? null;
}

function files(dir, prefix = '') {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory()
      ? files(path.join(dir, entry.name), `${prefix}${entry.name}/`)
      : [`${prefix}${entry.name}`],
  );
}

/** Copy the skill into `target` (replacing an older copy). Returns the files written. */
export function installSkill(target, source = skillSource()) {
  if (!source) throw new Error('The skill files are missing from this installation.');
  fs.rmSync(target, { recursive: true, force: true });
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.cpSync(source, target, { recursive: true });
  return files(target);
}

const USAGE = `usage: dmotion skill install [--global | --dir <skills folder>]
       dmotion skill path

  install            copy the skill to ./.claude/skills/${SKILL_NAME} (this project)
  install --global   copy it to ~/.claude/skills/${SKILL_NAME} (all your projects)
  install --dir DIR  copy it to DIR/${SKILL_NAME} (another agent's skills folder)
  path               print where the skill is inside this package`;

/** Run `dmotion skill <args>`. Returns the process exit code. */
export function skillCommand(args, options = {}) {
  const { cwd = process.cwd(), home = os.homedir(), log = console.log, source = skillSource() } = options;
  const [action, ...rest] = args;
  if (action === 'path') {
    if (!source) {
      log('The skill files are missing from this installation.');
      return 1;
    }
    log(source);
    return 0;
  }
  if (action !== 'install') {
    log(USAGE);
    return action === undefined || action === '--help' || action === '-h' ? 0 : 1;
  }
  let folder = path.join(cwd, '.claude', 'skills');
  for (let i = 0; i < rest.length; i++) {
    if (rest[i] === '--global') folder = path.join(home, '.claude', 'skills');
    else if (rest[i] === '--dir' && rest[i + 1]) folder = path.resolve(cwd, rest[++i]);
    else {
      log(`unexpected argument ${JSON.stringify(rest[i])}\n\n${USAGE}`);
      return 1;
    }
  }
  try {
    const target = path.join(folder, SKILL_NAME);
    const written = installSkill(target, source);
    log(`Installed the ${SKILL_NAME} skill (${written.length} files) in ${target}`);
    return 0;
  } catch (error) {
    log(`Cannot install the skill: ${error.message}`);
    return 1;
  }
}
