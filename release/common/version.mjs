// The release version is the single line of the VERSION file at the repository root. Run directly,
// this script prints it.
import { readFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");

// The public label may have two components (e.g. 0.01). Tools that need a numeric or SemVer
// version use the same components without zero padding, with a zero for the missing patch.
export function versionParts(version) {
  const match = /^(\d+)\.(\d+)(?:\.(\d+))?(-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?(\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/.exec(version);
  if (!match) throw new Error(`Invalid release version: ${version}`);
  const [, major, minor, patch = "0", prerelease = "", build = ""] = match;
  const numeric = [major, minor, patch].map((part) => part.replace(/^0+(?=\d)/, "")).join(".");
  return { numeric, prerelease, semver: `${numeric}${prerelease}${build}` };
}

export function workspaceVersion(directory = root) {
  const version = readFileSync(join(directory, "VERSION"), "utf8").trim();
  versionParts(version);
  return version;
}

// The About reading tab and the release draft share these checked-in notes.
export function currentNotes(locale, version, directory = root) {
  const notes = readFileSync(join(directory, "release", "notes", `${locale}.md`), "utf8").trim();
  const entries = notes.split(/\r?\n(?=## )/);
  if (!entries[0].startsWith(`## ${version} · `)) {
    throw new Error(`release/notes/${locale}.md must start with the notes for ${version}`);
  }
  return entries[0].trimEnd();
}

function checkWorkspace(version) {
  const { semver } = versionParts(version);
  const metadata = JSON.parse(execFileSync("cargo", ["metadata", "--locked", "--no-deps", "--format-version", "1"], {
    cwd: root, encoding: "utf8",
  }));
  for (const pkg of metadata.packages) {
    if (pkg.version !== semver) throw new Error(`${pkg.name} has version ${pkg.version}, expected ${semver}`);
  }
  for (const locale of ["zh-cn", "en"]) currentNotes(locale, version);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const version = workspaceVersion();
    if (process.argv.includes("--check")) checkWorkspace(version);
    console.log(version);
  } catch (error) { console.error(error.message); process.exitCode = 1; }
}
