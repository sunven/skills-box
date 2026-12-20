import assert from "node:assert/strict";
import { test } from "node:test";
import { buildUpdaterManifestFromRelease, publicUpdaterManifest } from "./updater-manifest.mjs";

const repo = "sunven/skills-box";
const tag = "v1.2.3";
const macAsset = {
  name: "Skills.Box_1.2.3_aarch64.app.tar.gz",
  url: "https://api.github.com/repos/sunven/skills-box/releases/assets/123",
  browser_download_url: "https://github.com/sunven/skills-box/releases/download/v1.2.3/Skills.Box_1.2.3_aarch64.app.tar.gz",
};
const winAsset = {
  name: "Skills.Box_1.2.3_x64-setup.exe",
  url: "https://api.github.com/repos/sunven/skills-box/releases/assets/456",
  browser_download_url: "https://github.com/sunven/skills-box/releases/download/v1.2.3/Skills.Box_1.2.3_x64-setup.exe",
};
const release = {
  tag_name: tag,
  body: "Release notes",
  published_at: "2026-12-14T00:00:00.000Z",
  assets: [{ name: "latest.json" }, macAsset, winAsset],
};
const manifest = {
  version: "1.2.3",
  notes: "Release notes",
  pub_date: "2026-12-14T00:00:00.000Z",
  platforms: {
    "darwin-aarch64": { signature: "signed-mac", url: macAsset.url },
    "darwin-aarch64-app": { signature: "signed-mac", url: macAsset.url },
    "windows-x86_64": { signature: "signed-win", url: winAsset.url },
    "windows-x86_64-nsis": { signature: "signed-win", url: winAsset.url },
  },
};

test("both macOS and Windows Tauri targets use public archives without changing signed metadata", () => {
  const result = publicUpdaterManifest(structuredClone(manifest), release, repo, tag);
  assert.deepEqual(result, {
    ...manifest,
    platforms: {
      "darwin-aarch64": { signature: "signed-mac", url: macAsset.browser_download_url },
      "darwin-aarch64-app": { signature: "signed-mac", url: macAsset.browser_download_url },
      "windows-x86_64": { signature: "signed-win", url: winAsset.browser_download_url },
      "windows-x86_64-nsis": { signature: "signed-win", url: winAsset.browser_download_url },
    },
  });
  assert.deepEqual(publicUpdaterManifest(structuredClone(result), release, repo, tag), result);
});

test("buildUpdaterManifestFromRelease combines macOS and Windows assets and signatures", () => {
  const result = buildUpdaterManifestFromRelease(
    release,
    {
      [`${macAsset.name}.sig`]: "signed-mac\n",
      [`${winAsset.name}.sig`]: "signed-win\n",
    },
    repo,
    tag,
  );
  assert.deepEqual(result, {
    version: "1.2.3",
    notes: "Release notes",
    pub_date: "2026-12-14T00:00:00.000Z",
    platforms: {
      "darwin-aarch64": { signature: "signed-mac", url: macAsset.browser_download_url },
      "darwin-aarch64-app": { signature: "signed-mac", url: macAsset.browser_download_url },
      "windows-x86_64": { signature: "signed-win", url: winAsset.browser_download_url },
      "windows-x86_64-nsis": { signature: "signed-win", url: winAsset.browser_download_url },
    },
  });
  assert.throws(() =>
    buildUpdaterManifestFromRelease({ ...release, assets: [macAsset] }, { [`${macAsset.name}.sig`]: "signed-mac" }, repo, tag),
  );
});

test("a wrong release, unknown asset, invalid download link or missing signature stops publication", () => {
  const convert = (data, source = release) => publicUpdaterManifest(data, source, repo, tag);
  assert.throws(() => convert({ ...manifest, version: "1.2.2" }));
  assert.throws(() => convert(manifest, { ...release, tag_name: "v1.2.2" }));
  assert.throws(() => convert(manifest, { ...release, assets: [] }));
  assert.throws(() => convert(manifest, { ...release, assets: [{ ...macAsset, browser_download_url: macAsset.url }, winAsset] }));
  const unsigned = structuredClone(manifest);
  unsigned.platforms["windows-x86_64-nsis"].signature = "";
  assert.throws(() => convert(unsigned));
});
