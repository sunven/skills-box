import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

function isAllowedArchiveForTarget(target, assetName) {
  if (target.startsWith("darwin-")) {
    return assetName.endsWith(".app.tar.gz");
  }
  if (target.startsWith("windows-")) {
    return (
      assetName.endsWith("-setup.exe") ||
      assetName.endsWith(".nsis.zip") ||
      assetName.endsWith(".msi")
    );
  }
  return false;
}

function publicAssetUrl(repo, tag, assetName) {
  return `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(assetName)}`;
}

// tauri-action v1 emits REST asset URLs. Public downloads must work even
// when the anonymous API quota for the user's IP is exhausted.
export function publicUpdaterManifest(manifest, release, repo, tag, requiredTargets = ["darwin-aarch64"]) {
  if (release.tag_name !== tag || `v${manifest.version}` !== tag) {
    throw new Error("Updater manifest and release must match the requested tag");
  }
  const platforms = { ...manifest.platforms };
  for (const required of requiredTargets) {
    if (!platforms[required]) throw new Error(`Missing ${required} update`);
  }
  for (const [target, entry] of Object.entries(platforms)) {
    if (!entry.url || !entry.signature?.trim()) throw new Error(`Missing URL or signature for ${target}`);
    const asset = release.assets.find(({ url, browser_download_url }) =>
      entry.url === url || entry.url === browser_download_url
    );
    if (!asset || !isAllowedArchiveForTarget(target, asset.name) ||
        asset.browser_download_url !== publicAssetUrl(repo, tag, asset.name)) {
      throw new Error(`No matching public release archive for ${target}`);
    }
    platforms[target] = { ...entry, url: asset.browser_download_url };
  }
  return { ...manifest, platforms };
}

/**
 * Build a multi-platform Tauri v2 updater manifest directly from a GitHub
 * release object and its downloaded `.sig` files, avoiding concurrent
 * `latest.json` write races across matrix jobs.
 */
export function buildUpdaterManifestFromRelease(release, signatures, repo, tag, requiredTargets = ["darwin-aarch64", "windows-x86_64"]) {
  if (release.tag_name !== tag) {
    throw new Error("Release tag must match the requested tag");
  }
  const version = tag.replace(/^v/, "");
  const platforms = {};

  const attach = (targets, matcher) => {
    const asset = release.assets.find(({ name }) => matcher(name));
    if (!asset) return;
    const sigName = `${asset.name}.sig`;
    const signature = signatures[sigName]?.trim();
    if (!signature) {
      throw new Error(`Missing signature content for ${sigName}`);
    }
    for (const target of targets) {
      platforms[target] = { signature, url: asset.browser_download_url };
    }
  };

  attach(
    ["darwin-aarch64", "darwin-aarch64-app"],
    (name) => name.endsWith(".app.tar.gz") && (name.includes("aarch64") || name.includes("arm64")),
  );
  attach(
    ["windows-x86_64", "windows-x86_64-nsis"],
    (name) => name.endsWith("-setup.exe") && (name.includes("x64") || name.includes("x86_64")),
  );

  const manifest = {
    version,
    notes: release.body ?? "",
    pub_date: release.published_at ?? new Date().toISOString(),
    platforms,
  };
  return publicUpdaterManifest(manifest, release, repo, tag, requiredTargets);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const read = (path) => JSON.parse(readFileSync(path, "utf8"));
  if (args[0] === "--build") {
    const [, releasePath, sigDir, repo, tag] = args;
    const release = read(releasePath);
    const signatures = {};
    for (const asset of release.assets ?? []) {
      if (asset.name.endsWith(".sig")) {
        signatures[asset.name] = readFileSync(join(sigDir, asset.name), "utf8");
      }
    }
    const result = buildUpdaterManifestFromRelease(release, signatures, repo, tag);
    process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
  } else {
    const [manifestPath, releasePath, repo, tag] = args;
    const result = publicUpdaterManifest(read(manifestPath), read(releasePath), repo, tag);
    process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
  }
}
