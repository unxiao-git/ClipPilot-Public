import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repositoryRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const trackedPaths = execFileSync("git", ["ls-files", "-z"], {
  cwd: repositoryRoot,
  encoding: "utf8",
})
  .split("\0")
  .filter(Boolean)
  .map((filePath) => filePath.replaceAll(String.fromCharCode(92), "/"));

const bannedRules = [
  ["node_modules/", (filePath) => filePath === "node_modules" || filePath.startsWith("node_modules/")],
  ["dist/", (filePath) => filePath === "dist" || filePath.startsWith("dist/")],
  ["portable-dist/", (filePath) => filePath === "portable-dist" || filePath.startsWith("portable-dist/")],
  ["src-tauri/target*/", (filePath) => filePath.startsWith("src-tauri/target")],
  ["src-tauri/gen/", (filePath) => filePath.startsWith("src-tauri/gen/")],
  ["config/", (filePath) => filePath.startsWith("config/")],
  ["data/", (filePath) => filePath.startsWith("data/")],
  ["assets/clipboard-images/", (filePath) => filePath.startsWith("assets/clipboard-images/")],
  ["logs/", (filePath) => filePath.startsWith("logs/")],
  ["docs_ai/", (filePath) => filePath.startsWith("docs_ai/")],
  ["workspaces/", (filePath) => filePath.startsWith("workspaces/")],
  [".superpowers/", (filePath) => filePath.startsWith(".superpowers/")],
  ["ai_workflow_core/", (filePath) => filePath.startsWith("ai_workflow_core/")],
  ["docs/superpowers/plans/", (filePath) => filePath.startsWith("docs/superpowers/plans/")],
  ["AGENTS.md", (filePath) => filePath === "AGENTS.md"],
  [".env", (filePath) => filePath === ".env" || filePath.startsWith(".env.")],
  ["docs/feedback.md", (filePath) => filePath === "docs/feedback.md"],
  ["local database/image/log files", (filePath) => /\.(?:db|sqlite|sqlite3|log)$/i.test(filePath)],
  ["screenshots/", (filePath) => filePath.startsWith("screenshots/")],
];

const bannedPaths = trackedPaths.filter((filePath) =>
  bannedRules.some(([, matches]) => matches(filePath)),
);

const requiredIgnoreMarkers = [
  "portable-dist/",
  "src-tauri/target*/",
  "/config/",
  "/data/",
  "/assets/clipboard-images/",
  "/logs/",
  "docs_ai/",
  "workspaces/",
  ".superpowers/",
  "ai_workflow_core/",
  "AGENTS.md",
  "docs/feedback.md",
  "docs/superpowers/plans/",
];
const gitignore = fs.readFileSync(path.join(repositoryRoot, ".gitignore"), "utf8");
const missingIgnoreMarkers = requiredIgnoreMarkers.filter((marker) => !gitignore.includes(marker));

const requiredFiles = [
  "README.md",
  "LICENSE",
  "scripts/build-portable.ps1",
];
const missingRequiredFiles = requiredFiles.filter(
  (filePath) => !fs.existsSync(path.join(repositoryRoot, filePath)),
);

const contentScanExcludedPathPrefixes = ["src-tauri/src/config/"];
const forbiddenContentMarkers = [
  "E:/Workspace/AIWorkspace/" + "ClipPilot/",
  "E:\\Workspace\\AIWorkspace\\" + "ClipPilot\\",
  "App" + "Data",
  "D:/" + "self-Tools",
  "D:\\" + "self-Tools",
];
const contentViolations = trackedPaths.flatMap((filePath) => {
  if (contentScanExcludedPathPrefixes.some((prefix) => filePath.startsWith(prefix))) {
    return [];
  }

  const content = fs.readFileSync(path.join(repositoryRoot, filePath), "utf8");
  return forbiddenContentMarkers
    .filter((marker) => content.includes(marker))
    .map((marker) => ({ filePath, marker }));
});

if (process.argv.includes("--list-banned")) {
  process.stdout.write(bannedPaths.join("\n"));
  process.exit(bannedPaths.length > 0 ? 1 : 0);
}

assert.equal(
  bannedPaths.length,
  0,
  [
    "Banned paths are still tracked:",
    ...bannedPaths.map((filePath) => `- ${filePath}`),
  ].join("\n"),
);
assert.deepEqual(
  contentViolations,
  [],
  [
    "Forbidden private content is still tracked:",
    ...contentViolations.map(({ filePath, marker }) => `- ${filePath}: ${marker}`),
  ].join("\n"),
);
assert.deepEqual(missingIgnoreMarkers, [], `Missing .gitignore rules: ${missingIgnoreMarkers.join(", ")}`);
assert.deepEqual(missingRequiredFiles, [], `Missing required files: ${missingRequiredFiles.join(", ")}`);

console.log("Repository hygiene check passed.");
