// Regenerates THIRD_PARTY_LICENSES.md, which ships inside the app: `pnpm licenses:generate`.
// Covers the crates linked on each platform we release for (not build scripts or
// proc macros), the npm packages behind the frontend, and the Rust standard library.
import { execFileSync } from "node:child_process";
import {
  existsSync,
  readdirSync,
  readFileSync,
  realpathSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const APP_CRATE = "bigleaf";
const TARGETS = [
  "aarch64-apple-darwin",
  "x86_64-apple-darwin",
  "x86_64-pc-windows-msvc",
  "x86_64-unknown-linux-gnu",
];
// tailwindcss is a build tool, but its base styles end up in the stylesheet.
const EXTRA_NPM = [["packages/ui", "tailwindcss"]];
// For packages published without a license file. `sameAs` names a package from the
// same upstream with the same text; `mitCopyright` is the copyright line from their
// repository, used with the standard MIT text.
const { sameAs, mitCopyright } = JSON.parse(
  readFileSync(join(root, "scripts/license-holders.json"), "utf8"),
);
const MIT_BODY = readFileSync(join(root, "LICENSE"), "utf8").split("\n").slice(4).join("\n").trim();

const run = (command, args) =>
  execFileSync(command, args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });

/** License and notice texts in a package. Dual-licensed packages are used under MIT. */
const licenseTexts = (dir, license) => {
  const files = readdirSync(dir).filter(
    (name) =>
      /^(licen[cs]e|copying|copyright|notice|unlicense)/i.test(name) &&
      !/\.(spdx|html|rs|js)$/i.test(name) &&
      statSync(join(dir, name)).isFile(),
  );
  const mit = files.filter((name) => /mit/i.test(name));
  const useMit = /\bMIT\b/.test(license) && !/\bAND\b/.test(license) && mit.length > 0;
  return files
    .filter((name) => !useMit || mit.includes(name) || /^(notice|copyright)/i.test(name))
    .sort()
    .map((name) => readFileSync(join(dir, name), "utf8").replace(/\r\n/g, "\n").trim())
    .filter(Boolean);
};

const packages = new Map();
const add = (entry) => packages.set(`${entry.name} ${entry.version}`, entry);

const addCrates = (target) => {
  const args = ["metadata", "--format-version", "1", "--locked", "--filter-platform", target];
  const metadata = JSON.parse(run("cargo", args));
  const byId = new Map(metadata.packages.map((entry) => [entry.id, entry]));
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const queue = [metadata.packages.find((entry) => entry.name === APP_CRATE).id];
  const seen = new Set();
  while (queue.length > 0) {
    const id = queue.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    const crate = byId.get(id);
    if (crate.targets.some((entry) => entry.kind.includes("proc-macro"))) continue;
    if (crate.source) {
      const license = (crate.license ?? "see text").replaceAll("/", " OR ").replace(/\s+/g, " ");
      add({
        name: crate.name,
        version: crate.version,
        license,
        url: crate.repository ?? `https://crates.io/crates/${crate.name}`,
        source: `https://crates.io/api/v1/crates/${crate.name}/${crate.version}/download`,
        texts: licenseTexts(dirname(crate.manifest_path), license),
      });
    }
    for (const dep of nodes.get(id).deps) {
      if (dep.dep_kinds.some((entry) => entry.kind === null)) queue.push(dep.pkg);
    }
  }
};

const findNpm = (from, name) => {
  for (let dir = from; dir !== dirname(dir); dir = dirname(dir)) {
    const candidate = join(dir, "node_modules", name);
    if (existsSync(candidate)) return realpathSync(candidate);
  }
  return undefined;
};

const addNpm = () => {
  const queue = [
    realpathSync(join(root, "apps/desktop")),
    ...EXTRA_NPM.map(([from, name]) => findNpm(join(root, from), name)),
  ];
  const seen = new Set();
  while (queue.length > 0) {
    const dir = queue.pop();
    if (seen.has(dir)) continue;
    seen.add(dir);
    const manifest = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    if (dir.includes("node_modules")) {
      add({
        name: manifest.name,
        version: manifest.version,
        license: manifest.license ?? "see text",
        url: `https://www.npmjs.com/package/${manifest.name}`,
        texts: licenseTexts(dir, manifest.license ?? ""),
      });
    }
    for (const name of Object.keys(manifest.dependencies ?? {})) {
      const found = findNpm(dir, name);
      if (!found) throw new Error(`${name} is not installed; run pnpm install`);
      queue.push(found);
    }
  }
};

for (const target of TARGETS) addCrates(target);
addNpm();
add({
  name: "Rust standard library",
  version: run("rustc", ["--version"]).split(" ")[1],
  license: "MIT OR Apache-2.0",
  url: "https://github.com/rust-lang/rust",
  texts: [],
});

const withText = (entry) => {
  if (entry.texts.length > 0) return entry;
  const twin = [...packages.values()].find((other) => other.name === sameAs[entry.name]);
  if (twin) return { ...entry, texts: twin.texts };
  const holder = Object.entries(mitCopyright).find(([pattern]) =>
    new RegExp(`^${pattern}$`).test(entry.name),
  )?.[1];
  return holder && /\bMIT\b/.test(entry.license)
    ? { ...entry, texts: [`${holder}\n\n${MIT_BODY}`] }
    : entry;
};

const all = [...packages.values()]
  .map(withText)
  .sort((a, b) => a.name.localeCompare(b.name, "en") || a.version.localeCompare(b.version));

const missing = all.filter((entry) => entry.texts.length === 0);
if (missing.length > 0) {
  const list = missing.map((entry) => `${entry.name} (${entry.license}) ${entry.url}`).join("\n");
  throw new Error(`No license text for these; add them to scripts/license-holders.json:\n${list}`);
}

const label = (entry) => `${entry.name} ${entry.version}`;
const groups = new Map();
for (const entry of all) {
  for (const text of entry.texts) {
    const key = text.replace(/\s+/g, " ");
    const users = groups.get(key)?.users ?? [];
    groups.set(key, { text, users: [...users, label(entry)] });
  }
}

const mpl = all.filter((entry) => /MPL/.test(entry.license) && entry.source);
const lines = [
  "# Third-party licenses",
  "",
  "Bigleaf includes the open-source software below. Generated by `pnpm licenses:generate`; don't edit by hand.",
  "",
  "Where a package offers a choice of licenses, it is used under the one reproduced here.",
  "",
  "| Package | License |",
  "| --- | --- |",
  ...all.map((entry) => `| [${label(entry)}](${entry.url}) | ${entry.license} |`),
  "",
  "## Source code for MPL-2.0 packages",
  "",
  "These are used unmodified. Their source is available under the Mozilla Public License 2.0 from:",
  "",
  ...mpl.map((entry) => `- ${label(entry)}: ${entry.source}`),
  "",
  "## License texts",
  "",
  ...[...groups.values()]
    .sort((a, b) => b.users.length - a.users.length)
    .flatMap(({ text, users }) => {
      const fence = text.includes("```") ? "````" : "```";
      return [`### ${[...new Set(users)].join(", ")}`, "", `${fence}text`, text, fence, ""];
    }),
];
writeFileSync(join(root, "THIRD_PARTY_LICENSES.md"), lines.join("\n"));
process.stdout.write(`${all.length} packages, ${groups.size} license texts\n`);
