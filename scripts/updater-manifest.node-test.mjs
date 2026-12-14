import assert from "node:assert/strict";
import { test } from "node:test";
import { publicUpdaterManifest } from "./updater-manifest.mjs";

const repo = "sunven/skills-box";
const tag = "v1.2.3";
const asset = {
  name: "Skills.Box_1.2.3_aarch64.app.tar.gz",
  url: "https://api.github.com/repos/sunven/skills-box/releases/assets/123",
  browser_download_url: "https://github.com/sunven/skills-box/releases/download/v1.2.3/Skills.Box_1.2.3_aarch64.app.tar.gz",
};
const release = { tag_name: tag, assets: [{ name: "latest.json" }, asset] };
const manifest = {
  version: "1.2.3",
  notes: "Release notes",
  pub_date: "2026-12-14T00:00:00.000Z",
  platforms: {
    "darwin-aarch64": { signature: "signed", url: asset.url },
    "darwin-aarch64-app": { signature: "signed", url: asset.url },
  },
};

test("both Tauri targets use the same public archive without changing signed metadata", () => {
  const result = publicUpdaterManifest(structuredClone(manifest), release, repo, tag);
  assert.deepEqual(result, {
    ...manifest,
    platforms: {
      "darwin-aarch64": { signature: "signed", url: asset.browser_download_url },
      "darwin-aarch64-app": { signature: "signed", url: asset.browser_download_url },
    },
  });
  assert.deepEqual(publicUpdaterManifest(structuredClone(result), release, repo, tag), result);
});

test("a wrong release, unknown asset, invalid download link or missing signature stops publication", () => {
  const convert = (data, source = release) => publicUpdaterManifest(data, source, repo, tag);
  assert.throws(() => convert({ ...manifest, version: "1.2.2" }));
  assert.throws(() => convert(manifest, { ...release, tag_name: "v1.2.2" }));
  assert.throws(() => convert(manifest, { ...release, assets: [] }));
  assert.throws(() => convert(manifest, { ...release, assets: [{ ...asset, browser_download_url: asset.url }] }));
  const unsigned = structuredClone(manifest);
  unsigned.platforms["darwin-aarch64-app"].signature = "";
  assert.throws(() => convert(unsigned));
});
