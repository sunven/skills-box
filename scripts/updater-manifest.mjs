import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

// tauri-action v1 emits REST asset URLs. Public downloads must work even
// when the anonymous API quota for the user's IP is exhausted.
export function publicUpdaterManifest(manifest, release, repo, tag) {
  if (release.tag_name !== tag || `v${manifest.version}` !== tag) {
    throw new Error("Updater manifest and release must match the requested tag");
  }
  const platforms = { ...manifest.platforms };
  if (!platforms["darwin-aarch64"]) throw new Error("Missing darwin-aarch64 update");
  for (const [target, entry] of Object.entries(platforms)) {
    if (!entry.url || !entry.signature?.trim()) throw new Error(`Missing URL or signature for ${target}`);
    const asset = release.assets.find(({ url, browser_download_url }) =>
      entry.url === url || entry.url === browser_download_url
    );
    if (!asset?.name.endsWith(".app.tar.gz") ||
        asset.browser_download_url !== `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(asset.name)}`) {
      throw new Error(`No matching public release archive for ${target}`);
    }
    platforms[target] = { ...entry, url: asset.browser_download_url };
  }
  return { ...manifest, platforms };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [, , manifestPath, releasePath, repo, tag] = process.argv;
  const read = (path) => JSON.parse(readFileSync(path, "utf8"));
  const result = publicUpdaterManifest(read(manifestPath), read(releasePath), repo, tag);
  process.stdout.write(JSON.stringify(result, null, 2));
}
