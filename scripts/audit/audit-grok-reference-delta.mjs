#!/usr/bin/env node

import crypto from "node:crypto";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";

// Frozen v1 source records name the environment variable used before the
// TokenSwitch rename; operators set the current name.
const currentRootEnv = (name) => name.replace(/^CC_SWITCH_/, "TOKENSWITCH_");

const repoRoot = path.resolve(new URL("../..", import.meta.url).pathname);
const contractPath = path.join(repoRoot, "assets/contract/grok-reference-delta.json");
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
  contract.format === "cc-switch-grok-reference-delta" &&
    contract.schemaVersion === 2 &&
    contract.legacySchemaVersion === 1,
  "Grok reference delta format changed",
);
assert(
  Number.isFinite(Date.parse(contract.capturedAt)) &&
    Number.isFinite(Date.parse(contract.updatedAt)) &&
    Date.parse(contract.updatedAt) >= Date.parse(contract.capturedAt),
  "Grok evidence timestamps are invalid",
);
assert(
  contract.policy?.externalSources === "read_only_optional_audit_input_never_runtime_dependency",
  "Grok external-source boundary changed",
);
for (const invariant of [
  "no pool",
  "no rotation",
  "no credential-rail fallback",
  "no cross-account fallback",
  "no cross-Provider fallback",
]) {
  assert(contract.policy?.scope?.includes(invariant), `Grok scope lost ${invariant}`);
}
assert(
  contract.policy?.recoveryBoundary?.includes("same-account") &&
    contract.policy.recoveryBoundary.includes("same-rail") &&
    contract.policy.recoveryBoundary.includes("pre-commit") &&
    contract.policy.recoveryBoundary.includes("shared total attempt"),
  "Grok recovery boundary changed",
);
assert(
  contract.policy?.liveEvidence?.includes("fixtures never prove live OAuth") &&
    contract.policy.liveEvidence.includes("remote compaction"),
  "Grok fixture/live boundary changed",
);

assert(
  contract.observationPolicy?.history ===
    "append_only; every schema v1 content field is immutable" &&
    contract.observationPolicy?.sourceReadMode === "read_only_committed_git_objects" &&
    contract.observationPolicy?.targetReadMode === "committed_git_objects" &&
    contract.observationPolicy?.externalVerification?.includes(
      "never a build, test, release or runtime dependency",
    ) &&
    objectDigest(contract.observationPolicy) ===
      "f92535b5fb4e777048729ccd8731bd4a469b241455d2eb31a4474ed62e1f8774",
  "Grok observation policy changed",
);

const expectedLegacyFields = [
  "format",
  "schemaVersion",
  "capturedAt",
  "policy",
  "sources",
  "capabilities",
  "enhancements",
  "fixtureAcceptance",
  "realAcceptance",
  "remoteCompactionGate",
];
const legacy = contract.legacyV1;
assert(
  legacy?.path === "assets/contract/grok-reference-delta.json" &&
    legacy.targetCommit === "269850ac6922e763c6429ab1d06b5d69843646c8" &&
    legacy.targetTree === "3a8668ad7af8b6545aad45bf2962b6e57cdffc16" &&
    legacy.fileSha256 === "54bba90fa332c416e53fc0c3d9408250eea6141c8403102429d4d20bc83f0214" &&
    legacy.canonicalDigest === "1124873f44cd8e95cc87a313def458e9b36626e08056e73ad1bc9f4602e63bcf" &&
    JSON.stringify(legacy.fields) === JSON.stringify(expectedLegacyFields) &&
    objectDigest(legacy) === "9e038f7b5989dfbd97a317603f677c3e47a643ed86a3f587bdf01abe7200e69f",
  "Grok legacy v1 identity changed",
);
safeRelative(legacy.path, "Grok legacy v1 path");
assert(
  gitTree(repoRoot, legacy.targetCommit) === legacy.targetTree,
  "Grok legacy v1 target tree drifted",
);
const legacyRaw = gitFile(repoRoot, legacy.targetCommit, legacy.path, null);
assert(sha256(legacyRaw) === legacy.fileSha256, "Grok legacy v1 file drifted");
const legacyContract = JSON.parse(legacyRaw.toString("utf8"));
assert(
  legacyContract.schemaVersion === 1 &&
    JSON.stringify(Object.keys(legacyContract)) === JSON.stringify(expectedLegacyFields),
  "Grok committed legacy v1 field set changed",
);
const reconstructedLegacy = {};
for (const field of expectedLegacyFields) {
  const legacyValue = legacyContract[field];
  const currentValue = field === "schemaVersion" ? contract.legacySchemaVersion : contract[field];
  assert(
    digestPattern.test(legacy.fieldDigests?.[field]) &&
      objectDigest(legacyValue) === legacy.fieldDigests[field] &&
      objectDigest(currentValue) === legacy.fieldDigests[field],
    `Grok legacy ${field} history changed`,
  );
  reconstructedLegacy[field] = currentValue;
}
assert(
  objectDigest(reconstructedLegacy) === legacy.canonicalDigest &&
    objectDigest(
      Object.fromEntries(expectedLegacyFields.map((field) => [field, legacyContract[field]])),
    ) === legacy.canonicalDigest,
  "Grok legacy v1 canonical digest changed",
);

assert(
  objectDigest((contract.sourceExtensions ?? []).slice(0, 1)) ===
    "2835030eab2cfe7dd5dd0a8de0bebf6e6b1ac25258cebbc77131c86bfa32d94e",
  "Grok source extension history changed",
);
const sourceById = new Map();
const sourceRootById = new Map();
const sourceFileById = new Map();
for (const source of [...(contract.sources ?? []), ...(contract.sourceExtensions ?? [])]) {
  assert(
    source.id && source.rootEnv && source.defaultRelativeRoot,
    "Grok source metadata is incomplete",
  );
  assert(!sourceById.has(source.id), `duplicate Grok source ${source.id}`);
  assert(commitPattern.test(source.commit), `${source.id} has an invalid commit`);
  const sourceRoot = path.resolve(
    repoRoot,
    process.env[currentRootEnv(source.rootEnv)] || source.defaultRelativeRoot,
  );
  const fileByPath = new Map();
  for (const file of source.files ?? []) {
    safeRelative(file.path, `${source.id} evidence path`);
    assert(!fileByPath.has(file.path), `${source.id} repeats ${file.path}`);
    assert(digestPattern.test(file.sha256), `${source.id}:${file.path} has invalid SHA-256`);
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
  assert(fileByPath.size > 0, `${source.id} has no frozen evidence files`);
  sourceById.set(source.id, source);
  sourceRootById.set(source.id, sourceRoot);
  sourceFileById.set(source.id, fileByPath);
}
assert(
  sourceById.size === 2 && sourceById.has("grok2api") && sourceById.has("sub2api"),
  "Grok source set changed",
);
const grok2api = sourceById.get("grok2api");
assert(
  grok2api.commit === "906b9493b099d192381c698d4e320fafeccb851c" &&
    grok2api.qualityPolicyCommit === "7f3f3d3ce030d5cf946b0bbe994f3026775fa308" &&
    Array.isArray(grok2api.historicalCommits) &&
    grok2api.historicalCommits.length === 8 &&
    grok2api.files.length === 10,
  "grok2api frozen history changed",
);
const sub2api = sourceById.get("sub2api");
assert(
  sub2api.commit === "ab99d56e9626e6cd731592dae8553c9758a0efa2" &&
    sub2api.files.length === 4,
  "sub2api rejected-source history changed",
);

const immutableSourceDeltaDigests = new Map([
  [
    "catalog_driven_model_capabilities",
    "9d4006f1dae3da5ec40eaa0b34c412dd86a0b58f330c5e4b0c119a8bf9e53042",
  ],
  [
    "build_identity_and_conversation_group",
    "85efd1df73b2413e0d7b531764ff38655ab8eb9b9af28d1e82e894ab3cea233f",
  ],
]);
const sourceDeltaById = new Map();
for (const delta of contract.sourceDeltaExtensions ?? []) {
  assert(delta.id && !sourceDeltaById.has(delta.id), "duplicate Grok source delta");
  assert(
    delta.sourceId === "grok2api" &&
      delta.repository === "grok2api" &&
      delta.snapshotId === "grok2api-2026-09-28" &&
      delta.commit === "9dda42ae41fbb3d7e1948aef5f1a4dab2d270b7e" &&
      delta.tree === "889cf18ab5363fe8d6d408b16c734625e1065d24" &&
      Array.isArray(delta.files) &&
      delta.files.length >= 2,
    `${delta.id} has invalid committed source identity`,
  );
  const fileByPath = new Map();
  for (const file of delta.files) {
    safeRelative(file.path, `${delta.id} evidence path`);
    assert(!fileByPath.has(file.path), `${delta.id} repeats ${file.path}`);
    assert(digestPattern.test(file.sha256), `${delta.id}:${file.path} has invalid SHA-256`);
    fileByPath.set(file.path, file);
    if (checkSources) {
      const content = gitFile(sourceRootById.get(delta.sourceId), delta.commit, file.path, null);
      assert(
        sha256(content) === file.sha256,
        `${delta.id}:${file.path} drifted from the reviewed Git object`,
      );
    }
  }
  assert(
    immutableSourceDeltaDigests.get(delta.id) === objectDigest(delta),
    `${delta.id} changed after it was recorded`,
  );
  if (checkSources) {
    assert(
      gitTree(sourceRootById.get(delta.sourceId), delta.commit) === delta.tree,
      `${delta.id} source tree drifted`,
    );
  }
  sourceDeltaById.set(delta.id, { ...delta, fileByPath });
}
assert(
  sourceDeltaById.size === immutableSourceDeltaDigests.size,
  "Grok source delta history is incomplete",
);

const immutableSourceSnapshotDigests = new Map([
  ["grok2api-2026-09-19", "d9a5a4cccc9c5decb96f033bdc696b9a6af647b4602a3a3fbc8278744c2590d8"],
  ["sub2api-2026-09-19", "c837f83cee57f13f6fd14510402c7b996777f9ad7d1b878751c65e7dcfcb6b77"],
  ["grok2api-2026-09-28", "70c5275ae5afa26b367b50d625330c619f2129f2ed1ad101a51a5eb9569dd4dc"],
]);
const sourceSnapshotById = new Map();
for (const snapshot of contract.sourceSnapshots ?? []) {
  assert(snapshot.id && !sourceSnapshotById.has(snapshot.id), "duplicate Grok source snapshot");
  const source = sourceById.get(snapshot.sourceId);
  assert(source, `${snapshot.id} references an unknown source`);
  const latestGrokSnapshot = snapshot.id === "grok2api-2026-09-28";
  assert(
    commitPattern.test(snapshot.headCommit) &&
      commitPattern.test(snapshot.headTree) &&
      snapshot.readMode === "read_only_committed_git_objects" &&
      (latestGrokSnapshot
        ? snapshot.headCommit === "5e5ad75556b61a2c4a8fcf344d83bfe7760f2b42" &&
          snapshot.reviewedCommit === "9dda42ae41fbb3d7e1948aef5f1a4dab2d270b7e" &&
          snapshot.headTree === "889cf18ab5363fe8d6d408b16c734625e1065d24"
        : snapshot.headCommit === source.commit && snapshot.reviewedCommit === undefined),
    `${snapshot.id} has invalid committed source identity`,
  );
  if (snapshot.sourceId === "grok2api") {
    assert(
      snapshot.repository === "grok2api" &&
        snapshot.worktreeClean === true &&
        snapshot.worktreeChangesExcluded === false &&
        snapshot.excludedWorktreeEntries === 0,
      `${snapshot.id} clean-worktree declaration changed`,
    );
  } else {
    assert(
      snapshot.repository === "sub2api" &&
        snapshot.worktreeClean === false &&
        snapshot.worktreeChangesExcluded === true &&
        snapshot.excludedWorktreeEntries === 6,
      `${snapshot.id} does not exclude all six worktree entries`,
    );
  }
  assert(
    immutableSourceSnapshotDigests.get(snapshot.id) === objectDigest(snapshot),
    `${snapshot.id} changed after it was recorded`,
  );
  if (checkSources) {
    assert(
      gitTree(sourceRootById.get(snapshot.sourceId), snapshot.headCommit) === snapshot.headTree,
      `${snapshot.id} HEAD tree drifted`,
    );
  }
  sourceSnapshotById.set(snapshot.id, snapshot);
}
assert(
  sourceSnapshotById.size === immutableSourceSnapshotDigests.size,
  "Grok source snapshot history is incomplete",
);

assert(
  objectDigest(contract.reviewedRejections) ===
    "51e2d1745215d7d64f947f1e148941f12e7230c2913ebb056f5627879c977628",
  "Grok reviewed rejection history changed",
);
const reviewedRejections = new Map(
  (contract.reviewedRejections ?? []).map((entry) => [entry.id, entry]),
);
const rejectedBoundary = reviewedRejections.get("GR-R1");
assert(
  reviewedRejections.size === 1 &&
    rejectedBoundary?.status === "rejected" &&
    rejectedBoundary.productionCodeChanged === false &&
    JSON.stringify(rejectedBoundary.behaviors) ===
      JSON.stringify([
        "visible_or_plaintext_ratio_automatic_retry",
        "account_pool_selection_or_rotation",
        "commercial_composite_routing_or_billing",
        "local_soft_quota_gate",
      ]) &&
    rejectedBoundary.boundary.includes("diagnostics cannot authorize retries or routing"),
  "GR-R1 rejection boundary changed",
);

const immutableObservationDigests = new Map([
  ["GR-OBS-0001", "b5d7e5f332f2181bbe0034c1ed3e3bd443f1113cb2928bf395002ef8d9b27099"],
  ["GR-OBS-0002", "fc9886903ab1964537105630e18568f78906d0b005172bee041ee4290ae7e99b"],
  ["GR-OBS-0003", "993683c6964889b7f2e658cce475048389bde2c1eec10a9058bcd85d9ac6c7b6"],
  ["GR-OBS-0004", "69937bac2a9bc8a284e19c2d1bfabdb186f44774f3ec864d04cfc2de1e8c9fff"],
  ["GR-OBS-0005", "ec43d4883c8b78e30e7a1804308851503125ffb531af7b1c2a1889a887f71206"],
  ["GR-OBS-0006", "8aef1f9a704715887ff740c90a563e1fe494efb0fbe3b6a72770b81736bc5cee"],
  ["GR-OBS-0007", "62b89a4959fafdea1cf6b4f096cfb9a551133429a1c3900384b26edeff374815"],
  ["GR-OBS-0008", "924cc1ce48eff0a0b43265211e9c2ad865890f2fb9a96e8481c8bce6592187af"],
  ["GR-OBS-0009", "af09e7c34cff0d9699e8956fb58a766c186e3dfb93f4e4a39ae83193c3adbc75"],
  ["GR-OBS-0010", "f4c6f439470de9db744c0387d56679aeb3d1b70d40424a56221b456211d47404"],
  ["GR-OBS-0011", "eaab1e5d64f900ad0b23344ec5a0bbd5b7ed9e6aad34f25db43b908af9dd9116"],
  ["GR-OBS-0012", "ac1fd98235931cce6e12d0c7b9233f55deb5d366173fbbd158731cd6eab20440"],
  ["GR-OBS-0013", "d3f8f3700b33e68552adaed790fef309d0be39175a3e05628da019ef7604a8fb"],
]);
const expectedEnhancementIds = new Set([
  "GR-01",
  "GR-02",
  "GR-03",
  "GR-04",
  "GR-05",
  "GR-N1",
  "CORE-N1",
  "CORE-N2",
  "LIVE-N1",
  "GR-R1",
  "GR-N3",
  "GR-N4",
]);
const expectedDispositions = new Map([
  ["GR-OBS-0001", "adopt"],
  ["GR-OBS-0002", "differential"],
  ["GR-OBS-0003", "differential"],
  ["GR-OBS-0004", "live_gate"],
  ["GR-OBS-0005", "live_gate"],
  ["GR-OBS-0006", "differential"],
  ["GR-OBS-0007", "reject"],
  ["GR-OBS-0008", "differential"],
  ["GR-OBS-0009", "live_gate"],
  ["GR-OBS-0010", "reject"],
  ["GR-OBS-0011", "differential"],
  ["GR-OBS-0012", "adopt"],
  ["GR-OBS-0013", "live_gate"],
]);
const observationIds = new Set();
const observedEnhancementIds = new Set();
const observedDeltaIds = new Set();
for (const observation of contract.observations ?? []) {
  assert(observation.id && !observationIds.has(observation.id), "duplicate Grok observation");
  observationIds.add(observation.id);
  assert(observation.providerFamily === "grok", `${observation.id} changed provider family`);
  assert(Number.isFinite(Date.parse(observation.observedAt)), `${observation.id} has an invalid observedAt`);
  assert(
    observation.disposition === expectedDispositions.get(observation.id),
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
      commitPattern.test(reference.commit) &&
      commitPattern.test(reference.tree),
    `${observation.id} changed committed source identity`,
  );
  const sourceDelta = reference.sourceDeltaId
    ? sourceDeltaById.get(reference.sourceDeltaId)
    : undefined;
  if (reference.sourceDeltaId) {
    assert(
      sourceDelta &&
        sourceDelta.sourceId === reference.sourceId &&
        sourceDelta.snapshotId === reference.snapshotId &&
        sourceDelta.repository === reference.repository &&
        sourceDelta.commit === reference.commit &&
        sourceDelta.tree === reference.tree &&
        sourceDelta.id === reference.deltaId,
      `${observation.id} references an invalid source delta extension`,
    );
  }
  const allowedCommits = new Set([source.commit]);
  if (source.qualityPolicyCommit) allowedCommits.add(source.qualityPolicyCommit);
  if (sourceDelta) allowedCommits.add(sourceDelta.commit);
  assert(allowedCommits.has(reference.commit), `${observation.id} references an unfrozen source commit`);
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
  const fileByPath = sourceDelta?.fileByPath ?? sourceFileById.get(reference.sourceId);
  const files = reference.paths.map((sourcePath) => {
    safeRelative(sourcePath, `${observation.id}:${sourcePath ?? "<missing>"}`);
    const file = fileByPath.get(sourcePath);
    assert(file, `${observation.id} references an unfrozen source path`);
    return file;
  });
  assert(
    Array.isArray(reference.symbols) &&
      reference.symbols.length > 0 &&
      reference.symbols.every(
        (symbol) => typeof symbol === "string" && symbol.trim().length > 0,
      ),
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
    digestPattern.test(reference.sourceDigest) && reference.sourceDigest === expectedSourceDigest,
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
  const unchangedLiveGate =
    observation.disposition === "live_gate" && target.productionCodeChanged === false;
  if (rejected) {
    assert(
      target.implementationCommit === null && target.implementationTree === null,
      `${observation.id} rejected behavior must not claim an implementation`,
    );
    assert(
      Array.isArray(target.fixtureIds) && target.fixtureIds.length === 0,
      `${observation.id} rejected behavior must not claim fixtures`,
    );
  } else if (unchangedLiveGate) {
    assert(
      target.implementationCommit === null &&
        target.implementationTree === null &&
        Array.isArray(target.fixtureIds) &&
        target.fixtureIds.length === 0,
      `${observation.id} unchanged live gate must not claim an implementation or fixtures`,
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
  const contractCommit = rejected || unchangedLiveGate
    ? target.baselineCommit
    : target.implementationCommit;
  const targetSources = [];
  for (const localContract of target.contracts ?? []) {
    safeRelative(localContract.path, `${observation.id}:${localContract.path ?? "<missing>"}`);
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
  if (!rejected && !unchangedLiveGate) {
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
    const sourceRoot = sourceRootById.get(reference.sourceId);
    assert(
      gitTree(sourceRoot, reference.commit) === reference.tree,
      `${observation.id} source tree drifted`,
    );
    const sourceTexts = [];
    for (const file of files) {
      const content = gitFile(sourceRoot, reference.commit, file.path, null);
      assert(sha256(content) === file.sha256, `${observation.id}:${file.path} source object drifted`);
      sourceTexts.push(content.toString("utf8"));
    }
    const sourceText = sourceTexts.join("\n");
    assert(
      reference.symbols.every((symbol) => sourceText.includes(symbol)),
      `${observation.id} source symbol drifted`,
    );
  }
}
assert(
  observationIds.size === immutableObservationDigests.size,
  "Grok observation history is incomplete",
);
assert(
  JSON.stringify([...observedEnhancementIds].sort()) ===
    JSON.stringify([...expectedEnhancementIds].sort()),
  "Grok enhancement observation coverage is incomplete",
);

assert(
  objectDigest((contract.evidenceExtensions ?? []).slice(0, 1)) ===
    "facc1d19b75c002cbadb1d333bcbd57b68a195c5dc0c23515f951c27fd11a919",
  "Grok evidence extension history changed",
);
const evidenceExtensions = new Map(
  (contract.evidenceExtensions ?? []).map((extension) => [extension.id, extension]),
);
const immutableEvidenceExtensionDigests = new Map([
  ["CORE-N2-GROK", "c48da2fb28c1c624cf93f04179098fbc3ef7638d35ed3a050ce40e29dadf388d"],
  ["GR-N3", "0766b5f9c1183c2440723c9ab5b545c9d214207cc8c8475709947ea01d8ce7b1"],
  ["GR-N4", "c33f95457a922468b09fec5c665e6af4b0adced859ac1159045ec7ddf5a11163"],
]);
for (const [id, extension] of evidenceExtensions) {
  assert(
    immutableEvidenceExtensionDigests.get(id) === objectDigest(extension),
    `${id} evidence extension changed after it was recorded`,
  );
}
assert(
  evidenceExtensions.size === immutableEvidenceExtensionDigests.size,
  "Grok evidence extension history is incomplete",
);
const requestMemoryExtension = evidenceExtensions.get("CORE-N2-GROK");
assert(
  evidenceExtensions.size === 3 &&
    requestMemoryExtension?.status === "fixture_verified" &&
    JSON.stringify(requestMemoryExtension.rails) === JSON.stringify(["oauth"]) &&
    JSON.stringify(requestMemoryExtension.transports) ===
      JSON.stringify(["http_json", "sse", "websocket", "media_json", "media_sse"]) &&
    requestMemoryExtension.stickyExhaustion === true &&
    requestMemoryExtension.reasoningReplayAccounted === true &&
    requestMemoryExtension.mediaExpansionBounded === true &&
    requestMemoryExtension.capacityShedNotNetworkFailure === true &&
    requestMemoryExtension.liveReceiptState === "live_pending" &&
    requestMemoryExtension.localEvidence?.length === 4,
  "CORE-N2-GROK evidence boundary changed",
);
for (const evidence of requestMemoryExtension.localEvidence) {
  safeRelative(evidence.path, "CORE-N2-GROK local path");
  const localPath = path.join(repoRoot, evidence.path);
  assert(fs.existsSync(localPath), `CORE-N2-GROK local path is unavailable: ${evidence.path}`);
  const source = fs.readFileSync(localPath, "utf8");
  assert(
    Array.isArray(evidence.anchors) &&
      evidence.anchors.length > 0 &&
      evidence.anchors.every((anchor) => source.includes(anchor)),
    `CORE-N2-GROK is missing a local anchor in ${evidence.path}`,
  );
}

const catalogCapabilityExtension = evidenceExtensions.get("GR-N3");
assert(
  catalogCapabilityExtension?.status === "fixture_verified" &&
    catalogCapabilityExtension.catalogManifestVersion === 2 &&
    JSON.stringify(catalogCapabilityExtension.scopeDimensions) ===
      JSON.stringify([
        "app",
        "provider_id",
        "provider_revision",
        "runtime_fingerprint",
        "account_id",
        "auth_identity_generation",
        "token_refresh_generation",
      ]) &&
    JSON.stringify(catalogCapabilityExtension.knownReasoningEfforts) ===
      JSON.stringify(["none", "minimal", "low", "medium", "high", "xhigh", "max"]) &&
    catalogCapabilityExtension.atomicCatalogReplace === true &&
    catalogCapabilityExtension.authoritativeEmptyCatalog === true &&
    catalogCapabilityExtension.staleCatalogDisplayOnly === true &&
    catalogCapabilityExtension.explicitFalseAndZeroPreserved === true &&
    catalogCapabilityExtension.defaultMustBelongToMenu === true &&
    catalogCapabilityExtension.searchAutoEnabled === false &&
    catalogCapabilityExtension.compactionAutoEnabled === false &&
    catalogCapabilityExtension.catalogBudgetAutoApplied === false &&
    catalogCapabilityExtension.liveReceiptState === "live_pending" &&
    catalogCapabilityExtension.localEvidence?.length === 4,
  "GR-N3 catalog capability evidence boundary changed",
);

// GR-N4 is immutable historical evidence. Current defaults are checked separately
// against the explicit upstream version-rejection update below.
const identityGateExtension = evidenceExtensions.get("GR-N4");
assert(
  identityGateExtension?.status === "live_pending" &&
    identityGateExtension.productionCodeChanged === false &&
    identityGateExtension.reviewedReferenceVersion === "1.0.40" &&
    identityGateExtension.currentServerVersion === "0.2.111" &&
    identityGateExtension.conversationGroupHeaderEnabled === false &&
    JSON.stringify(identityGateExtension.requiredLiveEvidence) ===
      JSON.stringify([
        "same_fixed_account",
        "fresh_catalog_identity_acceptance",
        "fresh_inference_identity_acceptance",
        "version_rejected_signal_or_current_commit_receipt",
        "group_header_isolation_and_acceptance",
      ]) &&
    identityGateExtension.localEvidence?.length === 3,
  "GR-N4 identity live gate changed",
);

const identityUpdate = contract.cliIdentityUpdate;
assert(
  identityUpdate?.basis === "user_reported_upstream_version_rejection" &&
    Number.isFinite(Date.parse(identityUpdate.recordedAt)) &&
    Date.parse(identityUpdate.recordedAt) <= Date.parse(contract.updatedAt) &&
    identityUpdate.previousDefaultVersion === identityGateExtension.currentServerVersion &&
    identityUpdate.defaultVersion === "1.0.13" &&
    identityUpdate.upstreamRequiredMinimumVersion === identityUpdate.defaultVersion &&
    identityUpdate.liveReceiptState === "live_pending" &&
    identityUpdate.conversationGroupHeaderEnabled === false,
  "Grok CLI version-rejection update is invalid",
);
const currentIdentitySource = fs.readFileSync(path.join(repoRoot, "src/domain/grok_cli.rs"), "utf8");
assert(
  currentIdentitySource.includes(`DEFAULT_GROK_CLI_VERSION: &str = "${identityUpdate.defaultVersion}"`) &&
    currentIdentitySource.includes(`DEFAULT_GROK_CLI_USER_AGENT: &str = "grok-shell/${identityUpdate.defaultVersion} (linux; x86_64)"`) &&
    currentIdentitySource.includes("default_identity_meets_reported_upstream_minimum"),
  "Grok current CLI identity does not match the version-rejection update",
);
const historicalIdentityCommit = contract.observations.find(
  (observation) => observation.id === "GR-OBS-0013",
).target.baselineCommit;

for (const extension of [catalogCapabilityExtension, identityGateExtension]) {
  for (const evidence of extension.localEvidence) {
    safeRelative(evidence.path, `${extension.id} local path`);
    const localPath = path.join(repoRoot, evidence.path);
    assert(fs.existsSync(localPath), `${extension.id} local path is unavailable: ${evidence.path}`);
    const source = extension.id === "GR-N4"
      ? gitFile(repoRoot, historicalIdentityCommit, evidence.path)
      : fs.readFileSync(localPath, "utf8");
    assert(
      Array.isArray(evidence.anchors) &&
        evidence.anchors.length > 0 &&
        evidence.anchors.every((anchor) => source.includes(anchor)),
      `${extension.id} is missing a local anchor in ${evidence.path}`,
    );
  }
}

const capabilities = new Map(
  (contract.capabilities ?? []).map((capability) => [capability.id, capability]),
);
assert(capabilities.size === 5, "Grok contract must contain GR-01 through GR-05");
for (let index = 1; index <= 5; index += 1) {
  const id = `GR-0${index}`;
  const capability = capabilities.get(id);
  assert(capability, `Grok contract is missing ${id}`);
  safeRelative(capability.path, `${id} local path`);
  const localPath = path.join(repoRoot, capability.path);
  assert(fs.existsSync(localPath), `${id} local path is unavailable`);
  const source = fs.readFileSync(localPath, "utf8");
  for (const anchor of capability.anchors ?? []) {
    assert(source.includes(anchor), `${id} is missing local anchor ${anchor}`);
  }
}
for (const id of ["GR-01", "GR-02", "GR-03"]) {
  assert(capabilities.get(id)?.status === "fixture_verified", `${id} must be fixture_verified`);
}
for (const id of ["GR-04", "GR-05"]) {
  assert(capabilities.get(id)?.status === "live_pending", `${id} must remain live_pending`);
}
assert(capabilities.get("GR-05")?.runtimeEnabled === false, "GR-05 runtime gate opened");

const enhancements = new Map(
  (contract.enhancements ?? []).map((enhancement) => [enhancement.id, enhancement]),
);
assert(
  enhancements.size === 3 &&
    enhancements.has("GR-N1") &&
    enhancements.has("CORE-N1") &&
    enhancements.has("LIVE-N1"),
  "Grok enhancement set changed",
);
const qualityObservation = enhancements.get("GR-N1");
assert(qualityObservation.status === "fixture_verified", "GR-N1 fixture status changed");
for (const field of ["automaticRetry", "accountRotation", "responseMutation"]) {
  assert(qualityObservation[field] === false, `GR-N1 unexpectedly enabled ${field}`);
}
assert(
  JSON.stringify(qualityObservation.metricLabels) ===
    JSON.stringify([
      "transport",
      "outcome",
      "has_terminal",
      "has_tool",
      "has_visible_text",
      "visible_length_bucket",
    ]),
  "GR-N1 metric label set changed",
);
for (const [id, expectedCount] of [
  ["GR-N1", 3],
  ["CORE-N1", 2],
  ["LIVE-N1", 3],
]) {
  const enhancement = enhancements.get(id);
  assert(
    Array.isArray(enhancement.localEvidence) && enhancement.localEvidence.length === expectedCount,
    `${id} local evidence set changed`,
  );
  for (const evidence of enhancement.localEvidence) {
    safeRelative(evidence.path, `${id} local path`);
    const localPath = path.join(repoRoot, evidence.path);
    assert(fs.existsSync(localPath), `${id} local path is unavailable: ${evidence.path}`);
    const source = fs.readFileSync(localPath, "utf8");
    for (const anchor of evidence.anchors ?? []) {
      // The frozen v1 record predates the TokenSwitch rename of metric names.
      const currentAnchor = anchor.replace(/^cc_switch_/, "tokenswitch_");
      assert(source.includes(currentAnchor), `${id} is missing local anchor ${currentAnchor}`);
    }
  }
}
assert(
  enhancements.get("CORE-N1").status === "fixture_verified" &&
    enhancements.get("CORE-N1").wireChanged === false &&
    enhancements.get("CORE-N1").bindingChanged === false &&
    enhancements.get("CORE-N1").recoveryBudgetChanged === false,
  "CORE-N1 changed Grok wire, binding, or recovery budget",
);
assert(
  enhancements.get("LIVE-N1").status === "live_pending" &&
    enhancements.get("LIVE-N1").operationScoped === true &&
    enhancements.get("LIVE-N1").receiptsIndependent === true &&
    enhancements.get("LIVE-N1").runtimeAutoEnable === false,
  "LIVE-N1 receipt isolation changed",
);

const providerModule = fs.readFileSync(
  path.join(repoRoot, "src/proxy/providers/grok/mod.rs"),
  "utf8",
);
for (const anchor of [
  "prepare_http_replay",
  "prepare_transport_replay",
  "clear_rejected_and_reset",
  "binding_is_current",
]) {
  assert(providerModule.includes(anchor), `Grok Provider facade is missing ${anchor}`);
}
const providerIndex = fs.readFileSync(path.join(repoRoot, "src/proxy/providers/mod.rs"), "utf8");
assert(providerIndex.includes("mod grok;"), "Grok Provider facade is not registered");
const forwarderSource = fs.readFileSync(path.join(repoRoot, "src/proxy/forwarder.rs"), "utf8");
for (const anchor of [
  "grok_provider::prepare_http_replay",
  "grok_provider::ReplayStreamWrite::new",
  "grok_provider::commit",
]) {
  assert(forwarderSource.includes(anchor), `Grok shared forwarder lost ${anchor}`);
}

const fixtureChecks = contract.fixtureAcceptance?.checks ?? [];
assert(
  fixtureChecks.length === 14 && new Set(fixtureChecks).size === 14,
  "Grok fixture matrix changed",
);
assert(
  JSON.stringify(contract.fixtureAcceptance?.transportRails) ===
    JSON.stringify(["http", "sse", "websocket"]),
  "Grok transport fixture matrix changed",
);

const acceptance = contract.realAcceptance;
assert(
  acceptance?.receiptSchemaVersion === 1 && acceptance.harnessRevision === 1,
  "Grok receipt schema or harness revision changed",
);
const operations = new Map(
  (acceptance.operations ?? []).map((entry) => [entry.operation, entry]),
);
assert(operations.size === 3, "Grok inference/media/compaction receipts must remain separate");
const operationShapes = {
  inference: [21, 10, 5],
  media: [17, 6, 5],
  remote_compaction: [15, 5, 5],
};
for (const [operation, [checkCount, hashCount, measurementCount]] of Object.entries(
  operationShapes,
)) {
  const receipt = operations.get(operation);
  assert(
    receipt?.rail === "oauth" && receipt.status === "live_pending" && receipt.receipt === null,
    `${operation} improperly claims live evidence`,
  );
  assert(
    receipt.requiredChecks?.length === checkCount &&
      new Set(receipt.requiredChecks).size === checkCount &&
      receipt.requiredBodyHashes?.length === hashCount &&
      new Set(receipt.requiredBodyHashes).size === hashCount &&
      receipt.requiredMeasurements?.length === measurementCount &&
      new Set(receipt.requiredMeasurements).size === measurementCount,
    `${operation} acceptance matrix changed`,
  );
}
assert(
  operations.get("remote_compaction")?.runtimeEnabled === false &&
    contract.remoteCompactionGate?.runtimeEnabled === false &&
    contract.remoteCompactionGate?.requiresLiveOAuthReceipt === true,
  "Grok remote compaction gate opened without evidence",
);
assert(
  JSON.stringify(contract.remoteCompactionGate?.forbiddenInputs) ===
    JSON.stringify(["grok_web_cookie", "cross_account_cache", "sub2api_pool_or_routing"]),
  "Grok remote compaction forbidden inputs changed",
);

const receiptHarness = fs.readFileSync(
  path.join(repoRoot, "scripts/smoke/grok-real-receipt.mjs"),
  "utf8",
);
for (const boundary of [
  "Grok normal-path probing and acceptance are intentionally separate",
  "current target commit is unavailable",
  "Grok receipt file must stay outside the repository",
  "Grok receipt file must have mode 0600",
  "receipt.targetCommit !== targetCommit",
  'verificationState: "blocked_inputs"',
  'liveState: "live_pending"',
]) {
  assert(receiptHarness.includes(boundary), `Grok receipt harness lost ${boundary}`);
}
const probeHarness = fs.readFileSync(
  path.join(repoRoot, "scripts/smoke/grok-oauth-real.mjs"),
  "utf8",
);
assert(
  probeHarness.includes("probe_only") && probeHarness.includes("live_pending"),
  "Grok normal-path probe claimed live acceptance",
);

const r4Sources = new Map((contract.r4Sources ?? []).map((source) => [source.sourceId, source]));
assert(r4Sources.size === 2, "Grok R4 requires both recommended source snapshots");
for (const [id, commit, tree, excluded] of [
  ["grok2api", "e2fd7ab481a30a1965bb61395d437154cf247c92", "79e1aa786df9cca9d38cb8a457a560b7edf56f2f", 0],
  ["sub2api", "ab99d56e9626e6cd731592dae8553c9758a0efa2", "eb5691dbf93e303b3fddcf16370c7ae0bbb7190a", 6],
]) {
  const source = r4Sources.get(id);
  assert(source?.snapshotCommit === commit && source.snapshotTree === tree &&
    source.excludedWorktreeEntries === excluded && source.readMode === "read_only_committed_git_objects",
    `Grok R4 source identity changed: ${id}`);
  assert(source.files?.length === (id === "grok2api" ? 4 : 3), `Grok R4 source files missing: ${id}`);
  for (const file of source.files) {
    safeRelative(file.path, "Grok R4 source");
    assert(digestPattern.test(file.sha256), "Grok R4 source hash is invalid");
    if (checkSources) {
      const directory = sourceRootById.get(id);
      assert(gitTree(directory, commit) === tree && sha256(gitFile(directory, commit, file.path, null)) === file.sha256,
        `Grok R4 committed object changed: ${id}:${file.path}`);
    }
  }
}
const r4 = new Map((contract.r4Reviews ?? []).map((review) => [review.id, review]));
assert(r4.size === 2, "Grok R4 review set changed");
for (const id of ["R4-GR-01", "R4-GR-RESIDENT"]) {
  const review = r4.get(id);
  assert(review?.status === "working_tree_fixture_verified" && review.vendorWireChanged === false &&
    review.liveAcceptance === "live_pending" && Number.isFinite(Date.parse(review.reviewedAt)),
    `Grok R4 review must preserve offline/live separation: ${id}`);
  assert(commitPattern.test(review.target?.baselineCommit) && review.target.implementationCommit === null &&
    review.target.readMode === "working_tree" && review.target.validationScope?.includes("excluding_concurrent_Share_Market"),
    `Grok R4 target scope changed: ${id}`);
  assert(review.target.contracts?.length === 7, `Grok R4 local evidence missing: ${id}`);
  for (const local of review.target.contracts) {
    safeRelative(local.path, "Grok R4 local path");
    const source = fs.readFileSync(path.join(repoRoot, local.path), "utf8");
    assert(local.anchors?.length > 0 && local.anchors.every((anchor) => source.includes(anchor)),
      `Grok R4 local evidence missing: ${local.path}`);
  }
}
const retryReview = r4.get("R4-GR-01");
assert(retryReview.decision === "keep_current_retry_contract" && retryReview.comparison?.length === 5 &&
  retryReview.transientHeaderEnabled === false && retryReview.generatedIdempotencyHeaderEnabled === false &&
  retryReview.crossAccountRetryEnabled === false && retryReview.quotaSoftGateAdopted === false,
  "Grok R4 must not enable unverified retry, identity, pool or quota policy");
const resource = r4.get("R4-GR-RESIDENT");
assert(resource.sharedWork?.includes("R4-CORE-02") && resource.owners?.length === 5 &&
  resource.capacity?.defaultProcessMode === "observe_only" && resource.capacity.mediaSchemaVersion === 4 &&
  resource.capacity.replayEntries === 2048 && resource.capacity.mediaBindings === 4096 &&
  resource.capacity.modelCatalogEntries === 128 && resource.capacity.oidcEntriesPerCache === 8 &&
  resource.capacity.mediaArcSnapshotsShareOneCharge === true && resource.capacity.mediaCandidatesReserveBeforeCloning === true &&
  resource.capacity.serializedSizeAllocatesCopy === false && resource.timingInventory?.newMilestoneInstrumentation === false &&
  resource.timingInventory.performanceClaim === null && resource.limitations?.length === 4,
  "Grok R4 resource and measurement scope changed");

console.log(
  `grok reference delta audit ok (${expectedLegacyFields.length} legacy fields, ${sourceSnapshotById.size} source snapshots, ${observationIds.size} immutable observations, ${fixtureChecks.length} fixture checks, ${[...operations.values()].reduce((total, entry) => total + entry.requiredChecks.length, 0)} operation checks${
    checkSources ? ", external objects verified" : ", external check optional"
  })`,
);
