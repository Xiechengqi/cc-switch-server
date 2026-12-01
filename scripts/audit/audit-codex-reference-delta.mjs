#!/usr/bin/env node

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { execFileSync } from "node:child_process";
import { auditCodexServerProbe } from "./codex-server-probe-contract.mjs";

const repoRoot = path.resolve(new URL("../..", import.meta.url).pathname);
const baselinePath = path.join(
  repoRoot,
  "assets/contract/codex-reference-delta.json",
);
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

function assertSafePath(value, label) {
  assert(
    typeof value === "string" &&
      value.length > 0 &&
      !path.isAbsolute(value) &&
      !value.split("/").includes(".."),
    `${label} has an unsafe path`,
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

const baseline = JSON.parse(fs.readFileSync(baselinePath, "utf8"));
assert(
  baseline.format === "tokenswitch-codex-reference-delta" &&
    baseline.schemaVersion === 2 &&
    baseline.legacySchemaVersion === 1,
  "Codex reference delta baseline format changed",
);
assert(
  Number.isFinite(Date.parse(baseline.capturedAt)) &&
    Number.isFinite(Date.parse(baseline.updatedAt)) &&
    Date.parse(baseline.updatedAt) >= Date.parse(baseline.capturedAt),
  "Codex evidence timestamps are invalid",
);
for (const invariant of [
  "no pool",
  "no rotation",
  "no credential-rail fallback",
  "no cross-account fallback",
  "no cross-Provider fallback",
]) {
  assert(
    baseline.policy?.scope?.includes(invariant),
    `Codex fixed-binding scope lost ${invariant}`,
  );
}
assert(
  baseline.policy?.externalSources ===
    "read_only_optional_audit_input_never_runtime_dependency" &&
    baseline.policy?.recoveryBoundary ===
      "same-account, pre-commit, shared total attempt budget" &&
    baseline.policy?.liveEvidence?.includes("do not imply live ChatGPT entitlement"),
  "Codex recovery, live-evidence, or external-source boundary changed",
);
assert(
  baseline.observationPolicy?.history?.includes("append_only") &&
    baseline.observationPolicy?.sourceReadMode === "read_only_committed_git_objects" &&
    baseline.observationPolicy?.targetReadMode === "committed_git_objects" &&
    baseline.observationPolicy?.externalVerification?.includes(
      "never a build, test, release, or runtime dependency",
    ),
  "Codex observation policy changed",
);

const immutableLegacyDigests = new Map([
  ["policy", "f23c3eab5ceb9ca04506af5b627f0646416e97e16f7ed6834af0a2ea8abf44fd"],
  ["sources", "a4e3f858cd6ef4de71f4781f40434b28f3b728bafd9a565d84751e821b782d91"],
  ["capabilities", "713ca68594d9f0a23802efc23d4a1a8c28879ddabfb8021558cc54fbd2c36ab1"],
  [
    "incrementalEnhancements",
    "9c59b9cd38012e1efb0cfa7e6502c961adafeb945ef9a4ba7d8d00dbbc9809b6",
  ],
  ["realAcceptance", "078a65ba2c43d8d3decc9f306d2154727c095a2471d99a37e0d5e5b9a9347026"],
  ["wireGoldens", "6783f006cd5b98eca793f47639fbd9cce0cad9e8e68115758ba6c0fa88f25beb"],
]);
for (const [field, digest] of immutableLegacyDigests) {
  assert(objectDigest(baseline[field]) === digest, `Codex legacy ${field} history changed`);
}

const sourceById = new Map();
const sourceRootById = new Map();
const sourceDeltaIds = new Set();
const sourceDeltaByKey = new Map();

function registerDelta(sourceId, delta) {
  assert(delta.id && !sourceDeltaIds.has(delta.id), `duplicate Codex delta ${delta.id}`);
  assert(
    Array.isArray(delta.commits) &&
      delta.commits.length > 0 &&
      new Set(delta.commits).size === delta.commits.length &&
      delta.commits.every((commit) => commitPattern.test(commit)),
    `${delta.id} has invalid commits`,
  );
  assert(
    Array.isArray(delta.files) && delta.files.length >= 2,
    `${delta.id} must pin implementation and fixture evidence`,
  );
  sourceDeltaIds.add(delta.id);
  sourceDeltaByKey.set(`${sourceId}/${delta.id}`, delta);
  for (const file of delta.files) {
    assert(
      delta.commits.includes(file.commit),
      `${delta.id}:${file.path} uses an undeclared commit`,
    );
    assertSafePath(file.path, `${delta.id}:${file.path ?? "<missing>"}`);
    assert(
      digestPattern.test(file.sha256),
      `${delta.id}:${file.path} has an invalid SHA-256`,
    );
    if (checkSources) {
      const content = gitFile(sourceRootById.get(sourceId), file.commit, file.path, null);
      assert(
        sha256(content) === file.sha256,
        `${sourceId}:${delta.id}:${file.path} drifted from the reviewed object`,
      );
    }
  }
}

for (const source of baseline.sources ?? []) {
  assert(
    source.id && source.rootEnv && source.defaultRelativeRoot,
    "Codex audit source metadata is incomplete",
  );
  assert(!sourceById.has(source.id), `duplicate Codex source ${source.id}`);
  const sourceRoot = path.resolve(
    repoRoot,
    process.env[source.rootEnv] || source.defaultRelativeRoot,
  );
  if (checkSources) {
    assert(fs.existsSync(sourceRoot), `${source.id} source root is unavailable`);
  }
  sourceById.set(source.id, source);
  sourceRootById.set(source.id, sourceRoot);
  for (const delta of source.deltas ?? []) registerDelta(source.id, delta);
}

for (const extension of baseline.sourceExtensions ?? []) {
  assert(sourceById.has(extension.sourceId), "Codex source extension has no legacy source");
  assert(
    Array.isArray(extension.deltas) && extension.deltas.length > 0,
    `${extension.sourceId} source extension has no deltas`,
  );
  for (const delta of extension.deltas) registerDelta(extension.sourceId, delta);
}

const reviewExtensions = new Map();
for (const review of baseline.referenceReviewExtensions ?? []) {
  assert(review.id && !reviewExtensions.has(review.id), "duplicate Codex reference review");
  assert(sourceById.has(review.sourceId), `${review.id} references an unknown source`);
  assert(Number.isFinite(Date.parse(review.reviewedAt)), `${review.id} has invalid reviewedAt`);
  if (review.status === "checkout_unavailable") {
    assert(
      review.lastFrozenSnapshot && review.repository === "CLIProxyAPI",
      `${review.id} has an invalid unavailable-source boundary`,
    );
  } else {
    assert(
      commitPattern.test(review.headCommit) && commitPattern.test(review.headTree) &&
        review.readMode === "read_only_committed_git_objects",
      `${review.id} has an invalid committed-object snapshot`,
    );
    assert(Array.isArray(review.facts) && review.facts.length >= 3, `${review.id} has no review facts`);
    for (const fact of review.facts) {
      assert(["adopt", "differential", "reject"].includes(fact.disposition), `${review.id} has an invalid disposition`);
      assert(commitPattern.test(fact.commit), `${review.id} has an invalid fact commit`);
      assert(Array.isArray(fact.paths) && fact.paths.length > 0, `${review.id} has no fact paths`);
      fact.paths.forEach((value) => assertSafePath(value, `${review.id}:${value}`));
      assert(typeof fact.contract === "string" && fact.contract.trim(), `${review.id} has no fact contract`);
      if (fact.revertedBy) assert(commitPattern.test(fact.revertedBy), `${review.id} has an invalid revert`);
    }
    if (checkSources) {
      assert(
        gitTree(sourceRootById.get(review.sourceId), review.headCommit) === review.headTree,
        `${review.id} HEAD tree drifted`,
      );
    }
  }
  reviewExtensions.set(review.id, review);
}
assert(
  reviewExtensions.has("codex2api-gpt6-astra-2026-09-28") &&
    reviewExtensions.has("cliproxyapi-unavailable-2026-09-28"),
  "Codex GPT-6 reference review boundary is incomplete",
);

const immutableSourceSnapshotDigests = new Map([
  ["cliproxyapi-2026-09-19", "7482b03b5422de54996015f0ba9073435e9568bedb801faeabac0bd5fce42b2d"],
  ["codex2api-2026-09-19", "392793aa5484f5995e76d864053967e7a48a0993bcc0687951278e2a20c7ec42"],
  ["cliproxyapi-2026-09-28", "457a3245056c564ca51de67d8b92e189ef7c2e12ce0c257f643407c86c1ac28c"],
  ["codex2api-2026-09-28", "c3fa197ffac5a51ff8ac8f2b32dfc0a5d855259c45bf9fb073420ae67130f99a"],
]);
const sourceSnapshotById = new Map();
for (const snapshot of baseline.sourceSnapshots ?? []) {
  assert(snapshot.id && !sourceSnapshotById.has(snapshot.id), "duplicate Codex source snapshot");
  assert(sourceById.has(snapshot.sourceId), `${snapshot.id} references an unknown source`);
  assert(snapshot.repository, `${snapshot.id} has no repository name`);
  assert(
    commitPattern.test(snapshot.headCommit) && commitPattern.test(snapshot.headTree),
    `${snapshot.id} has an invalid HEAD commit or tree`,
  );
  assert(
    snapshot.readMode === "read_only_committed_git_objects" &&
      snapshot.worktreeClean === true &&
      snapshot.worktreeChangesExcluded === false,
    `${snapshot.id} does not declare a clean read-only source snapshot`,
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
  "Codex source snapshot history is incomplete",
);

const immutableObservationDigests = new Map([
  ["CX-OBS-0001", "32e6512ff62c59c6ea12063aa60265f3c07ea1f0984a4f1a5245ac9f34106de3"],
  ["CX-OBS-0002", "46c19e4bcbae733e2e4b5d3802b298106370048bf325e723abd654449541570f"],
  ["CX-OBS-0003", "3584318a5e6a311ec80eaf41825642a41a786a452ffe458d8c64c498870b9e02"],
  ["CX-OBS-0004", "fcc9fd8db6baad908a3950e29ab0d7134331ddb40453d7ff6b19b3d391ac17d8"],
  ["CX-OBS-0005", "a128edc58e0c89e8edcbcbc274e3d9c5de0a4fdef1eba4042c8c76679d826a07"],
  ["CX-OBS-0006", "ac4e101b28f3e269690caa7d8899f6ea09af7d0936e1caeafcfd729f2b27e1b7"],
  ["CX-OBS-0007", "2dcf10b7feda01a0477cb88fe3d6b738d41c2fafaba197bc1af93e78188db713"],
  ["CX-OBS-0008", "4f8d72813da963475133c5c391bb1735136945925b0801b44a059bfb044d7dee"],
  ["CX-OBS-0009", "839276010a09a0d6cfda7a696e9269b0eafca49fdcd48373e8e3cc510c29dcf8"],
  ["CX-OBS-0010", "e9aa9b35d0efb21dd9798e30260f7f7487c56b3f5b24e607ac5f427758b997d1"],
  ["CX-OBS-0011", "df783db25d767ed6cfb55138cdf227ada51b2fe8abc19e58ac46e0c80f8a85a9"],
  ["CX-OBS-0012", "10ae993de5900ca4c407c529a8d4fa52b87371f7b5dd81ad280d4c8ccf801a68"],
  ["CX-OBS-0013", "d83df5c1012b6538f174303dede9dfee026b9d530e8d3eee7c4c5d35c0c9ffc4"],
  ["CX-OBS-0014", "c2a511de80fb9b7ace3704266a685ac70dddf2b7e966500e8767fea2dc7d4e3e"],
  ["CX-OBS-0015", "04f104121ee2e9b7760ecdf3ab2ca604a20eec25fa862ff96d4f72092581da6f"],
  ["CX-OBS-0016", "0e748059687a8959fae80bc79954499bf506c6021e2c5f119688ed79f1f79fb5"],
  ["CX-OBS-0017", "0bc88a04a31a4a5ba923cd251ad0279153537d95bebe6542d029910a946915aa"],
  ["CX-OBS-0018", "5706c5e448ce725fbc676ba173cb197425c748741bc02eb41847ee5514fefa4f"],
  ["CX-OBS-0019", "0b5c6d756137d3794188c69d187a39a5239a1965e0bf3703eb5f1cb8130124fe"],
  ["CX-OBS-0020", "9100430b5a592a49484743923e1b9a280297f0bb0da4697608d7d5271b5be403"],
  ["CX-OBS-0021", "cce666da07a67fe7ea146680aa0baf44176018f066ec51b76e5b084af180a29f"],
  ["CX-OBS-0022", "aecb122035f28544e22a22ce11a6f3086d66a3c25b73bbc18e7e1ae2fa1d6c1b"],
]);
const expectedEnhancementIds = new Set([
  "CX-01",
  "CX-02",
  "CX-03",
  "CX-04",
  "CX-05",
  "CX-06",
  "CX-N1",
  "CX-N2",
  "CX-N3",
  "CX-N4",
  "CX-N5",
  "CX-N6",
  "CX-N7",
  "CX-N8",
  "CX-N9",
  "CX-N10",
  "CX-N11",
  "CX-N12",
  "CX-R1",
  "CORE-N1",
  "CORE-N2",
  "LIVE-N1",
]);
const observedEnhancementIds = new Set();
const observedDeltaKeys = new Set();
const observationIds = new Set();
for (const observation of baseline.observations ?? []) {
  assert(observation.id && !observationIds.has(observation.id), "duplicate Codex observation");
  observationIds.add(observation.id);
  assert(observation.providerFamily === "codex", `${observation.id} changed provider family`);
  assert(Number.isFinite(Date.parse(observation.observedAt)), `${observation.id} has invalid observedAt`);
  assert(
    ["adopt", "differential", "live_gate", "reject"].includes(observation.disposition),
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
  const snapshot = sourceSnapshotById.get(reference.snapshotId);
  const deltaKey = `${reference.sourceId}/${reference.deltaId}`;
  const delta = sourceDeltaByKey.get(deltaKey);
  assert(
    snapshot && snapshot.sourceId === reference.sourceId,
    `${observation.id} has an invalid source snapshot`,
  );
  assert(snapshot.repository === reference.repository, `${observation.id} changed repository identity`);
  assert(delta, `${observation.id} references an unknown frozen source delta`);
  assert(
    Array.isArray(reference.objects) && reference.objects.length > 0,
    `${observation.id} has no committed source objects`,
  );
  const objectCommits = new Set();
  for (const object of reference.objects) {
    assert(
      commitPattern.test(object.commit) && commitPattern.test(object.tree),
      `${observation.id} has an invalid reference commit or tree`,
    );
    assert(!objectCommits.has(object.commit), `${observation.id} repeats a source commit`);
    objectCommits.add(object.commit);
    assert(
      Array.isArray(object.paths) && object.paths.length > 0,
      `${observation.id}:${object.commit} has no source paths`,
    );
    for (const sourcePath of object.paths) {
      assertSafePath(sourcePath, `${observation.id}:${sourcePath ?? "<missing>"}`);
    }
    assert(
      Array.isArray(object.symbols) &&
        object.symbols.length > 0 &&
        object.symbols.every((symbol) => typeof symbol === "string" && symbol.trim()),
      `${observation.id}:${object.commit} has no source symbols`,
    );
  }
  assert(
    JSON.stringify([...objectCommits].sort()) === JSON.stringify([...delta.commits].sort()),
    `${observation.id} source commits do not match the frozen delta`,
  );
  for (const file of delta.files) {
    assert(
      reference.objects.some(
        (object) => object.commit === file.commit && object.paths.includes(file.path),
      ),
      `${observation.id} omitted frozen source path ${file.commit}:${file.path}`,
    );
  }
  const expectedSourceDigest = sha256(
    JSON.stringify({
      sourceId: reference.sourceId,
      deltaId: reference.deltaId,
      commits: delta.commits,
      files: delta.files,
    }),
  );
  assert(
    digestPattern.test(reference.sourceDigest) &&
      reference.sourceDigest === expectedSourceDigest,
    `${observation.id} source digest drifted`,
  );
  observedDeltaKeys.add(deltaKey);

  const target = observation.target ?? {};
  assert(
    commitPattern.test(target.baselineCommit) && commitPattern.test(target.baselineTree),
    `${observation.id} has an invalid target baseline commit or tree`,
  );
  assert(
    gitTree(repoRoot, target.baselineCommit) === target.baselineTree,
    `${observation.id} target baseline tree drifted`,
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
        commitPattern.test(target.implementationTree),
      `${observation.id} has an invalid target implementation commit or tree`,
    );
    assert(
      target.baselineCommit !== target.implementationCommit &&
        gitTree(repoRoot, target.implementationCommit) === target.implementationTree,
      `${observation.id} target implementation tree drifted`,
    );
    assert(
      Array.isArray(target.fixtureIds) && target.fixtureIds.length > 0,
      `${observation.id} has no implementation fixtures`,
    );
  }
  const contractCommit = rejected ? target.baselineCommit : target.implementationCommit;
  const targetSources = [];
  for (const contract of target.contracts ?? []) {
    assertSafePath(contract.path, `${observation.id}:${contract.path ?? "<missing>"}`);
    const source = gitFile(repoRoot, contractCommit, contract.path);
    targetSources.push(source);
    assert(
      Array.isArray(contract.anchors) &&
        contract.anchors.length > 0 &&
        contract.anchors.every((anchor) => source.includes(anchor)),
      `${observation.id} has an unavailable committed target anchor`,
    );
  }
  assert(targetSources.length > 0, `${observation.id} has no target contracts`);
  if (!rejected) {
    assert(
      target.fixtureIds.every((fixture) =>
        targetSources.some((source) => source.includes(fixture)),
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
    for (const object of reference.objects) {
      assert(
        gitTree(sourceRoot, object.commit) === object.tree,
        `${observation.id}:${object.commit} source tree drifted`,
      );
      const sourceText = object.paths
        .map((sourcePath) => gitFile(sourceRoot, object.commit, sourcePath))
        .join("\n");
      assert(
        object.symbols.every((symbol) => sourceText.includes(symbol)),
        `${observation.id}:${object.commit} source symbol drifted`,
      );
    }
  }
}
assert(
  observationIds.size === immutableObservationDigests.size,
  "Codex observation history is incomplete",
);
assert(
  JSON.stringify([...observedEnhancementIds].sort()) ===
    JSON.stringify([...expectedEnhancementIds].sort()),
  "Codex enhancement observation coverage is incomplete",
);
assert(
  [...sourceDeltaByKey.keys()].every((key) => observedDeltaKeys.has(key)),
  "Codex frozen source deltas are not fully mapped to observations",
);

assert(
  objectDigest(baseline.secondRoundReviews) ===
    "6351b9ce9744d8cf422497deed9b8291ea45aff6b879727a4445d14096f62a87",
  "Codex second-round review history changed",
);
const secondRoundReview = baseline.secondRoundReviews?.[0];
assert(
  baseline.secondRoundReviews?.length === 1 &&
    secondRoundReview?.id === "CODEX-R2-FINAL-2026-09-28" &&
    secondRoundReview.status === "reviewed_and_fixed" &&
    secondRoundReview.reviewedAt === "2026-09-28T00:00:00Z" &&
    JSON.stringify(secondRoundReview.sourceObservationIds) ===
      JSON.stringify(["CX-OBS-0016", "CX-OBS-0022"]) &&
    secondRoundReview.sourceObservationIds.every((id) => observationIds.has(id)) &&
    secondRoundReview.reviewedImplementationCommit ===
      "f8907742b163b239a981cddcc3962410f0712677" &&
    secondRoundReview.reviewedImplementationTree ===
      "9e4bfc5d8fdfd882c74bc63d1f2ab3510bea5a33" &&
    gitTree(repoRoot, secondRoundReview.reviewedImplementationCommit) ===
      secondRoundReview.reviewedImplementationTree &&
    secondRoundReview.targetReviewCommit ===
      "26eb389e5b0c8457f64bb70f60614ff5b1c1a140" &&
    secondRoundReview.targetReviewTree ===
      "a94fe6d6249e7a2f10bfded310cb8c0da36cd1d0" &&
    gitTree(repoRoot, secondRoundReview.targetReviewCommit) ===
      secondRoundReview.targetReviewTree &&
    secondRoundReview.productionDelta ===
      "CX-N7 and CX-N12 boundary corrections only" &&
    secondRoundReview.liveReceiptState === "unchanged_live_pending",
  "Codex second-round review identity changed",
);
const finalReviewFindings = new Map(
  (secondRoundReview.findings ?? []).map((finding) => [finding.id, finding]),
);
for (const [id, enhancementId] of [
  ["anonymous_responses_sse_frame", "CX-N7"],
  ["composition_reference_required", "CX-N12"],
]) {
  const finding = finalReviewFindings.get(id);
  assert(
    finding?.enhancementId === enhancementId &&
      finding.disposition === "fixed_fixture_verified" &&
      finding.evidence?.length === 1,
    `Codex final-review finding ${id} changed`,
  );
  for (const evidence of finding.evidence) {
    assertSafePath(evidence.path, `${id} evidence path`);
    const source = gitFile(
      repoRoot,
      secondRoundReview.targetReviewCommit,
      evidence.path,
    );
    assert(
      evidence.anchors?.length > 0 &&
        evidence.anchors.every((anchor) => source.includes(anchor)),
      `${id} is missing a committed target anchor`,
    );
  }
}
assert(
  finalReviewFindings.size === 2 &&
    finalReviewFindings
      .get("anonymous_responses_sse_frame")
      ?.reason.includes("must fail closed") &&
    finalReviewFindings
      .get("composition_reference_required")
      ?.reason.includes("conservatively preserved"),
  "Codex final-review boundary reasons changed",
);

const capabilities = new Map(
  (baseline.capabilities ?? []).map((capability) => [capability.id, capability]),
);
assert(capabilities.size === 6, "Codex enhancement contract must contain CX-01 through CX-06");
for (let index = 1; index <= 6; index += 1) {
  const id = `CX-0${index}`;
  const capability = capabilities.get(id);
  assert(capability, `Codex enhancement contract is missing ${id}`);
  const localPath = path.resolve(repoRoot, capability.path);
  assert(
    localPath.startsWith(`${repoRoot}${path.sep}`) && fs.existsSync(localPath),
    `${id} local contract path is unavailable`,
  );
  const source = fs.readFileSync(localPath, "utf8");
  for (const anchor of capability.anchors ?? []) {
    assert(source.includes(anchor), `${id} is missing local anchor ${anchor}`);
  }
}
for (const id of ["CX-01", "CX-02", "CX-04"]) {
  assert(
    capabilities.get(id)?.status === "fixture_verified",
    `${id} must remain fixture_verified`,
  );
}
for (const id of ["CX-03", "CX-05", "CX-06"]) {
  const capability = capabilities.get(id);
  assert(capability?.status === "live_pending", `${id} must remain live_pending`);
  assert(capability.runtimeEnabled === false, `${id} cannot be enabled without evidence`);
}

const incrementalEnhancementList = [
  ...(baseline.incrementalEnhancements ?? []),
  ...(baseline.incrementalEnhancementExtensions ?? []),
];
const incrementalEnhancements = new Map(
  incrementalEnhancementList.map((enhancement) => [
    enhancement.id,
    enhancement,
  ]),
);
assert(
  incrementalEnhancements.size === incrementalEnhancementList.length &&
    incrementalEnhancements.size === 12,
  "Codex incremental contract must contain unique CX-N1 through CX-N12",
);
for (let index = 1; index <= 12; index += 1) {
  const id = `CX-N${index}`;
  const enhancement = incrementalEnhancements.get(id);
  assert(enhancement, `Codex incremental contract is missing ${id}`);
  assert(
    enhancement.status === "fixture_verified",
    `${id} must be fixture_verified without claiming live evidence`,
  );
  const referenceDeltas = enhancement.referenceDeltas ??
    [enhancement.referenceDelta].filter(Boolean);
  assert(
    referenceDeltas.length > 0 &&
      new Set(referenceDeltas).size === referenceDeltas.length &&
      referenceDeltas.every((deltaId) => sourceDeltaIds.has(deltaId)),
    `${id} references an unknown or duplicate source delta`,
  );
  assert(
    Array.isArray(enhancement.evidence) && enhancement.evidence.length > 0,
    `${id} must pin local evidence`,
  );
  for (const evidence of enhancement.evidence) {
    const localPath = path.resolve(repoRoot, evidence.path);
    assert(
      localPath.startsWith(`${repoRoot}${path.sep}`) && fs.existsSync(localPath),
      `${id} local evidence path is unavailable`,
    );
    const source = fs.readFileSync(localPath, "utf8");
    for (const anchor of evidence.anchors ?? []) {
      assert(source.includes(anchor), `${id} is missing local anchor ${anchor}`);
    }
  }
}
assert(
  incrementalEnhancements.get("CX-N10")?.authorityBoundary?.includes("diagnostic-only") &&
    incrementalEnhancements.get("CX-N10")?.authorityBoundary?.includes("actual_model") &&
    incrementalEnhancements.get("CX-N10")?.authorityBoundary?.includes("Router Share"),
  "CX-N10 lost its diagnostic-only routing, billing, or Router boundary",
);
assert(
  incrementalEnhancements.get("CX-N11")?.queueCapacity === 8 &&
    incrementalEnhancements.get("CX-N11")?.pendingWriteAdmission?.includes("exact top-level response.steer") &&
    incrementalEnhancements.get("CX-N11")?.pendingWriteAdmission?.includes("fail closed"),
  "CX-N11 lost its bounded exact-steering admission contract",
);
assert(
  incrementalEnhancements.get("CX-N12")?.referenceBoundary?.includes("$ref") &&
    incrementalEnhancements.get("CX-N12")?.referenceBoundary?.includes("$dynamicRef"),
  "CX-N12 lost its opaque reference boundary",
);
assert(
  incrementalEnhancements.get("CX-N3")?.replayBoundary?.includes("same Account") &&
    incrementalEnhancements.get("CX-N3")?.replayBoundary?.includes("never replayed"),
  "CX-N3 lost its fixed-binding stale-socket replay boundary",
);
const memoryContract = incrementalEnhancements.get("CX-N4");
assert(
  memoryContract?.errorContract?.httpStatus === 503 &&
    memoryContract.errorContract.retryAfterSeconds === 1 &&
    memoryContract.errorContract.code === "tokenswitch_request_memory_exhausted" &&
    memoryContract.errorContract.websocketTerminal === "error_then_close",
  "CX-N4 stable memory-exhaustion error contract changed",
);
for (const invariant of [
  "active upstream",
  "HTTP replay",
  "account fallback",
  "Provider fallback",
  "rail fallback",
  "site fallback",
]) {
  assert(
    memoryContract?.fallbackBoundary?.includes(invariant),
    `CX-N4 memory boundary lost ${invariant}`,
  );
}
assert(
  capabilities.get("CX-05").benchmarkEvidence === false &&
    capabilities.get("CX-05").upstreamReceipt === false,
  "CX-05 requires both benchmark and upstream receipt gates",
);
assert(
  capabilities.get("CX-06").dependsOn === "CX-03",
  "CX-06 must remain gated on GPT Image 2.5 evidence",
);

const imageVariants = capabilities.get("CX-03").variants ?? [];
assert(imageVariants.length === 3, "CX-03 must track exactly three image variants");
const expectedModels = [
  "gpt-image-2.5",
  "gpt-image-2.5-flare",
  "gpt-image-2.5-sunburst",
];
const evidenceFields = [
  "generation",
  "multipartEdit",
  "normalization",
  "sizeQuality",
  "usage",
  "error",
  "quotaCooldown",
];
for (const model of expectedModels) {
  const variant = imageVariants.find((candidate) => candidate.model === model);
  assert(variant, `CX-03 is missing independent gate ${model}`);
  assert(
    evidenceFields.every((field) => variant[field] === "live_pending"),
    `${model} improperly claims live image evidence`,
  );
}
const realAcceptance = baseline.realAcceptance;
assert(
  realAcceptance?.receiptSchemaVersion === 1 &&
    realAcceptance.harnessRevision === 1,
  "Codex real-acceptance receipt schema changed",
);
const acceptanceOperations = new Map(
  [
    ...(realAcceptance.operations ?? []),
    ...(baseline.realAcceptanceExtensions ?? []).flatMap(
      (extension) => extension.operations ?? [],
    ),
  ].map((operation) => [
    operation.operation,
    operation,
  ]),
);
assert(
  acceptanceOperations.size === 5,
  "Codex live gate must contain Astra, three image variants and WS prewarm",
);
const expectedOperations = new Map([
  ["gpt_image_2_5", "gpt-image-2.5"],
  ["gpt_image_2_5_flare", "gpt-image-2.5-flare"],
  ["gpt_image_2_5_sunburst", "gpt-image-2.5-sunburst"],
  ["ws_prewarm", null],
  ["gpt_6_astra", "gpt-6-astra"],
]);
for (const [operationId, expectedModel] of expectedOperations) {
  const operation = acceptanceOperations.get(operationId);
  assert(operation, `Codex real acceptance is missing ${operationId}`);
  assert(
    operation.model === expectedModel &&
      operation.status === "live_pending" &&
      operation.receipt === null,
    `${operationId} improperly claims live evidence`,
  );
  assert(
    Array.isArray(operation.requiredChecks) &&
      operation.requiredChecks.length >= 10 &&
      new Set(operation.requiredChecks).size === operation.requiredChecks.length &&
      operation.requiredChecks.includes("bound_account_provider_share") &&
      operation.requiredChecks.includes("decoy_zero_requests") &&
      operation.requiredChecks.includes("secret_scan"),
    `${operationId} has an incomplete or duplicate check set`,
  );
  assert(
    Array.isArray(operation.requiredBodyHashes) &&
      operation.requiredBodyHashes.length >= 5 &&
      new Set(operation.requiredBodyHashes).size === operation.requiredBodyHashes.length,
    `${operationId} has an incomplete body-hash set`,
  );
  assert(
    Array.isArray(operation.requiredMeasurements) &&
      operation.requiredMeasurements.length === 5 &&
      new Set(operation.requiredMeasurements).size === operation.requiredMeasurements.length,
    `${operationId} has an incomplete measurement set`,
  );
}
for (const operationId of [
  "gpt_image_2_5",
  "gpt_image_2_5_flare",
  "gpt_image_2_5_sunburst",
]) {
  const checks = acceptanceOperations.get(operationId).requiredChecks;
  for (const check of [
    "generation_nonstream_b64",
    "generation_stream_terminal",
    "multipart_edit_large_input",
    "responses_image_tool_sse",
    "responses_image_tool_json",
    "usage_present",
    "error_mapping_bounded",
    "quota_usage_limit_account_cooldown",
    "capacity_or_unknown_share_model_cooldown",
    "capability_restart_persistence",
    "shared_store_cross_replica",
    "cloudflare_stream_flush",
    "no_model_fallback",
    "no_post_commit_replay",
  ]) {
    assert(checks.includes(check), `${operationId} lost required check ${check}`);
  }
}
for (const check of [
  "upstream_prewarm_accepted",
  "benchmark_sample_set",
  "stable_ttfb_benefit",
  "same_session_connection_reuse",
  "pre_response_create_http_fallback",
  "post_response_create_no_replay",
  "shared_attempt_budget",
]) {
  assert(
    acceptanceOperations.get("ws_prewarm").requiredChecks.includes(check),
    `ws_prewarm lost required check ${check}`,
  );
}
for (const check of [
  "account_manifest_entitlement",
  "responses_http_json",
  "responses_sse_terminal",
  "responses_websocket_terminal",
  "reasoning_max_accepted",
  "responses_lite_accepted",
  "structured_output_ws_lite_lengths",
  "usage_limit_account_scope",
  "model_capacity_share_model_scope",
  "sibling_model_quota_control",
  "no_prism_route",
  "no_model_fallback",
]) {
  assert(
    acceptanceOperations.get("gpt_6_astra").requiredChecks.includes(check),
    `gpt_6_astra lost required check ${check}`,
  );
}
for (const publishPath of [
  "assets/contract/provider-registry.json",
  "src/proxy/codex_models.rs",
]) {
  const source = fs.readFileSync(path.join(repoRoot, publishPath), "utf8");
  for (const model of expectedModels) {
    assert(!source.includes(model), `${model} was published by ${publishPath} before evidence`);
  }
}

const imageProbe = fs.readFileSync(
  path.join(repoRoot, "scripts/smoke/codex-images-real.mjs"),
  "utf8",
);
assert(
  imageProbe.includes('verificationState: "probe_only"') &&
    imageProbe.includes('liveState: "live_pending"') &&
    !imageProbe.includes("boundedText(Buffer.concat(chunks))") &&
    !imageProbe.includes("value.error?.message"),
  "Codex image probe may claim acceptance or expose raw upstream failures",
);
const receiptHarness = fs.readFileSync(
  path.join(repoRoot, "scripts/smoke/codex-real-receipt.mjs"),
  "utf8",
);
for (const operationId of expectedOperations.keys()) {
  assert(
    receiptHarness.includes(operationId),
    `Codex receipt harness is missing ${operationId}`,
  );
}
for (const boundary of [
  'verificationState: "blocked_inputs"',
  'liveState: "live_pending"',
  "receipt file must stay outside the repository",
  "receipt file must have mode 0600",
  "crossAccountFallback: \"disabled\"",
  "postCommitReplay: \"disabled\"",
]) {
  assert(
    receiptHarness.includes(boundary),
    `Codex receipt harness lost boundary ${boundary}`,
  );
}

const golden = baseline.wireGoldens;
assert(
  golden?.capacityFailure?.input?.sequence_number ===
    golden?.capacityFailure?.expected?.sequence_number,
  "Codex capacity golden lost sequence_number",
);
assert(
  golden?.capacityFailure?.input?.error?.details?.retry?.opaque?.length === 3 &&
    JSON.stringify(golden.capacityFailure.input.error.details) ===
      JSON.stringify(golden.capacityFailure.expected.error.details),
  "Codex capacity golden lost nested error details",
);
assert(
  golden?.successfulFrames?.at(0)?.type === "response.created" &&
    golden?.successfulFrames?.at(-1)?.type === "response.completed",
  "Codex first/last frame golden changed",
);
assert(
  golden?.namedToolOutputRequest?.input?.[0]?.name &&
    !golden.namedToolOutputRequest.input[0].call_id,
  "Codex named tool-output golden no longer covers missing call_id",
);
assert(
  golden?.websocketHttpFallback?.allowedOnlyBeforeResponseCreateSent === true &&
    golden.websocketHttpFallback.sameProvider === true &&
    golden.websocketHttpFallback.sameAccount === true &&
    golden.websocketHttpFallback.sharedAttemptBudget === true &&
    golden.websocketHttpFallback.postCommitReplay === false,
  "Codex WS to HTTP fallback boundary changed",
);

const r4Ids = new Set(["R4-CX-01", "R4-CX-02", "R4-CX-03", "R4-CX-04", "R4-CX-05", "R4-CORE-02", "R4-CORE-03"]);
for (const review of baseline.r4Reviews ?? []) {
  assert(r4Ids.delete(review.id), `unexpected or duplicate Codex R4 review ${review.id}`);
  const noWire = review.id === "R4-CX-05";
  assert(
    Number.isFinite(Date.parse(review.reviewedAt)) &&
      review.status === (noWire ? "working_tree_reviewed_no_wire_delta" : "working_tree_fixture_verified") &&
      review.decision === (noWire ? "keep_current_encoding" : "adapt") &&
      review.liveAcceptance === "live_pending",
    `${review.id} claims an unsupported R4 evidence state`,
  );
  assert(Array.isArray(review.sources) && review.sources.length > 0, `${review.id} lacks frozen sources`);
  for (const source of review.sources) {
    assert(
      sourceById.has(source.sourceId) && commitPattern.test(source.snapshotCommit) &&
        commitPattern.test(source.snapshotTree) && source.files?.length >= 2,
      `${review.id} has an invalid R4 source snapshot`,
    );
    for (const file of source.files) {
      assertSafePath(file.path, `${review.id} source`);
      assert(digestPattern.test(file.sha256), `${review.id} source digest is invalid`);
      if (checkSources) {
        const sourceRoot = sourceRootById.get(source.sourceId);
        assert(
          gitTree(sourceRoot, source.snapshotCommit) === source.snapshotTree &&
            sha256(gitFile(sourceRoot, source.snapshotCommit, file.path, null)) === file.sha256,
          `${review.id} source object drifted`,
        );
      }
    }
  }
  assert(
    commitPattern.test(review.target?.baselineCommit) && review.target.implementationCommit === null &&
      review.target.readMode === "working_tree" &&
      review.target.validationScope?.includes("excluding_concurrent_Share_Market") &&
      Array.isArray(review.target.contracts) && review.target.contracts.length > 0,
    `${review.id} must distinguish isolated working-tree validation from committed implementation`,
  );
  for (const contract of review.target.contracts) {
    assertSafePath(contract.path, `${review.id} target`);
    const content = fs.readFileSync(path.join(repoRoot, contract.path), "utf8");
    assert(
      Array.isArray(contract.anchors) && contract.anchors.length > 0 &&
        contract.anchors.every((anchor) => content.includes(anchor)),
      `${review.id} has an unavailable local fixture anchor`,
    );
  }
  if (review.id === "R4-CORE-03") {
    const timing = review.timingContract;
    assert(timing?.requestOrigin === "forwarding_entry_after_API_ingress" &&
      timing.attemptOrigin === "preparation_after_retry_wait" &&
      timing.httpDelivery === "body_handoff_only" &&
      timing.websocketDelivery === "local_sink_send_completion" &&
      timing.upstreamWriteCompletion === "writer_success_only_never_conservative_Sent" &&
      timing.release === "last_tracked_request_budget_owner" &&
      timing.unclassifiedExits === "unfinished" &&
      timing.waitIntervals === "operation_wall_time_may_overlap" &&
      timing.legacyFirstTokenChanged === false && timing.controlsCountAsFirstSemantic === false &&
      JSON.stringify(timing.labels) === JSON.stringify(["provider_type", "surface", "scope", "phase", "result"]),
      "Codex timing must distinguish forwarding origin, semantic content, local handoff/write and final logical release");
    assert(review.measurement?.path === "assets/contract/codex-r4-server-probe.json" &&
      review.measurement.evidenceState === "offline_loopback_test_assembly_measurement" &&
      review.measurement.sha256 === sha256(fs.readFileSync(path.join(repoRoot, review.measurement.path))) &&
      review.measurement.baselineSpeedupClaim === false && review.measurement.productionCapacityClaim === false,
      "timing measurement must identify a frozen Server test assembly without claiming production speedup/capacity");
  }
  if (noWire) {
    assert(JSON.stringify(review.keptEncoding) === JSON.stringify({ outboundHttp: true, downstreamHttp: true, websocket: true }) &&
      review.broad400415ReplayAdopted === false && review.vendorAcceptance === "live_pending" &&
      review.offlineDecisionComplete === true && review.outstanding?.length === 0 &&
      review.futureEnablementRequires?.includes("bounded_codec_scratch_and_owner_lifecycle") &&
      review.futureEnablementRequires?.includes("same_endpoint_same_rail_vendor_acceptance") &&
      review.futureEnablementRequires?.includes("stream_flush_negotiation_and_replay_contracts"),
      "Codex compression decision must close this round without enabling wire or broad plaintext replay");
  }
  if (review.id === "R4-CORE-02") {
    assert(review.outstanding?.includes("per_provider_review_of_independent_long_lived_cache_ownership"),
      "process-parent fixtures cannot claim completion of unreviewed Provider cache ownership");
  }
}
assert(r4Ids.size === 0, "Codex R4 fixture coverage is incomplete");

const codecProbe = JSON.parse(fs.readFileSync(path.join(repoRoot, "assets/contract/codex-r4-compression-probe.json"), "utf8"));
assert(
  codecProbe.format === "tokenswitch-codex-compression-codec-probe" && codecProbe.schemaVersion === 1 &&
    codecProbe.evidenceState === "offline_synthetic_codec_measurement" &&
    codecProbe.networkRequests === 0 && codecProbe.serverStarted === false &&
    codecProbe.scriptSha256 === sha256(fs.readFileSync(path.join(repoRoot, "scripts/bench/codex-request-compression.py"))),
  "Codex codec measurements must identify their local generator and evidence boundary",
);
assert(
  codecProbe.results?.length === 4 && codecProbe.results.every((result) =>
    result.roundTripExact === true && result.samples >= 3 && digestPattern.test(result.inputSha256) &&
      result.plainBodyBytes > 0 && result.zstdBodyBytes > 0 &&
      ["p50", "p95", "p99"].every((key) => Number.isFinite(result.encodingCpuMs?.[key]) && result.encodingCpuMs[key] >= 0)),
  "Codex codec measurements lack reproducible inputs or valid results",
);
assert(
  codecProbe.limits?.includes("does_not_measure_TTFT_cancellation_or_upstream_acceptance") &&
    codecProbe.decision === "keep_current_outbound_encoding_pending_transport_and_endpoint_evidence",
  "Codex codec measurements cannot claim production acceptance or enable compression",
);

const serverProbe = JSON.parse(fs.readFileSync(path.join(repoRoot, "assets/contract/codex-r4-server-probe.json"), "utf8"));
auditCodexServerProbe(serverProbe, codecProbe);
for (const source of ["scripts/bench/codex-server-probe.py", "scripts/bench/codex-request-compression.py", "src/test_support/codex_server_probe.rs"]) {
  assert(serverProbe.sourceSha256?.[source] === sha256(fs.readFileSync(path.join(repoRoot, source))),
    `Codex Server measurement source changed: ${source}`);
}
assert(baseline.r4CategoryReview?.status === "offline_complete" &&
  baseline.r4CategoryReview.implementationCommit === null &&
  baseline.r4CategoryReview.liveAcceptance === "live_pending" &&
  baseline.r4CategoryReview.concurrentShareMarketValidated === false,
  "Codex category review must keep working-tree, live and concurrent integration evidence separate");

console.log(
  `codex reference delta audit ok (${sourceDeltaIds.size} deltas, ${observationIds.size} immutable observations, ${baseline.r4Reviews.length} R4 working-tree reviews, ${acceptanceOperations.size} live-pending operations${
    checkSources ? ", external objects verified" : ", external check optional"
  })`,
);
