#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../..",
);

const requiredExcludedFeatures = Object.freeze([
  "automaticFailover",
  "outboundProxy",
  "configTransfer",
  "usageCostAccounting",
]);

const forbiddenRuntimeCommands = Object.freeze([
  "check_provider_limits",
  "delete_model_pricing",
  "get_default_cost_multiplier",
  "get_model_pricing",
  "get_pricing_model_source",
  "set_default_cost_multiplier",
  "set_pricing_model_source",
  "update_model_pricing",
]);

const forbiddenPaths = Object.freeze([
  "assets/contract/desktop-ui-sync.json",
  "docs/server-desktop-ui-parity-plan.md",
  "scripts/sync/convert-legacy-export.mjs",
  "scripts/sync/export-current-tokenswitch-fixtures.mjs",
  "scripts/sync/import-desktop-export.mjs",
  "scripts/sync/sync-desktop-ui.mjs",
  "scripts/sync/sync-desktop-ui.test.mjs",
  "src/domain/failover.rs",
  "src/domain/usage/pricing.rs",
  "src/domain/settings/transfer.rs",
  "web-src/src/components/providers/FailoverPriorityBadge.tsx",
  "web-src/src/components/proxy/AutoFailoverConfigPanel.tsx",
  "web-src/src/components/proxy/CircuitBreakerConfigPanel.tsx",
  "web-src/src/components/proxy/FailoverQueueManager.tsx",
  "web-src/src/components/proxy/FailoverToggle.tsx",
  "web-src/src/components/settings/GlobalProxySettings.tsx",
  "web-src/src/components/settings/ImportExportSection.tsx",
  "web-src/src/components/usage/ModelsDevPickerDialog.tsx",
  "web-src/src/components/usage/PricingConfigPanel.tsx",
  "web-src/src/components/usage/PricingEditModal.tsx",
  "web-src/src/desktop-theme.css",
  "web-src/src/ServerDesktopApp.tsx",
  "web-src/src/hooks/useGlobalProxy.ts",
  "web-src/src/hooks/useImportExport.ts",
  "web-src/src/hooks/useProxyConfig.ts",
  "web-src/src/lib/api/failover.ts",
  "web-src/src/lib/api/globalProxy.ts",
  "web-src/src/lib/query/failover.ts",
]);

const rustRemovedFeaturePatterns = Object.freeze([
  [
    "automatic failover",
    /\b(?:FailoverStore|FailoverQueue|AutoFailover|CircuitBreaker(?:Config|State)?)\b|\b(?:auto_failover|failover_store|circuit_breaker)\b/,
  ],
  [
    "outbound proxy configuration",
    /\b(?:GlobalProxyConfig|OutboundProxy|SystemProxy)\b|\b(?:global_proxy|outbound_proxy|system_proxy|proxy_url)\b/,
  ],
  [
    "generic config transfer",
    /\b(?:ConfigTransfer|ImportConfig|ExportConfig)\b|\b(?:import_config|export_config|config_transfer)\b/,
  ],
]);

const webRemovedFeaturePatterns = Object.freeze([
  [
    "automatic failover",
    /\b(?:FailoverPriorityBadge|AutoFailoverConfigPanel|CircuitBreakerConfigPanel|FailoverQueueManager|FailoverToggle|useFailover)\b/,
  ],
  [
    "outbound proxy configuration",
    /\b(?:GlobalProxySettings|useGlobalProxy|globalProxyApi|proxyUrl|httpProxy|httpsProxy|allProxy|systemProxy)\b/,
  ],
  [
    "generic config transfer",
    /\b(?:ImportExportSection|ImportExportPanel|useImportExport|importConfig|exportConfig|configTransfer)\b/,
  ],
]);

function walkFiles(root, extensions) {
  if (!fs.existsSync(root)) return [];
  const files = [];
  const stack = [root];
  while (stack.length > 0) {
    const current = stack.pop();
    for (const entry of fs.readdirSync(current, { withFileTypes: true })) {
      const absolutePath = path.join(current, entry.name);
      if (entry.isDirectory()) {
        if (entry.name !== "node_modules" && entry.name !== "dist")
          stack.push(absolutePath);
      } else if (extensions.has(path.extname(entry.name))) {
        files.push(absolutePath);
      }
    }
  }
  return files.sort();
}

function matchingBrace(source, openingBrace) {
  let depth = 0;
  let quote = null;
  let escaped = false;
  let lineComment = false;
  let blockCommentDepth = 0;
  let rawStringTerminator = null;
  for (let index = openingBrace; index < source.length; index += 1) {
    const char = source[index];
    const next = source[index + 1];
    if (rawStringTerminator) {
      if (source.startsWith(rawStringTerminator, index)) {
        index += rawStringTerminator.length - 1;
        rawStringTerminator = null;
      }
      continue;
    }
    if (lineComment) {
      if (char === "\n") lineComment = false;
      continue;
    }
    if (blockCommentDepth > 0) {
      if (char === "/" && next === "*") {
        blockCommentDepth += 1;
        index += 1;
      }
      if (char === "*" && next === "/") {
        blockCommentDepth -= 1;
        index += 1;
      }
      continue;
    }
    if (quote) {
      if (escaped) {
        escaped = false;
      } else if (char === "\\") {
        escaped = true;
      } else if (char === quote) {
        quote = null;
      }
      continue;
    }
    if (char === "/" && next === "/") {
      lineComment = true;
      index += 1;
      continue;
    }
    if (char === "/" && next === "*") {
      blockCommentDepth = 1;
      index += 1;
      continue;
    }
    const rawString = source
      .slice(index)
      .match(/^(?:b|c)?r(#{0,255})"/);
    if (rawString) {
      rawStringTerminator = `"${rawString[1]}`;
      index += rawString[0].length - 1;
      continue;
    }
    if (char === '"') {
      quote = char;
      continue;
    }
    if (char === "'") {
      const character = source
        .slice(index)
        .match(/^'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^'\\])'/)?.[0];
      if (character) index += character.length - 1;
      continue;
    }
    if (char === "{") depth += 1;
    if (char === "}") {
      depth -= 1;
      if (depth === 0) return index;
    }
  }
  throw new Error("unbalanced Rust block while excluding #[cfg(test)] source");
}

export function stripCfgTestModules(source) {
  let result = source;
  const modulePattern = /#\[cfg\(test\)\]\s*(?:#\[[^\]]+\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+[A-Za-z_][A-Za-z0-9_]*\s*\{/g;
  while (true) {
    modulePattern.lastIndex = 0;
    const match = modulePattern.exec(result);
    if (!match) return result;
    const start = match.index;
    const openingBrace = start + match[0].lastIndexOf("{");
    const end = matchingBrace(result, openingBrace);
    result = `${result.slice(0, start)}\n${result.slice(end + 1)}`;
  }
}

// Out-of-line modules inherit their crate root's cfg(test). Only recognize
// explicit declarations in declaration-only crate roots, and revoke exclusion if any
// other production source names that module or one of its source files. This
// is deliberately narrower than a general Rust module resolver.
export function cfgTestExternalSourcePaths(sources) {
  const excluded = new Set();
  const declaration = /^#\[cfg\(test\)\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;/gm;
  const escapePattern = (value) => value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  for (const crateRoot of ["src/lib.rs", "src/main.rs"]) {
    const rootSource = stripCfgTestModules(sources[crateRoot] ?? "");
    // Comments, literals, path attributes or other code need a richer resolver;
    // do not infer a test-only file from a lookalike declaration inside them.
    const otherRootCode = rootSource.replace(declaration, "").replace(
      /^(?:pub(?:\([^)]*\))?\s+)?mod\s+[A-Za-z_][A-Za-z0-9_]*\s*;/gm, "",
    ).trim();
    if (otherRootCode) continue;
    for (const match of rootSource.matchAll(declaration)) {
      const module = match[1];
      const prefix = `src/${module}/`;
      const candidates = Object.keys(sources).filter((name) =>
        name === `src/${module}.rs` || name.startsWith(prefix));
      if (!sources[`src/${module}.rs`] && !sources[`${prefix}mod.rs`]) continue;
      const names = new Set([module]);
      for (const candidate of candidates) {
        const basename = path.posix.basename(candidate, ".rs");
        if (basename !== "mod") names.add(basename);
      }
      const reference = new RegExp(`\\b(?:${[...names].map(escapePattern).join("|")})\\b`);
      const productionReference = Object.entries(sources).some(([name, source]) => {
        if (candidates.includes(name)) return false;
        const production = stripCfgTestModules(source);
        const withoutOwnGate = name === crateRoot
          ? production.slice(0, match.index) + production.slice(match.index + match[0].length)
          : production;
        return reference.test(withoutOwnGate);
      });
      if (!productionReference) candidates.forEach((name) => excluded.add(name));
    }
  }
  return excluded;
}

export function sourceBoundaryViolations(relativePath, source, { testOnly = false } = {}) {
  const violations = [];
  const extension = path.extname(relativePath);
  if (extension === ".rs") {
    const production = testOnly ? "" : stripCfgTestModules(source);
    for (const [label, pattern] of rustRemovedFeaturePatterns) {
      if (pattern.test(production))
        violations.push(`${relativePath}: ${label} symbol`);
    }
    if (relativePath !== "src/infra/http.rs") {
      if (/reqwest::Client::(?:new|builder)\s*\(/.test(production)) {
        violations.push(
          `${relativePath}: production reqwest client bypasses direct_client builder`,
        );
      }
    }
    if (
      relativePath !== "src/infra/http.rs" &&
      /reqwest::Proxy\b|\.proxy\s*\(/.test(production)
    ) {
      violations.push(
        `${relativePath}: production outbound proxy bypasses the shared transport`,
      );
    }
  }
  if ([".ts", ".tsx", ".js", ".jsx"].includes(extension)) {
    for (const [label, pattern] of webRemovedFeaturePatterns) {
      if (pattern.test(source))
        violations.push(`${relativePath}: ${label} symbol`);
    }
  }
  return violations;
}

export function contractBoundaryViolations(runtimeContract) {
  const violations = [];
  const excluded = new Set(
    (runtimeContract.excludedFeatures ?? []).map((feature) => feature.id),
  );
  for (const feature of requiredExcludedFeatures) {
    if (!excluded.has(feature)) {
      violations.push(`web runtime contract must exclude ${feature}`);
    }
  }
  for (const command of runtimeContract.commands ?? []) {
    if (
      requiredExcludedFeatures.includes(command.feature) &&
      command.implemented
    ) {
      violations.push(
        `removed feature command remains implemented: ${command.name}`,
      );
    }
    if (forbiddenRuntimeCommands.includes(command.name)) {
      violations.push(`removed usage cost command remains registered: ${command.name}`);
    }
  }

  return violations;
}

export function providerEditorBoundaryViolations(sources) {
  const violations = [];
  const app = sources["web-src/src/ServerApp.tsx"] ?? "";
  if (!app.includes("@/server/providers/bundles/ProviderBundlesPage")) {
    violations.push(
      "web-src/src/ServerApp.tsx: missing Server-only Provider Bundle boundary",
    );
  }
  for (const forbiddenImport of [
    "@/hooks/useProviderActions",
    "@/server/providers/useServerProviderActions",
  ]) {
    if (!app.includes(forbiddenImport)) continue;
    violations.push(
      `web-src/src/ServerApp.tsx: imports obsolete Provider action dispatcher ${forbiddenImport}`,
    );
  }

  const bundlesPage =
    sources["web-src/src/server/providers/bundles/ProviderBundlesPage.tsx"] ?? "";
  if (!bundlesPage.includes("./ProviderBundleEditor")) {
    violations.push(
      "web-src/src/server/providers/bundles/ProviderBundlesPage.tsx: missing Provider Bundle editor boundary",
    );
  }

  const bundleEditor =
    sources["web-src/src/server/providers/bundles/ProviderBundleEditor.tsx"] ?? "";
  if (!bundleEditor.includes("@/lib/api/providers")) {
    violations.push(
      "web-src/src/server/providers/bundles/ProviderBundleEditor.tsx: missing Server Provider API boundary",
    );
  }
  if (!bundleEditor.includes("@/server/providerRegistry")) {
    violations.push(
      "web-src/src/server/providers/bundles/ProviderBundleEditor.tsx: missing authoritative Provider Registry boundary",
    );
  }

  const providerDraft =
    sources["web-src/src/server/providers/editor/providerDraft.ts"] ?? "";
  for (const requiredImport of [
    "@/server/directProviderPresets",
    "@/server/providerRegistry",
  ]) {
    if (!providerDraft.includes(requiredImport)) {
      violations.push(
        `web-src/src/server/providers/editor/providerDraft.ts: missing ${requiredImport} boundary`,
      );
    }
  }
  return violations;
}

export function auditServerProductBoundary(root = repoRoot) {
  const violations = [];
  for (const relativePath of forbiddenPaths) {
    if (fs.existsSync(path.join(root, relativePath))) {
      violations.push(`${relativePath}: removed feature file exists`);
    }
  }
  const rustSources = Object.fromEntries(
    walkFiles(path.join(root, "src"), new Set([".rs"])).map((absolutePath) => [
      path.relative(root, absolutePath).replaceAll(path.sep, "/"),
      fs.readFileSync(absolutePath, "utf8"),
    ]),
  );
  const testOnlyRustFiles = cfgTestExternalSourcePaths(rustSources);
  for (const absolutePath of [
    ...Object.keys(rustSources).map((name) => path.join(root, name)),
    ...walkFiles(
      path.join(root, "web-src", "src"),
      new Set([".ts", ".tsx", ".js", ".jsx"]),
    ),
  ]) {
    const relativePath = path
      .relative(root, absolutePath)
      .replaceAll(path.sep, "/");
    violations.push(
      ...sourceBoundaryViolations(
        relativePath,
        fs.readFileSync(absolutePath, "utf8"),
        { testOnly: testOnlyRustFiles.has(relativePath) },
      ),
    );
  }

  const directHttp = fs.readFileSync(
    path.join(root, "src/infra/http.rs"),
    "utf8",
  );
  if (!/reqwest::Client::builder\(\)\s*\.no_proxy\(\)/.test(directHttp)) {
    violations.push(
      "src/infra/http.rs: direct builder must explicitly disable proxies",
    );
  }
  const runtimeContract = JSON.parse(
    fs.readFileSync(
      path.join(root, "assets/contract/web-runtime-contract.json"),
      "utf8",
    ),
  );
  const runtimeDescriptions = [
    runtimeContract.product,
    ...[
      ...(runtimeContract.retainedFeatures ?? []),
      ...(runtimeContract.hiddenFeatures ?? []),
      ...(runtimeContract.excludedFeatures ?? []),
    ].flatMap((feature) => [feature.label, feature.reason]),
    ...(runtimeContract.commands ?? []).map((command) => command.notes),
  ]
    .filter(Boolean)
    .join("\n")
    .toLowerCase();
  if (runtimeDescriptions.includes("desktop")) {
    violations.push("web runtime contract may describe only Server-native commands");
  }
  violations.push(...contractBoundaryViolations(runtimeContract));
  const providerEditorPaths = [
    "web-src/src/ServerApp.tsx",
    "web-src/src/server/providers/bundles/ProviderBundlesPage.tsx",
    "web-src/src/server/providers/bundles/ProviderBundleEditor.tsx",
    "web-src/src/server/providers/editor/providerDraft.ts",
  ];
  violations.push(
    ...providerEditorBoundaryViolations(
      Object.fromEntries(
        providerEditorPaths.map((relativePath) => [
          relativePath,
          fs.readFileSync(path.join(root, relativePath), "utf8"),
        ]),
      ),
    ),
  );
  return violations;
}

function main() {
  const violations = auditServerProductBoundary();
  if (violations.length > 0) {
    throw new Error(
      `Server product boundary violations:\n${violations.join("\n")}`,
    );
  }
  console.log(
    "server product boundary ok: server-native UI, deterministic routing, direct HTTP, scoped data transfer",
  );
}

if (
  process.argv[1] &&
  path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  main();
}
