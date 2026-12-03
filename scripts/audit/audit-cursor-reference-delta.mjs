#!/usr/bin/env node

import crypto from "node:crypto";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const repoRoot = path.resolve(new URL("../..", import.meta.url).pathname);
const contractPath = path.join(repoRoot, "assets/contract/cursor-reference-delta.json");
const registryPath = path.join(repoRoot, "assets/contract/provider-registry.json");
// Old protocol and receipt fixtures describe the final executable Cursor release.
const lastCursorCommit = "da751ef7033235ffe4e46277f0a5309f6ff685a0";
const archived = file => gitFile(repoRoot, lastCursorCommit, file);
const checkSources = process.argv.includes("--check-sources");

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function sha256(value) {
  return crypto.createHash("sha256").update(value).digest("hex");
}

function canonical(value) {
  if (Array.isArray(value)) return value.map(canonical);
  if (value && typeof value === "object") {
    return Object.fromEntries(
      Object.entries(value)
        .sort(([left], [right]) => left.localeCompare(right))
        .map(([key, nested]) => [key, canonical(nested)]),
    );
  }
  return value;
}

function objectDigest(value) {
  return sha256(JSON.stringify(canonical(value)));
}

const commitPattern = /^[a-f0-9]{40}$/;
const digestPattern = /^[a-f0-9]{64}$/;

function safeRelative(value, label) {
  assert(
    typeof value === "string" &&
      value.length > 0 &&
      !path.isAbsolute(value) &&
      !value.split("/").includes(".."),
    `${label} is not a safe relative path`,
  );
}

function gitTree(repository, commit) {
  return execFileSync("git", ["-C", repository, "rev-parse", `${commit}^{tree}`], {
    encoding: "utf8",
  }).trim();
}

function gitFile(repository, commit, filePath, encoding = "utf8") {
  return execFileSync("git", ["-C", repository, "show", `${commit}:${filePath}`], {
    encoding,
    maxBuffer: 64 * 1024 * 1024,
  });
}

const contract = JSON.parse(fs.readFileSync(contractPath, "utf8"));
assert(
  contract.format === "tokenswitch-cursor-reference-delta" &&
    contract.schemaVersion === 2 &&
    contract.legacySchemaVersion === 1,
  "Cursor reference delta format changed",
);
assert(
  Number.isFinite(Date.parse(contract.capturedAt)) &&
    Number.isFinite(Date.parse(contract.updatedAt)) &&
    Date.parse(contract.updatedAt) >= Date.parse(contract.capturedAt),
  "Cursor evidence timestamps are invalid",
);
assert(
  contract.policy?.externalSources === "read_only_optional_audit_input_never_runtime_dependency",
  "Cursor external-source boundary changed",
);
for (const invariant of [
  "no pool",
  "no rotation",
  "no rail fallback",
  "no cross-account fallback",
  "no cross-Provider fallback",
]) {
  assert(contract.policy?.scope?.includes(invariant), `Cursor scope lost ${invariant}`);
}
assert(
  contract.policy?.liveEvidence?.includes("separate real receipts") &&
    contract.policy.liveEvidence.includes("never upgrades either rail"),
  "Cursor fixture/live evidence boundary changed",
);
assert(
  contract.observationPolicy?.history ===
    "append_only; every legacy schema v1 content field is immutable" &&
    contract.observationPolicy?.sourceReadMode === "read_only_committed_git_objects" &&
    contract.observationPolicy?.targetReadMode === "committed_git_objects" &&
    contract.observationPolicy?.externalVerification?.includes(
      "never a build, test, release, or runtime dependency",
    ),
  "Cursor observation policy changed",
);

const immutableLegacyDigests = new Map([
  ["capturedAt", "18aca4884d737a6e7c2c3ee61b8abd0b8d19239c34d2385637cd99769060390e"],
  ["policy", "c081934b7b7cf9445c6af548e0e4a752627041d2f1722e824d2f32915d3ade7f"],
  ["sources", "c3bd85a7b0c6633d14b8e7e08aa986f56d8e125cdba7b946f1be1b9fea908f78"],
  [
    "incrementalReview",
    "be61f22aef092e51373d2abace4b32608efecae219a5de0eb2078ea6cd552b08",
  ],
  [
    "registryTruth",
    "9e474b418412d1206b36a0cdb4923496e468f326b9e5fbd083f852ef06951406",
  ],
  [
    "capabilities",
    "d31d921ec16ed80f5f29e247acbc65a7d8c84f24416ff0e19924f1f79c687fd2",
  ],
  [
    "enhancements",
    "1a514afdf423c65b96501c356bd111e0164937d7299969d5d89cb31d74a211ee",
  ],
  [
    "providerLifecycle",
    "91ea0887a580b714305f20bf3bd6a78306d458d967fd0502322385ac45c11898",
  ],
  [
    "realAcceptance",
    "b4db1d12757a40a5b2934a6cc0eb10d1fb6ca235cb05caa60410a671b8c26cb7",
  ],
  [
    "protobufFixtures",
    "5091d5aebf02af15fb01ceabc7a6f90ac54069ec01e73a360e43c5780a580244",
  ],
]);
for (const [field, digest] of immutableLegacyDigests) {
  assert(objectDigest(contract[field]) === digest, `Cursor legacy ${field} history changed`);
}

const sourceById = new Map();
const sourceRootById = new Map();
const sourceFileById = new Map();
for (const source of contract.sources ?? []) {
  assert(
    source.id && source.rootEnv && source.defaultRelativeRoot,
    "Cursor source metadata is incomplete",
  );
  assert(!sourceById.has(source.id), `duplicate Cursor source ${source.id}`);
  assert(commitPattern.test(source.commit), `${source.id} has an invalid commit`);
  assert(
    source.previousReviewedCommit === "a3ca33fa6442b59adc42976c795709eaf5351109",
    `${source.id} previous review point changed`,
  );
  assert(
    Array.isArray(source.files) && source.files.length === 6,
    `${source.id} must retain six reviewed evidence files`,
  );
  const sourceRoot = path.resolve(
    repoRoot,
    process.env[source.rootEnv] || source.defaultRelativeRoot,
  );
  const fileByPath = new Map();
  for (const file of source.files) {
    safeRelative(file.path, `${source.id} evidence path`);
    assert(!fileByPath.has(file.path), `${source.id} repeats ${file.path}`);
    assert(
      digestPattern.test(file.sha256),
      `${source.id}:${file.path} has invalid SHA-256`,
    );
    fileByPath.set(file.path, file);
    if (checkSources) {
      assert(fs.existsSync(sourceRoot), `${source.id} source root is unavailable`);
      const content = gitFile(sourceRoot, source.commit, file.path, null);
      assert(
        sha256(content) === file.sha256,
        `${source.id}:${file.path} drifted from the reviewed Git object`,
      );
    }
  }
  sourceById.set(source.id, source);
  sourceRootById.set(source.id, sourceRoot);
  sourceFileById.set(source.id, fileByPath);
}
assert(sourceById.size === 1 && sourceById.has("omniroute"), "Cursor source set changed");

const immutableSourceSnapshotDigests = new Map([
  [
    "omniroute-2026-09-19",
    "821050b62be6a73e50f2d2c34272c3384cdd5fefdc1f64a418d32c891bc46638",
  ],
  [
    "omniroute-2026-09-28",
    "ccbe64eba0971cafa2b8f7ede29b516857c3e182dc4221bdcc5e430beba60add",
  ],
]);
const expectedSourceSnapshotHeads = new Map([
  [
    "omniroute-2026-09-19",
    {
      commit: "02c663cdd0e8577bdcf2b01a44046bcd46dc6a7a",
      tree: "25b36e4993a8cc52da22b3d0b0aa26bd4c60426b",
    },
  ],
  [
    "omniroute-2026-09-28",
    {
      commit: "443d66996d69d7ecf887fd61158404a3cca1b192",
      tree: "8d1c312f61d115767c9478416cb039750eaf113a",
    },
  ],
]);
const sourceSnapshotById = new Map();
for (const snapshot of contract.sourceSnapshots ?? []) {
  assert(snapshot.id && !sourceSnapshotById.has(snapshot.id), "duplicate Cursor source snapshot");
  const source = sourceById.get(snapshot.sourceId);
  assert(source, `${snapshot.id} references an unknown source`);
  const expectedHead = expectedSourceSnapshotHeads.get(snapshot.id);
  assert(
    snapshot.repository === "OmniRoute" &&
      expectedHead?.commit === snapshot.headCommit &&
      expectedHead?.tree === snapshot.headTree &&
      commitPattern.test(snapshot.headCommit) &&
      commitPattern.test(snapshot.headTree),
    `${snapshot.id} has invalid committed source identity`,
  );
  assert(
    snapshot.worktreeClean === false &&
      snapshot.worktreeChangesExcluded === true &&
      snapshot.excludedWorktreeEntries === 22 &&
      snapshot.readMode === "read_only_committed_git_objects",
    `${snapshot.id} does not explicitly exclude the dirty worktree`,
  );
  assert(
    immutableSourceSnapshotDigests.get(snapshot.id) === objectDigest(snapshot),
    `${snapshot.id} changed after it was recorded`,
  );
  if (checkSources) {
    assert(
      gitTree(sourceRootById.get(snapshot.sourceId), snapshot.headCommit) ===
        snapshot.headTree,
      `${snapshot.id} HEAD tree drifted`,
    );
  }
  sourceSnapshotById.set(snapshot.id, snapshot);
}
assert(
  sourceSnapshotById.size === immutableSourceSnapshotDigests.size,
  "Cursor source snapshot history is incomplete",
);

const incrementalReview = contract.incrementalReview;
assert(incrementalReview?.id === "CUR-N2", "Cursor incremental review id changed");
assert(
  incrementalReview.fromCommit === "a3ca33fa6442b59adc42976c795709eaf5351109" &&
    incrementalReview.toCommit === "02c663cdd0e8577bdcf2b01a44046bcd46dc6a7a",
  "Cursor incremental review range changed",
);
assert(
  incrementalReview.reviewedCommittedObjects === 6 &&
    incrementalReview.excludedWorktreeEntries === 22 &&
    incrementalReview.wireDelta === "none" &&
    incrementalReview.productionCodeChanged === false,
  "Cursor no-wire-delta conclusion changed",
);
if (checkSources) {
  const source = contract.sources.find((candidate) => candidate.id === "omniroute");
  assert(source, "Cursor OmniRoute source is missing");
  const sourceRoot = path.resolve(
    repoRoot,
    process.env[source.rootEnv] || source.defaultRelativeRoot,
  );
  const changedReviewedPaths = execFileSync(
    "git",
    [
      "-C",
      sourceRoot,
      "diff",
      "--name-only",
      `${incrementalReview.fromCommit}..${incrementalReview.toCommit}`,
      "--",
      ...source.files.map((file) => file.path),
    ],
    { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 },
  ).trim();
  assert(changedReviewedPaths === "", "Cursor reviewed wire objects changed in the frozen range");
}

const immutableIncrementalReviewExtensionDigests = new Map([
  [
    "CUR-N2-2026-09-28",
    "f2f39e18f9324d3ee942fa6d1f057916d3e86533eb65a9131175107c1f3a1e40",
  ],
]);
const incrementalReviewExtensions = new Map();
for (const review of contract.incrementalReviewExtensions ?? []) {
  assert(
    review.id && !incrementalReviewExtensions.has(review.id),
    "duplicate Cursor incremental review extension",
  );
  const source = sourceById.get(review.sourceId);
  const fromSnapshot = sourceSnapshotById.get(review.fromSnapshotId);
  const toSnapshot = sourceSnapshotById.get(review.toSnapshotId);
  assert(
    source &&
      fromSnapshot?.sourceId === review.sourceId &&
      toSnapshot?.sourceId === review.sourceId &&
      review.fromCommit === fromSnapshot.headCommit &&
      review.toCommit === toSnapshot.headCommit,
    `${review.id} has an invalid snapshot range`,
  );
  assert(
    Number.isFinite(Date.parse(review.reviewedAt)) &&
      review.readMode === "read_only_committed_git_objects" &&
      review.status === "reviewed_no_wire_delta" &&
      review.wireDelta === "none" &&
      review.productionCodeChanged === false &&
      review.reviewedCommittedObjects === 14 &&
      review.excludedWorktreeEntries === 22,
    `${review.id} changed the no-wire review boundary`,
  );
  assert(
    Array.isArray(review.changedCommittedPaths) &&
      review.changedCommittedPaths.length === review.reviewedCommittedObjects &&
      new Set(review.changedCommittedPaths).size === review.changedCommittedPaths.length,
    `${review.id} has an invalid committed-path inventory`,
  );
  review.changedCommittedPaths.forEach((value) => safeRelative(value, `${review.id}:${value}`));
  const expectedWirePaths = source.files.map((file) => file.path);
  assert(
    JSON.stringify(review.reviewedCursorWirePaths) === JSON.stringify(expectedWirePaths) &&
      Array.isArray(review.changedCursorWirePaths) &&
      review.changedCursorWirePaths.length === 0,
    `${review.id} changed the reviewed Cursor wire set`,
  );
  assert(
    Array.isArray(review.facts) &&
      review.facts.length === 3 &&
      review.facts.every(
        (fact) =>
          fact.disposition === "reviewed_no_wire_delta" &&
          typeof fact.contract === "string" &&
          fact.contract.length > 0 &&
          Array.isArray(fact.paths) &&
          fact.paths.length > 0,
      ),
    `${review.id} has incomplete review facts`,
  );
  for (const fact of review.facts) {
    fact.paths.forEach((value) => safeRelative(value, `${review.id}:${value}`));
  }
  assert(
    immutableIncrementalReviewExtensionDigests.get(review.id) === objectDigest(review),
    `${review.id} changed after it was recorded`,
  );
  if (checkSources) {
    const sourceRoot = sourceRootById.get(review.sourceId);
    const changedCommittedPaths = execFileSync(
      "git",
      ["-C", sourceRoot, "diff", "--name-only", `${review.fromCommit}..${review.toCommit}`],
      { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 },
    )
      .trim()
      .split("\n")
      .filter(Boolean);
    assert(
      JSON.stringify(changedCommittedPaths) === JSON.stringify(review.changedCommittedPaths),
      `${review.id} committed-path inventory drifted`,
    );
    const changedWirePaths = execFileSync(
      "git",
      [
        "-C",
        sourceRoot,
        "diff",
        "--name-only",
        `${review.fromCommit}..${review.toCommit}`,
        "--",
        ...review.reviewedCursorWirePaths,
      ],
      { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 },
    )
      .trim()
      .split("\n")
      .filter(Boolean);
    assert(
      JSON.stringify(changedWirePaths) === JSON.stringify(review.changedCursorWirePaths),
      `${review.id} Cursor wire delta drifted`,
    );
  }
  incrementalReviewExtensions.set(review.id, review);
}
assert(
  incrementalReviewExtensions.size === immutableIncrementalReviewExtensionDigests.size &&
    incrementalReviewExtensions.has("CUR-N2-2026-09-28"),
  "Cursor incremental review extension history is incomplete",
);

const immutableObservationDigests = new Map([
  ["CUR-OBS-0001", "f3732163de10712d240bae6265bc301a62cdf12be94500e837ee9381b3e17524"],
  ["CUR-OBS-0002", "84e95d79f94d721056617b00387e6c728bce903d30cb50f9444cf96ecc76cbe8"],
  ["CUR-OBS-0003", "0b28cfaa9d0a116e6a3c1a54d4bd9b176ab78700e0f561a806ed915fb942d97b"],
  ["CUR-OBS-0004", "b1597967c483d33cfd2f3bff23e5b4e0956420dc4e365ff8e7a8a077a0a85c5a"],
  ["CUR-OBS-0005", "2d4a13ae09ae145cd5325778d65815ddc4568867cac778cc9554b356e7077701"],
  ["CUR-OBS-0006", "0c781f29fc5adc7cb7a6d8939c75a3a670f41c7787278c01483955dbe34241f3"],
  ["CUR-OBS-0007", "d16160313b7b1349ceb9e7394d2e59a02d556290cf5231546afa62a4b7ff7f3f"],
  ["CUR-OBS-0008", "243fed6dacbf96b3f206db25d41c5cc003129d3439da75683eb389d5b35738ab"],
]);
const expectedEnhancementIds = new Set([
  "CUR-01",
  "CUR-02",
  "CUR-03",
  "CUR-N1",
  "CUR-N2",
  "CORE-N1",
  "CORE-N2",
  "LIVE-N1",
]);
const observationIds = new Set();
const observedEnhancementIds = new Set();
const observedDeltaIds = new Set();
for (const observation of contract.observations ?? []) {
  assert(observation.id && !observationIds.has(observation.id), "duplicate Cursor observation");
  observationIds.add(observation.id);
  assert(observation.providerFamily === "cursor", `${observation.id} changed provider family`);
  assert(
    Number.isFinite(Date.parse(observation.observedAt)),
    `${observation.id} has an invalid observedAt`,
  );
  assert(
    ["adopt", "differential", "live_gate", "reject"].includes(
      observation.disposition,
    ),
    `${observation.id} has an invalid disposition`,
  );
  assert(
    typeof observation.reason === "string" && observation.reason.trim().length > 0,
    `${observation.id} has no disposition reason`,
  );
  assert(
    Array.isArray(observation.enhancementIds) &&
      observation.enhancementIds.length > 0 &&
      observation.enhancementIds.every((id) => expectedEnhancementIds.has(id)),
    `${observation.id} has an invalid enhancement mapping`,
  );
  for (const id of observation.enhancementIds) observedEnhancementIds.add(id);

  const reference = observation.reference ?? {};
  const source = sourceById.get(reference.sourceId);
  const snapshot = sourceSnapshotById.get(reference.snapshotId);
  assert(
    source && snapshot?.sourceId === reference.sourceId,
    `${observation.id} has an invalid source snapshot`,
  );
  assert(
    reference.repository === snapshot.repository &&
      reference.commit === snapshot.headCommit &&
      reference.tree === snapshot.headTree,
    `${observation.id} changed committed source identity`,
  );
  assert(
    typeof reference.deltaId === "string" &&
      reference.deltaId.length > 0 &&
      !observedDeltaIds.has(reference.deltaId),
    `${observation.id} has an invalid or duplicate source delta`,
  );
  observedDeltaIds.add(reference.deltaId);
  assert(
    Array.isArray(reference.paths) &&
      reference.paths.length > 0 &&
      new Set(reference.paths).size === reference.paths.length,
    `${observation.id} has invalid source paths`,
  );
  const fileByPath = sourceFileById.get(reference.sourceId);
  const files = reference.paths.map((sourcePath) => {
    safeRelative(sourcePath, `${observation.id}:${sourcePath ?? "<missing>"}`);
    const file = fileByPath.get(sourcePath);
    assert(file, `${observation.id} references an unfrozen source path`);
    return file;
  });
  assert(
    Array.isArray(reference.symbols) &&
      reference.symbols.length > 0 &&
      reference.symbols.every((symbol) => typeof symbol === "string" && symbol.trim()),
    `${observation.id} has no source symbols`,
  );
  const expectedSourceDigest = objectDigest({
    sourceId: reference.sourceId,
    deltaId: reference.deltaId,
    commit: reference.commit,
    tree: reference.tree,
    files,
  });
  assert(
    digestPattern.test(reference.sourceDigest) &&
      reference.sourceDigest === expectedSourceDigest,
    `${observation.id} source digest drifted`,
  );

  const target = observation.target ?? {};
  assert(
    commitPattern.test(target.baselineCommit) &&
      commitPattern.test(target.baselineTree) &&
      gitTree(repoRoot, target.baselineCommit) === target.baselineTree,
    `${observation.id} has an invalid target baseline object`,
  );
  const rejected = observation.disposition === "reject";
  if (rejected) {
    assert(
      target.implementationCommit === null && target.implementationTree === null,
      `${observation.id} rejected behavior must not claim an implementation`,
    );
    assert(
      Array.isArray(target.fixtureIds) && target.fixtureIds.length === 0,
      `${observation.id} rejected behavior must not claim fixtures`,
    );
  } else {
    assert(
      commitPattern.test(target.implementationCommit) &&
        commitPattern.test(target.implementationTree) &&
        target.baselineCommit !== target.implementationCommit &&
        gitTree(repoRoot, target.implementationCommit) === target.implementationTree,
      `${observation.id} has an invalid target implementation object`,
    );
    assert(
      Array.isArray(target.fixtureIds) && target.fixtureIds.length > 0,
      `${observation.id} has no implementation fixtures`,
    );
  }
  const contractCommit = rejected
    ? target.baselineCommit
    : target.implementationCommit;
  const targetSources = [];
  for (const localContract of target.contracts ?? []) {
    safeRelative(
      localContract.path,
      `${observation.id}:${localContract.path ?? "<missing>"}`,
    );
    const targetSource = gitFile(repoRoot, contractCommit, localContract.path);
    targetSources.push(targetSource);
    assert(
      Array.isArray(localContract.anchors) &&
        localContract.anchors.length > 0 &&
        localContract.anchors.every((anchor) => targetSource.includes(anchor)),
      `${observation.id} has an unavailable committed target anchor`,
    );
  }
  assert(targetSources.length > 0, `${observation.id} has no target contracts`);
  if (!rejected) {
    assert(
      target.fixtureIds.every((fixture) =>
        targetSources.some((targetSource) => targetSource.includes(fixture)),
      ),
      `${observation.id} has an unmapped fixture`,
    );
  }
  assert(
    immutableObservationDigests.get(observation.id) === objectDigest(observation),
    `${observation.id} changed after it was recorded`,
  );

  if (checkSources) {
    assert(
      gitTree(sourceRootById.get(reference.sourceId), reference.commit) ===
        reference.tree,
      `${observation.id} source tree drifted`,
    );
    const sourceText = reference.paths
      .map((sourcePath) =>
        gitFile(sourceRootById.get(reference.sourceId), reference.commit, sourcePath),
      )
      .join("\n");
    assert(
      reference.symbols.every((symbol) => sourceText.includes(symbol)),
      `${observation.id} source symbol drifted`,
    );
  }
}
assert(
  observationIds.size === immutableObservationDigests.size,
  "Cursor observation history is incomplete",
);
assert(
  JSON.stringify([...observedEnhancementIds].sort()) ===
    JSON.stringify([...expectedEnhancementIds].sort()),
  "Cursor enhancement observation coverage is incomplete",
);

assert(
  objectDigest(contract.evidenceExtensions) ===
    "2c1ed4ccb5f3fedfaf64fac412cbb1211ba5fef15cdc8f628650bdfd7adc9053",
  "Cursor evidence extension history changed",
);
const evidenceExtensions = new Map(
  (contract.evidenceExtensions ?? []).map((extension) => [extension.id, extension]),
);
const memoryExtension = evidenceExtensions.get("CORE-N2-CURSOR");
assert(
  evidenceExtensions.size === 1 &&
    memoryExtension?.status === "fixture_verified" &&
    JSON.stringify(memoryExtension.rails) === JSON.stringify(["oauth", "api_key"]) &&
    JSON.stringify(memoryExtension.surfaces) === JSON.stringify(["claude", "codex", "gemini"]) &&
    memoryExtension.stickyExhaustion === true &&
    memoryExtension.parkedSessionTransfer === true &&
    memoryExtension.gzipExpansionBounded === true,
  "CORE-N2-CURSOR evidence state changed",
);
assert(
  Array.isArray(memoryExtension.localEvidence) && memoryExtension.localEvidence.length === 5,
  "CORE-N2-CURSOR local evidence set changed",
);
for (const evidence of memoryExtension.localEvidence) {
  safeRelative(evidence.path, `CORE-N2-CURSOR:${evidence.path ?? "<missing>"}`);
  const source = archived(evidence.path);
  assert(
    Array.isArray(evidence.anchors) &&
      evidence.anchors.length > 0 &&
      evidence.anchors.every((anchor) => source.includes(anchor)),
    `CORE-N2-CURSOR is missing a local anchor in ${evidence.path}`,
  );
}

const enhancements = new Map(
  (contract.enhancements ?? []).map((enhancement) => [enhancement.id, enhancement]),
);
assert(enhancements.size === 2, "Cursor enhancement set changed");
assert(
  enhancements.get("CUR-N1")?.status === "live_pending" &&
    JSON.stringify(enhancements.get("CUR-N1")?.rails) === JSON.stringify(["oauth", "api_key"]) &&
    enhancements.get("CUR-N1")?.receiptsIndependent === true,
  "CUR-N1 dual-rail live gate changed",
);
assert(
  enhancements.get("CUR-N2")?.status === "reviewed_no_wire_delta" &&
    enhancements.get("CUR-N2")?.productionCodeChanged === false,
  "CUR-N2 no-wire-delta conclusion changed",
);

const capabilities = new Map(
  (contract.capabilities ?? []).map((capability) => [capability.id, capability]),
);
assert(capabilities.size === 3, "Cursor contract must contain CUR-01 through CUR-03");
for (let index = 1; index <= 3; index += 1) {
  const id = `CUR-0${index}`;
  const capability = capabilities.get(id);
  assert(capability, `Cursor contract is missing ${id}`);
  safeRelative(capability.path, `${id} local path`);
  const source = archived(capability.path);
  for (const anchor of capability.anchors ?? []) {
    assert(source.includes(anchor), `${id} is missing local anchor ${anchor}`);
  }
}
for (const id of ["CUR-01", "CUR-03"]) {
  assert(capabilities.get(id)?.status === "fixture_verified", `${id} must remain fixture_verified`);
}
assert(capabilities.get("CUR-02")?.status === "live_pending", "CUR-02 must remain live_pending");

const lifecycle = contract.providerLifecycle;
assert(
  lifecycle?.id === "CORE-N1" &&
    lifecycle.status === "fixture_verified" &&
    lifecycle.wireChanged === false &&
    lifecycle.boundary?.includes("binding, lease, Share, attempt, terminal, and usage ownership remain unchanged"),
  "Cursor Provider lifecycle boundary changed",
);
safeRelative(lifecycle.path, "Cursor Provider lifecycle path");
const lifecycleSource = archived(lifecycle.path);
for (const anchor of lifecycle.anchors ?? []) {
  assert(lifecycleSource.includes(anchor), `Cursor lifecycle is missing ${anchor}`);
}
const forwarderSource = archived("src/proxy/forwarder.rs");
assert(
  forwarderSource.includes("cursor::prepare_agentservice_request") &&
    forwarderSource.includes("cursor::forward_agentservice") &&
    !forwarderSource.includes("cursor::h2_client::CursorH2Timeouts"),
  "Cursor shared-forwarder lifecycle facade drifted",
);
assert(
  archived("src/proxy/providers/mod.rs")
    .includes("mod cursor;"),
  "Cursor Provider lifecycle module is not registered",
);

const registry = JSON.parse(fs.readFileSync(registryPath, "utf8"));
const readers = registry.profiles.filter(p => ["cursor_oauth", "cursor_apikey"].includes(p.compatibilityProviderType));
assert(readers.length === 6 && readers.every(p => p.visibility === "hidden" && p.creationPolicy === "existing_only"), "Cursor profiles must be reader-only");
const retired = registry.drivers.find(d => d.driverId === "special.cursor");
assert(retired && Object.values(retired.operations).every(v => v === "unsupported") && Object.values(retired.capabilities).every(v => v === false), "Cursor driver cannot execute");
assert(!fs.existsSync(path.join(repoRoot, "src/proxy/cursor")), "retired Cursor transport reappeared");
const historicalRegistry = JSON.parse(archived("assets/contract/provider-registry.json"));
const drivers = historicalRegistry.drivers;
const driver = drivers?.find((candidate) => candidate.driverId === contract.registryTruth.driverId);
assert(driver, "special.cursor is absent from the provider registry");
assert(
  driver.driverContractRevision === contract.registryTruth.driverContractRevision,
  "Cursor driver contract revision drifted",
);
for (const [operation, expected] of Object.entries(contract.registryTruth.operations)) {
  assert(driver.operations?.[operation] === expected, `Cursor ${operation} operation drifted`);
}
const conformance = historicalRegistry.conformance?.find(
  (candidate) => candidate.driverId === contract.registryTruth.driverId,
);
assert(conformance, "special.cursor conformance is absent from the provider registry");
for (const [operation, expected] of Object.entries(contract.registryTruth.conformance)) {
  assert(conformance[operation] === expected, `Cursor ${operation} conformance drifted`);
}

const acceptance = contract.realAcceptance;
assert(
  acceptance?.receiptSchemaVersion === 2 && acceptance.harnessRevision === 2,
  "Cursor receipt schema or harness revision changed",
);
const expectedChecks = [
  "bound_account_provider_share",
  "fresh_catalog",
  "authoritative_empty_catalog",
  "transient_stale_catalog",
  "full_fast_model_id",
  "claude_stream",
  "claude_non_stream",
  "codex_stream",
  "codex_non_stream",
  "gemini_stream",
  "gemini_non_stream",
  "declared_tool",
  "image_input",
  "park_resume",
  "same_identity_401",
  "second_401_terminal",
  "absolute_deadline",
  "identity_generation_drift",
  "malformed_connect_fail_closed",
  "terminal_usage",
  "decoy_zero_requests",
  "secret_scan",
];
const expectedBodyHashes = [
  "catalog",
  "claude_stream",
  "claude_non_stream",
  "codex_stream",
  "codex_non_stream",
  "gemini_stream",
  "gemini_non_stream",
  "declared_tool",
  "image_input",
  "park_resume",
];
const expectedMeasurements = [
  "surfaceRuns",
  "catalogRuns",
  "toolRuns",
  "imageRuns",
  "parkResumeRuns",
];
const expectedDecisions = [
  "sameIdentity401",
  "second401",
  "identityGenerationDrift",
  "crossRailFallback",
  "crossAccountFallback",
  "crossProviderFallback",
  "crossShareFallback",
  "postCommitReplay",
  "staleCatalogWireAuthorization",
];
assert(Array.isArray(acceptance.rails) && acceptance.rails.length === 2, "Cursor needs two rails");
const rails = new Map(acceptance.rails.map((rail) => [rail.rail, rail]));
assert(
  rails.get("oauth")?.credentialOwner === "managed_account" &&
    rails.get("api_key")?.credentialOwner === "provider_static_secret",
  "Cursor OAuth/API-key credential ownership changed",
);
for (const rail of rails.values()) {
  assert(
    rail.status === "live_pending" && rail.receipt === null,
    `${rail.rail} improperly claims live evidence`,
  );
  assert(
    JSON.stringify(rail.requiredChecks) === JSON.stringify(expectedChecks) &&
      new Set(rail.requiredChecks).size === expectedChecks.length,
    `${rail.rail} acceptance check set or order changed`,
  );
  assert(
    JSON.stringify(rail.requiredBodyHashes) === JSON.stringify(expectedBodyHashes) &&
      new Set(rail.requiredBodyHashes).size === expectedBodyHashes.length,
    `${rail.rail} body-hash set changed`,
  );
  assert(
    JSON.stringify(rail.requiredMeasurements) === JSON.stringify(expectedMeasurements) &&
      new Set(rail.requiredMeasurements).size === expectedMeasurements.length,
    `${rail.rail} measurement set changed`,
  );
  assert(
    JSON.stringify(rail.requiredDecisions) === JSON.stringify(expectedDecisions) &&
      new Set(rail.requiredDecisions).size === expectedDecisions.length,
    `${rail.rail} recovery-decision set changed`,
  );
}

const receiptHarness = archived("scripts/smoke/cursor-real.mjs");
for (const boundary of [
  "HARNESS_REVISION = 2",
  'targetCommit !== targetCommit',
  "Cursor receipt file must have mode 0600",
  'crossRailFallback: "disabled"',
  'providerType: "cursor_apikey"',
  'verificationState: "blocked_inputs"',
  'liveState: "live_pending"',
]) {
  assert(receiptHarness.includes(boundary), `Cursor receipt harness lost ${boundary}`);
}

const fixtures = contract.protobufFixtures;
for (const name of [
  "serverConfigUnknownFields",
  "serverConfigDuplicate",
  "interactionUnknownBeforeKnown",
  "interactionUnknownOnly",
  "connectFrame",
]) {
  const value = fixtures?.[name]?.hex;
  assert(typeof value === "string" && value.length > 0 && value.length % 2 === 0, `${name} hex is invalid`);
  assert(/^[a-f0-9]+$/.test(value), `${name} hex is not lowercase hexadecimal`);
  Buffer.from(value, "hex");
}
assert(
  fixtures.connectFrame.hex.slice(10) === fixtures.connectFrame.expectedPayloadHex,
  "Cursor Connect fixture payload drifted",
);
assert(
  fixtures.model?.freshCatalogId === fixtures.model?.expectedWireId &&
    fixtures.model?.staleCatalogMayAuthorizeWireId === false,
  "Cursor exact fresh-model authorization boundary changed",
);
assert(
  fixtures.serverConfigDuplicate?.expected === "fail_closed" &&
    fixtures.connectFrame?.partialEof === "fail_closed" &&
    fixtures.terminal?.plainEofWithoutEnvelope === "fail_closed",
  "Cursor fail-closed protobuf/EOF boundary changed",
);

const r4 = contract.r4Reviews;
assert(Array.isArray(r4) && r4.length === 1, "Cursor requires one scoped R4 review");
const r4Review = r4[0];
assert(r4Review.id === "R4-CUR-01" &&
  JSON.stringify(r4Review.sharedWork) === JSON.stringify(["R4-CORE-02"]) &&
  Number.isFinite(Date.parse(r4Review.reviewedAt)) &&
  r4Review.status === "working_tree_fixture_verified" &&
  r4Review.decision === "keep_protocol_extend_resource_ownership" &&
  r4Review.liveAcceptance === "live_pending" &&
  r4Review.wireChanged === false && r4Review.newProviderWireGap === false,
  "Cursor R4 review must separate local resource ownership from vendor wire acceptance");
assert(r4Review.sources?.length === 1, "Cursor R4 frozen source is missing");
const r4Source = r4Review.sources[0];
assert(r4Source.sourceId === "omniroute" &&
  r4Source.snapshotCommit === "443d66996d69d7ecf887fd61158404a3cca1b192" &&
  r4Source.snapshotTree === "8d1c312f61d115767c9478416cb039750eaf113a" &&
  r4Source.readMode === "read_only_committed_git_objects" &&
  r4Source.excludedWorktreeEntries === 22 && r4Source.files?.length === 4,
  "Cursor R4 must exclude the dirty worktree and retain exact committed sources");
for (const file of r4Source.files) {
  safeRelative(file.path, "Cursor R4 source path");
  assert(digestPattern.test(file.sha256), "Cursor R4 source digest is malformed");
  if (checkSources) {
    const sourceRoot = sourceRootById.get(r4Source.sourceId);
    assert(gitTree(sourceRoot, r4Source.snapshotCommit) === r4Source.snapshotTree &&
      sha256(gitFile(sourceRoot, r4Source.snapshotCommit, file.path, null)) === file.sha256,
      `Cursor R4 source drifted: ${file.path}`);
  }
}
const r4Target = r4Review.target;
assert(commitPattern.test(r4Target?.baselineCommit) &&
  r4Target.implementationCommit === null && r4Target.readMode === "working_tree" &&
  r4Target.validationScope?.includes("excluding_concurrent_Share_Market") &&
  r4Target.contracts?.length === 6,
  "Cursor R4 must identify the isolated, uncommitted validation scope");
for (const local of r4Target.contracts) {
  safeRelative(local.path, "Cursor R4 target path");
  const content = archived(local.path);
  assert(local.anchors?.length > 0 && local.anchors.every((anchor) => content.includes(anchor)),
    `Cursor R4 local evidence unavailable: ${local.path}`);
}
const r4Capacity = r4Review.capacity;
assert(r4Capacity?.batchClaimsAtomic === true &&
  r4Capacity.staleReplacementInvalidatedOnRejection === true &&
  r4Capacity.newFlightRejectedBeforeUpstream === true &&
  r4Capacity.logicalEstimateNotRss === true &&
  r4Capacity.closedShellChargedUntilLastArc === true &&
  r4Capacity.independentCachesLazyExpiry === true &&
  r4Capacity.completedEntryLimitBytes === 8 * 1024 * 1024 &&
  r4Capacity.completedTotalLimitBytes === 64 * 1024 * 1024 &&
  r4Capacity.completedCountLimit === 2000 && r4Capacity.sessionCountLimit === 100,
  "Cursor R4 lost an owner/admission boundary or changed existing capacity limits");
assert(r4Review.timingInventory?.controlsCountAsFirstToken === false &&
  r4Review.timingInventory.newMilestoneInstrumentation === false &&
  r4Review.timingInventory.deliveryMeasurement === "no_new_socket_write_measurement" &&
  r4Review.outstanding?.length === 0 &&
  contract.r4CategoryReview?.status === "offline_complete" &&
  contract.r4CategoryReview.implementationCommit === null &&
  contract.r4CategoryReview.liveAcceptance === "live_pending" &&
  contract.r4CategoryReview.concurrentShareMarketValidated === false,
  "Cursor R4 must not claim new timing, committed, live, or concurrent Market validation");

console.log(
  `cursor reference delta audit ok (${immutableLegacyDigests.size} legacy fields, ${incrementalReviewExtensions.size} no-wire review extension, ${observationIds.size} immutable observations, ${r4.length} R4 working-tree review, ${expectedChecks.length} checks per rail, ${rails.size} retired rails with historical fixture coverage${
    checkSources ? ", external objects verified" : ", external check optional"
  })`,
);
