#!/usr/bin/env node

// The project is TokenSwitch. The retired brand (built here from parts so this
// file does not match itself) may only appear where it names the external
// upstream project for license attribution, or inside evidence recorded before
// the rename whose bytes are pinned by digests and Git objects.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../..",
);
const retiredBrand = new RegExp(["c", "c[-_. ]?", "switch"].join(""), "i");

// Exact number of lines each file may keep. A new mention, even inside an
// allowed file, fails the audit.
const allowedLineCounts = new Map([
  // Upstream attribution and provenance enforcement.
  ["THIRD_PARTY_NOTICES.md", 1],
  ["SOURCE_PROVENANCE.json", 2],
  ["scripts/audit/audit-source-provenance.mjs", 1],
  // Immutable reference-delta ledgers: legacy v1 fields and observations are
  // compared byte-for-byte with the commits that recorded them.
  ["assets/contract/antigravity-reference-delta.json", 1],
  ["assets/contract/claude-reference-delta.json", 2],
  ["assets/contract/codebuddy-reference-delta.json", 4],
  ["assets/contract/codex-reference-delta.json", 3],
  ["assets/contract/grok-reference-delta.json", 8],
  ["assets/contract/kiro-reference-delta.json", 5],
  ["assets/contract/qoder-reference-delta.json", 2],
  ["assets/contract/provider-enhancement-committed-target.json", 1],
  // Audits that recognise the legacy format tags of those ledgers or map
  // their legacy names to the current ones.
  ["scripts/audit/audit-codebuddy-reference-delta.mjs", 1],
  ["scripts/audit/audit-grok-reference-delta.mjs", 3],
  ["scripts/audit/audit-kiro-reference-delta.mjs", 2],
  ["scripts/audit/audit-qoder-reference-delta.mjs", 1],
  ["scripts/audit/audit-provider-enhancement-committed-target.mjs", 1],
]);

// Tracked and new files only: ignored build output and local binaries never
// reach the repository.
function repositoryFiles(root) {
  return execFileSync(
    "git",
    ["-C", root, "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
    { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 },
  )
    .split("\0")
    .filter((pathName) => pathName && fs.statSync(path.join(root, pathName), { throwIfNoEntry: false })?.isFile())
    .sort();
}

export function brandViolations(pathName, source) {
  const violations = [];
  if (retiredBrand.test(pathName)) {
    violations.push(`${pathName}: file path uses the retired brand`);
  }
  if (source === null) return violations;
  const lines = [];
  source.split("\n").forEach((line, index) => {
    if (retiredBrand.test(line)) lines.push(index + 1);
  });
  const allowed = allowedLineCounts.get(pathName) ?? 0;
  if (lines.length !== allowed) {
    violations.push(
      allowed === 0
        ? `${pathName}:${lines.join(",")}: retired brand name`
        : `${pathName}: ${lines.length} retired brand lines (${lines.join(",")}), expected ${allowed}`,
    );
  }
  return violations;
}

export function auditBrandName(root = repoRoot) {
  const violations = [];
  for (const pathName of repositoryFiles(root)) {
    const content = fs.readFileSync(path.join(root, pathName));
    const source = content.includes(0) ? null : content.toString("utf8");
    violations.push(...brandViolations(pathName, source));
  }
  return violations;
}

function main() {
  const violations = auditBrandName();
  if (violations.length > 0) {
    throw new Error(`Retired brand references:\n${violations.join("\n")}`);
  }
  console.log("brand audit ok: only TokenSwitch names outside recorded evidence");
}

if (
  process.argv[1] &&
  path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  main();
}
