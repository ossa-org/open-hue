import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const OUTPUT = "THIRD-PARTY-LICENSES.txt";
const ALLOWED = new Set([
  "0BSD",
  "Apache-2.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "BSL-1.0",
  "CC0-1.0",
  "ISC",
  "MIT",
  "MIT-0",
  "MPL-2.0",
  "Unicode-3.0",
  "Unlicense",
  "Zlib",
]);

const run = (command, args) =>
  JSON.parse(execFileSync(command, args, { encoding: "utf8", maxBuffer: 1 << 28 }));

/** Reads an SPDX expression: one side of OR is enough, both sides of AND are needed. */
function isAllowed(expression) {
  const tokens = expression.replaceAll("/", " OR ").match(/\(|\)|[^\s()]+/g) ?? [];
  const either = () => {
    let result = both();
    while (tokens[0] === "OR") {
      tokens.shift();
      const right = both();
      result ||= right;
    }
    return result;
  };
  const both = () => {
    let result = single();
    while (tokens[0] === "AND") {
      tokens.shift();
      const right = single();
      result &&= right;
    }
    return result;
  };
  const single = () => {
    const token = tokens.shift();
    if (token === "(") {
      const result = either();
      tokens.shift();
      return result;
    }
    if (tokens[0] === "WITH") {
      tokens.splice(0, 2);
    }
    return ALLOWED.has(token);
  };
  return either();
}

function textsIn(directory) {
  return readdirSync(directory, { withFileTypes: true })
    .filter((entry) => entry.isFile() && /^(licen[cs]e|copying|notice|unlicense)/i.test(entry.name))
    .map((entry) => readFileSync(join(directory, entry.name), "utf8").replaceAll("\r\n", "\n").trim())
    .filter(Boolean);
}

/** The machines a package is built for. */
const MACHINES = [
  "x86_64-unknown-linux-gnu",
  "aarch64-unknown-linux-gnu",
  "armv7-unknown-linux-gnueabihf",
  "riscv64gc-unknown-linux-gnu",
];
const SHIPPED = "open-hue-plugin";

/** Every crate the package is built from on one machine, without the ones only tests use. */
function cratesOn(machine) {
  const { packages, resolve, workspace_members: own } = run("cargo", [
    "metadata",
    "--format-version",
    "1",
    "--locked",
    "--filter-platform",
    machine,
  ]);
  const nodes = new Map(resolve.nodes.map((node) => [node.id, node]));
  const used = new Set();
  const visit = (id) => {
    if (used.has(id)) {
      return;
    }
    used.add(id);
    for (const { pkg, dep_kinds: kinds } of nodes.get(id).deps) {
      if (kinds.some(({ kind }) => kind !== "dev")) {
        visit(pkg);
      }
    }
  };
  visit(packages.find(({ name }) => name === SHIPPED).id);
  return packages.filter(({ id }) => used.has(id) && !own.includes(id));
}

function crates() {
  const all = new Map(MACHINES.flatMap(cratesOn).map((one) => [one.id, one]));
  return [...all.values()].map(({ name, version, license, repository, manifest_path: manifest }) => ({
    name: `${name} ${version}`,
    license: license ?? "",
    home: repository ?? `https://crates.io/crates/${name}`,
    texts: textsIn(dirname(manifest)),
  }));
}

const parts = crates().sort((a, b) => a.name.localeCompare(b.name, "en"));
const refused = parts.filter(({ license }) => !isAllowed(license));
if (refused.length > 0) {
  for (const { name, license } of refused) {
    console.error(`${name}: "${license}" is not on the list of accepted licences`);
  }
  process.exit(1);
}

const byText = new Map();
for (const part of parts) {
  for (const text of part.texts) {
    byText.set(text, [...(byText.get(text) ?? []), part.name]);
  }
}
const rule = "=".repeat(80);
const content = [
  "Open Hue is built from the packages below. Each stays under its own licence.",
  "The licence texts that came with the packages follow the list.",
  "",
  ...parts.map(({ name, license, home }) => `${name}\n  ${license}\n  ${home}`),
  ...[...byText].map(([text, names]) => `\n${rule}\n${names.join(", ")}\n${rule}\n\n${text}`),
  "",
].join("\n");

if (process.argv.includes("--check")) {
  if (readFileSync(OUTPUT, "utf8") !== content) {
    console.error(`${OUTPUT} is out of date. Run pnpm licenses:update.`);
    process.exit(1);
  }
} else {
  writeFileSync(OUTPUT, content);
}
const silent = parts.filter(({ texts }) => texts.length === 0).map(({ name }) => name);
console.log(`${parts.length} packages, ${byText.size} texts, ${silent.length} without a text of their own`);
if (silent.length > 0 && process.argv.includes("--verbose")) {
  console.log(silent.join("\n"));
}
